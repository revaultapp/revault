#[cfg(target_os = "macos")]
mod platform {
    use core_foundation::base::TCFType;
    use core_foundation::url::CFURL;
    use core_graphics::base::{kCGBitmapByteOrder32Big, kCGImageAlphaPremultipliedLast};
    use core_graphics::color_space::{kCGColorSpaceSRGB, CGColorSpace};
    use core_graphics::context::CGContext;
    use core_graphics::geometry::{CGPoint, CGRect, CGSize};
    use core_graphics::image::CGImage;
    use foreign_types::ForeignType;
    use std::ffi::c_void;
    use std::ptr;

    #[link(name = "ImageIO", kind = "framework")]
    extern "C" {
        fn CGImageSourceCreateWithURL(url: *const c_void, options: *const c_void) -> *const c_void;
        fn CGImageSourceCreateImageAtIndex(
            source: *const c_void,
            index: usize,
            options: *const c_void,
        ) -> *mut c_void;
    }

    pub fn decode(input_path: &str) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
        let path = std::path::Path::new(input_path);
        if !path.exists() {
            return Err(format!("file not found: {input_path}").into());
        }

        let url = CFURL::from_path(path, false)
            .ok_or_else(|| format!("failed to create CFURL for: {input_path}"))?;

        // SAFETY: CGImageSourceCreateWithURL and CGImageSourceCreateImageAtIndex are
        // ImageIO C APIs. `url` is borrowed via as_concrete_TypeRef() and stays alive on
        // the stack for the entire block. Null returns are checked before use. CFRelease
        // is called once on `source`. CGImage::from_ptr takes ownership of `image_ref`
        // and will call CGImageRelease on drop.
        let cg_image = unsafe {
            let source = CGImageSourceCreateWithURL(url.as_concrete_TypeRef() as _, ptr::null());
            if source.is_null() {
                return Err(format!("failed to create image source for: {input_path}").into());
            }
            let image_ref = CGImageSourceCreateImageAtIndex(source, 0, ptr::null());
            core_foundation::base::CFRelease(source);
            if image_ref.is_null() {
                return Err(format!("failed to decode image: {input_path}").into());
            }
            CGImage::from_ptr(image_ref as _)
        };

        let (width, height) = (cg_image.width(), cg_image.height());
        crate::image::io::check_decode_budget(width as u32, height as u32)?;
        if width == 0 || height == 0 {
            return Err("image has zero width or height".into());
        }

        // Draw into a known layout (8-bit RGBA, sRGB) instead of copying the
        // decoder's buffer: 10-bit AVIF/HEIC and alpha-first images come out
        // packed differently, and ColorSync converts Display P3 / Adobe RGB
        // to the sRGB that untagged output is read as.
        // SAFETY: reading an immutable CoreGraphics constant.
        let srgb = CGColorSpace::create_with_name(unsafe { kCGColorSpaceSRGB })
            .ok_or("sRGB color space unavailable")?;
        let mut ctx = CGContext::create_bitmap_context(
            None,
            width,
            height,
            8,
            width * 4,
            &srgb,
            kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big,
        );
        let rect = CGRect::new(
            &CGPoint::new(0.0, 0.0),
            &CGSize::new(width as f64, height as f64),
        );
        ctx.clear_rect(rect);
        ctx.draw_image(rect, &cg_image);

