// Writes the camera-style fixtures with Apple ImageIO, the same writer the
// iPhone Camera and Photos export use. Usage: swift imageio.swift <base.png> <out-dir>
import Foundation
import ImageIO
import UniformTypeIdentifiers

let args = CommandLine.arguments
let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: args[1]) as CFURL, nil)!
let image = CGImageSourceCreateImageAtIndex(src, 0, nil)!

// Fake location only: 40.4462 N, 3.7083 W.
let gps: [CFString: Any] = [
    kCGImagePropertyGPSLatitude: 40.4462, kCGImagePropertyGPSLatitudeRef: "N",
    kCGImagePropertyGPSLongitude: 3.7083, kCGImagePropertyGPSLongitudeRef: "W",
    kCGImagePropertyGPSAltitude: 650.0,
]
let exif: [CFString: Any] = [kCGImagePropertyExifDateTimeOriginal: "2024:05:01 12:00:00"]
let author: [CFString: Any] = [kCGImagePropertyTIFFArtist: "Test Author"]

func tiff(_ model: String, orientation: Int = 1) -> [CFString: Any] {
    [kCGImagePropertyTIFFMake: "TestCam", kCGImagePropertyTIFFModel: model,
     kCGImagePropertyTIFFOrientation: orientation]
}

func write(_ name: String, _ type: UTType, _ props: [CFString: Any]) {
    let url = URL(fileURLWithPath: args[2]).appendingPathComponent(name)
    let dest = CGImageDestinationCreateWithURL(url as CFURL, type.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, image, props as CFDictionary)
    precondition(CGImageDestinationFinalize(dest), "failed to write \(name)")
}

write("photo_gps_iptc.jpg", .jpeg, [
    kCGImagePropertyTIFFDictionary: tiff("TestCam One").merging(author) { $1 },
    kCGImagePropertyExifDictionary: exif,
    kCGImagePropertyGPSDictionary: gps,
    kCGImagePropertyIPTCDictionary: [
        kCGImagePropertyIPTCCity: "Fakeville",
        kCGImagePropertyIPTCByline: ["Test Author"],
    ],
])
// Stored landscape 64x48; Orientation 6 = display rotated 90 degrees clockwise.
// HEIC and PNG only take it from the top-level key (HEIC as an irot box too).
let portrait: [CFString: Any] = [
    kCGImagePropertyOrientation: 6,
    kCGImagePropertyTIFFDictionary: tiff("TestCam Phone", orientation: 6),
]
write("portrait_orientation6.jpg", .jpeg, portrait)
write("portrait_orientation6.png", .png, portrait)
write("portrait_orientation6.heic", .heic, portrait)
write("drone_xmp_gps.jpg", .jpeg, [kCGImagePropertyTIFFDictionary: tiff("TestCam Drone")])
write("exif_xmp_text.png", .png, [
    kCGImagePropertyTIFFDictionary: tiff("TestCam One").merging(author) { $1 },
    kCGImagePropertyExifDictionary: exif,
    kCGImagePropertyGPSDictionary: gps,
])
write("photo_gps.heic", .heic, [
    kCGImagePropertyTIFFDictionary: tiff("TestCam Phone").merging(author) { $1 },
    kCGImagePropertyExifDictionary: exif,
    kCGImagePropertyGPSDictionary: gps,
])