        // CoreGraphics only draws premultiplied alpha; the image crate wants it straight.
        let pixels = ctx.data();
        crate::image::io::unpremultiply(pixels, 255.0, |v| v.round() as u8);
        super::from_rgba(width as u32, height as u32, pixels)
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CO_E_ALREADYINITIALIZED, GENERIC_READ};
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            // SAFETY: CoUninitialize balances CoInitializeEx only when we own the init
            // (self.0 == true). Skipped for CO_E_ALREADYINITIALIZED to avoid unbalanced
            // uninit. Dropped on the same thread that called CoInitializeEx.
            if self.0 {
                unsafe { CoUninitialize() }
            }
        }
    }

    pub fn decode(input_path: &str) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
        // The whole decode, because a missing codec can also show up after the file is opened.
        decode_wic(input_path).map_err(|e| match e.downcast_ref::<windows::core::Error>() {
            Some(wic) => super::windows_error(wic.code().0 as u32, wic, input_path).into(),
            None => e,
        })
    }

    fn decode_wic(input_path: &str) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
        let path = std::path::Path::new(input_path);
        if !path.exists() {
            return Err(format!("file not found: {input_path}").into());
        }

        // SAFETY: All COM pointers (factory, decoder, frame, converter) are managed
        // by the `windows` crate's ComInterface wrappers which handle Release on drop.
        // ComGuard ensures CoUninitialize is called only when we own the init.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            if hr.is_err() && hr != CO_E_ALREADYINITIALIZED {
                return Err(format!("COM initialization failed: {hr:?}").into());
            }
            let _com = ComGuard(hr.is_ok());

            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;

            let wide_path: Vec<u16> = input_path
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

            let decoder = factory.CreateDecoderFromFilename(
                PCWSTR(wide_path.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;

            let frame = decoder.GetFrame(0)?;

            let converted: IWICFormatConverter = factory.CreateFormatConverter()?;
            converted.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;

            let (mut width, mut height) = (0u32, 0u32);
            converted.GetSize(&mut width, &mut height)?;

            crate::image::io::check_decode_budget(width, height)?;

            let stride = width * 4;
            let buf_size = (stride * height) as usize;
            let mut pixels = vec![0u8; buf_size];
            converted.CopyPixels(std::ptr::null(), stride, &mut pixels)?;

            super::from_rgba(width, height, &pixels)
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    pub fn decode(_input_path: &str) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
        Err(
            "ReVault can't open HEIC or AVIF photos on Linux. Save the photo as JPEG or PNG \
             where it came from, and use that copy"
                .into(),
        )
    }
}

/// Names Microsoft's extensions when Windows has no codec for the photo. No page of Microsoft's
/// says which codes that gives: the first is what a Windows without them answered, the other two
/// say by name that a component or codec was not found.
#[cfg(any(target_os = "windows", test))]
fn windows_error(code: u32, error: &dyn std::fmt::Display, input_path: &str) -> String {
    let (kind, codec) = match crate::image::io::ext_lowercase(input_path).as_deref() {
        Some("avif") => ("AVIF", "AV1 Video Extension"),
        _ => ("HEIC", "HEVC Video Extensions"),
    };
    let no_codec = matches!(
        code,
        0x88982F8B // WINCODEC_ERR_COMPONENTINITIALIZEFAILURE
            | 0x88982F50 // WINCODEC_ERR_COMPONENTNOTFOUND
            | 0xC00D5212 // MF_E_TOPO_CODEC_NOT_FOUND
    );
    if !no_codec || !is_heif(input_path) {
        return format!("failed to decode {kind}: {error}");
    }
    format!(
        "Windows needs two extensions to open {kind} photos: install HEIF Image Extension and \
         {codec} from the Microsoft Store, then try again. If you have both, this file may be damaged"
    )
}

/// Whether the file declares itself a HEIF or AVIF picture: WIC also answers "component not
/// found" for a video or a text file with this extension. MP4 and MOV start with `ftyp` too, so
/// the brands decide (https://mp4ra.org/registered-types/brands).
#[cfg(any(target_os = "windows", test))]
fn is_heif(path: &str) -> bool {
    use std::io::Read;
    const BRANDS: [&[u8; 4]; 13] = [
        b"mif1", b"mif2", b"msf1", b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm",
        b"hevs", b"avif", b"avis",
    ];
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(256).read_to_end(&mut head));
    let ([size, kind, brands @ ..], _) = head.as_chunks::<4>() else {
        return false;
    };
    // The box is its size, `ftyp`, the major brand, a version and the compatible brands.
    let mut brands = brands
        .iter()
        .take((u32::from_be_bytes(*size) as usize / 4).saturating_sub(2));
    read.is_ok() && kind == b"ftyp" && brands.any(|b| BRANDS.contains(&b))
}

/// Straight-alpha RGBA pixels as an image, or plain RGB when none of them is transparent,
/// so an opaque photo costs the encoders no alpha channel.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn from_rgba(
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
    let pixels = rgba.as_chunks::<4>().0;
    let img = if pixels.iter().all(|p| p[3] == 255) {
        let mut rgb = Vec::with_capacity(pixels.len() * 3);
        for [r, g, b, _] in pixels {
            rgb.extend_from_slice(&[*r, *g, *b]);
        }
        image::RgbImage::from_raw(width, height, rgb).map(image::DynamicImage::ImageRgb8)
    } else {
        image::RgbaImage::from_raw(width, height, rgba.to_vec())
            .map(image::DynamicImage::ImageRgba8)
    };
    img.ok_or_else(|| "failed to construct image from decoded pixels".into())
}

pub fn decode_heic(input_path: &str) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
    platform::decode(input_path)
}

#[cfg(test)]
mod windows_error_tests {
    use super::*;

    const PHOTO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/photo_gps.heic");
    const AVIF: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/photo_svtav1.avif"
    );

    #[test]
    fn a_missing_codec_names_the_extensions_to_install() {
        for code in [0x88982F8B, 0x88982F50, 0xC00D5212] {
            for (path, codec) in [
                (PHOTO, "HEVC Video Extensions"),
                (AVIF, "AV1 Video Extension"),
            ] {
                let said = windows_error(code, &"raw", path);
                assert!(
                    said.contains(codec) && said.contains("HEIF Image Extension"),
                    "{code:x}: {said}"
                );
            }
        }
    }

    #[test]
    fn a_damaged_file_is_not_a_missing_codec() {
        // WINCODEC_ERR_BADIMAGE
        for path in [PHOTO, AVIF] {
            let said = windows_error(0x88982F60, &"bad image", path);
            assert!(
                said.ends_with("bad image") && !said.contains("install"),
                "{said}"
            );
        }
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in [
            ("empty.heic", &b""[..]),
            ("text.heic", b"not a photo"),
            ("cut.heic", b"\0\0\0\x24ftyp"),
            // The HEIF brand after the box is somebody else's data.
            (
                "mp4.heic",
                b"\0\0\0\x20ftypisom\0\0\x02\0isomiso2avc1mp41\0\0\0\x08heic",
            ),
            ("mov.heic", b"\0\0\0\x14ftypqt  \0\0\0\0qt  \0\0\0\x08wide"),
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            let said = windows_error(0x88982F50, &"not found", path.to_str().unwrap());
            assert!(!said.contains("install"), "{name}: {said}");
        }
    }

    /// GitHub's Windows machines have no HEIC codec, a developer's may.
    #[cfg(target_os = "windows")]
    #[test]
    fn windows_opens_the_photo_or_says_what_to_install() {
        for path in [PHOTO, AVIF] {
            if let Err(e) = decode_heic(path) {
                assert!(
                    e.to_string().contains("HEIF Image Extension"),
                    "{path}: {e}"
                );
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("text.heic");
        std::fs::write(&text, b"not a photo").unwrap();
        let said = decode_heic(text.to_str().unwrap()).unwrap_err().to_string();
        assert!(!said.contains("install"), "{said}");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::image::codec::encode_avif_bytes;
    use crate::image::compress::{compress_image, OutputFormat, QualityPreset};
    use crate::image::io::open_image;
    use image::{DynamicImage, Rgb, RgbImage, Rgba, RgbaImage};

    /// Left to right: clear, half-transparent orange, opaque orange.
    fn assert_bands(path: &str) {
        let img = open_image(path).unwrap().to_rgba8();
        for (x, alpha) in [(16, 0u8), (48, 128), (80, 255)] {
            let [r, g, b, a] = img.get_pixel(x, 16).0;
            assert!(a.abs_diff(alpha) <= 2, "{path} at {x}: alpha {a}");
            // A premultiplied leftover would read (100, 50, 25) in the middle band.
            let off = r.abs_diff(200).max(g.abs_diff(100)).max(b.abs_diff(50));
            assert!(alpha == 0 || off <= 8, "{path} at {x}: {r} {g} {b}");
        }
    }

    #[test]
    fn decode_heic_keeps_transparency_into_png_webp_and_avif() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
        let bands = RgbaImage::from_fn(96, 32, |x, _| {
            Rgba([200, 100, 50, [0, 128, 255][x as usize / 32]])
        });
        let input = at("in.avif");
        std::fs::write(&input, encode_avif_bytes(&bands.into(), 90.0).unwrap()).unwrap();
        assert_bands(&input);
        for fmt in [OutputFormat::Png, OutputFormat::Webp, OutputFormat::Avif] {
            let output = at(&format!("out.{}", fmt.ext()));
            compress_image(&input, &output, &fmt, QualityPreset::HighQuality, false).unwrap();
            assert_bands(&output);
        }
    }

    #[test]
    fn decode_heic_gives_plain_rgb_for_an_opaque_image() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("opaque.avif");
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(32, 32, Rgb([200, 100, 50])));
        std::fs::write(&input, encode_avif_bytes(&img, 90.0).unwrap()).unwrap();
        let decoded = decode_heic(input.to_str().unwrap()).unwrap();
        assert_eq!(decoded.color(), image::ColorType::Rgb8);
    }
}
