#!/usr/bin/env bash
# Builds the static ffmpeg + ffprobe sidecar ReVault downloads on Apple Silicon,
# from pinned upstream sources only, then smoke-tests it with the same ffmpeg
# arguments revault-core runs (src-tauri/core/src/video/, src-tauri/core/src/gif.rs).
#
# Usage: scripts/build-ffmpeg-macos.sh <out-dir>
#   <out-dir>/dist/  release assets: ffmpeg/ffprobe zips, the exact source
#                    tarballs they were built from (GPL-2.0 corresponding
#                    source), this script, BUILD-INFO.txt, SHA256SUMS
#   <out-dir>/work/  scratch build tree
# Needs: Xcode command line tools, cmake, meson, ninja, pkg-config (pkgconf), git, xz, curl.
# Runs in .github/workflows/ffmpeg-release.yml; takes ~2 min on an M-series Mac.
#
# Only what ReVault runs is enabled: encoders libx264 (8/10-bit), libx265
# (8/10-bit), libmp3lame, aac, wrapped_avframe (yuv4mpegpipe for gifski);
# plus libdav1d, since FFmpeg's native AV1 decoder needs a hardware decoder that
# M1/M2 Macs lack. Every native decoder, demuxer, muxer and filter stays on, because users
# feed arbitrary videos and trim stream-copies into the original container.
# No autodetected libraries (nothing from Homebrew can leak in): the result
# links only to macOS system libraries, checked below.
set -euo pipefail

out=${1:?usage: build-ffmpeg-macos.sh <out-dir>}
[ "$(uname -sm)" = "Darwin arm64" ] || { echo "needs an Apple Silicon Mac" >&2; exit 1; }
for tool in cmake meson ninja pkg-config git xz curl; do
  command -v "$tool" > /dev/null || { echo "missing tool: $tool" >&2; exit 1; }
done

# Pinned sources. Hashes computed 2026-12-18 over the bytes from the official
# URLs; the ffmpeg tarball also matched its upstream GPG signature.
FFMPEG_VERSION=8.1.4
FFMPEG_SHA256=8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
FFMPEG_ASC_SHA256=d794de75a9c52410b1c4bcebcd71ce1605e1745abcd210c3ffeb346f4ddce819
X265_VERSION=4.2
X265_SHA256=40b1ea0453e0309f0eba934e0ddf533f8f6295966679e8894e8f1c1c8d5e1210
LAME_VERSION=3.100
LAME_SHA256=ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e
DAV1D_VERSION=1.5.5
DAV1D_SHA256=ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e
# x264 publishes no release tarballs: pin the head of its stable branch by
# commit id (git verifies the content against it) and archive that commit.
X264_COMMIT=b35605ace3ddf7c1a5d67a2eb553f034aef41d55
# Same floor as bundle.macOS.minimumSystemVersion in src-tauri/tauri.conf.json.
export MACOSX_DEPLOYMENT_TARGET=13.1

dist="$out/dist"
work="$out/work"
prefix="$work/prefix"
rm -rf "$dist" "$work"
mkdir -p "$dist" "$work/src" "$prefix"
dist=$(cd "$dist" && pwd)
work=$(cd "$work" && pwd)
prefix="$work/prefix"
jobs=$(sysctl -n hw.ncpu)

# Isolate the build from the host: pkg-config only sees our own prefix, and no
# Homebrew include/library path is inherited.
export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
export PKG_CONFIG_PATH=""
unset CPATH C_INCLUDE_PATH CPLUS_INCLUDE_PATH LIBRARY_PATH CFLAGS CXXFLAGS LDFLAGS

fetch() { # file url sha256 -> $dist/file
  curl -fsSL --retry 3 -o "$dist/$1" "$2"
  echo "$3  $dist/$1" | shasum -a 256 -c --quiet - || { rm -f "$dist/$1"; echo "checksum mismatch: $1" >&2; exit 1; }
}

fetch "ffmpeg-$FFMPEG_VERSION.tar.xz" "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz" "$FFMPEG_SHA256"
fetch "ffmpeg-$FFMPEG_VERSION.tar.xz.asc" "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" "$FFMPEG_ASC_SHA256"
fetch "x265_$X265_VERSION.tar.gz" "https://bitbucket.org/multicoreware/x265_git/downloads/x265_$X265_VERSION.tar.gz" "$X265_SHA256"
fetch "lame-$LAME_VERSION.tar.gz" "https://downloads.sourceforge.net/project/lame/lame/$LAME_VERSION/lame-$LAME_VERSION.tar.gz" "$LAME_SHA256"
fetch "dav1d-$DAV1D_VERSION.tar.xz" "https://downloads.videolan.org/pub/videolan/dav1d/$DAV1D_VERSION/dav1d-$DAV1D_VERSION.tar.xz" "$DAV1D_SHA256"

x264_name="x264-${X264_COMMIT:0:10}"
git init -q "$work/x264-git"
git -C "$work/x264-git" fetch -q --depth 1 https://code.videolan.org/videolan/x264.git "$X264_COMMIT"
[ "$(git -C "$work/x264-git" rev-parse 'FETCH_HEAD^{commit}')" = "$X264_COMMIT" ] || { echo "x264 commit mismatch" >&2; exit 1; }
git -C "$work/x264-git" archive --prefix="$x264_name/" FETCH_HEAD | xz -T0 > "$dist/$x264_name.tar.xz"

# Build from the tarballs just published, not from anything else.
for t in "ffmpeg-$FFMPEG_VERSION.tar.xz" "x265_$X265_VERSION.tar.gz" "lame-$LAME_VERSION.tar.gz" "dav1d-$DAV1D_VERSION.tar.xz" "$x264_name.tar.xz"; do
  tar -xf "$dist/$t" -C "$work/src"
done
cp "$0" "$dist/build-ffmpeg-macos.sh"

echo "== lame $LAME_VERSION"
(cd "$work/src/lame-$LAME_VERSION" &&
  ./configure --prefix="$prefix" --enable-static --disable-shared --disable-frontend \
    --disable-dependency-tracking --build=aarch64-apple-darwin > /dev/null &&
  make -j"$jobs" > /dev/null && make install > /dev/null)

echo "== x264 $X264_COMMIT"
(cd "$work/src/$x264_name" &&
  ./configure --prefix="$prefix" --enable-static --enable-pic --disable-cli \
    --disable-opencl --bit-depth=all > /dev/null &&
  make -j"$jobs" > /dev/null && make install-lib-static > /dev/null)

echo "== x265 $X265_VERSION (8-bit API + linked 10-bit core)"
x265src="$work/src/x265_$X265_VERSION/source"
x265cmake=(-DCMAKE_BUILD_TYPE=Release -DENABLE_SHARED=OFF -DENABLE_CLI=OFF -DCMAKE_POLICY_VERSION_MINIMUM=3.5)
cmake -S "$x265src" -B "$work/x265-10" "${x265cmake[@]}" -DHIGH_BIT_DEPTH=ON -DEXPORT_C_API=OFF > /dev/null
make -C "$work/x265-10" -j"$jobs" > /dev/null
# x265 only honours LINKED_10BIT when EXTRA_LIB is set; without it ffmpeg
# silently downgrades -pix_fmt yuv420p10le to 8-bit (the smoke test catches it).
cmake -S "$x265src" -B "$work/x265-8" "${x265cmake[@]}" -DCMAKE_INSTALL_PREFIX="$prefix" \
  -DLINKED_10BIT=ON -DEXTRA_LIB=x265_main10.a -DEXTRA_LINK_FLAGS=-L"$work/x265-10" > /dev/null
make -C "$work/x265-8" -j"$jobs" install > /dev/null
# The installed libx265.a holds only the 8-bit core; merge the 10-bit one in.
libtool -static -o "$prefix/lib/libx265.a" "$work/x265-8/libx265.a" "$work/x265-10/libx265.a"

echo "== dav1d $DAV1D_VERSION"
meson setup "$work/dav1d" "$work/src/dav1d-$DAV1D_VERSION" --prefix="$prefix" --libdir=lib \
  --buildtype=release --default-library=static -Denable_tools=false -Denable_tests=false > /dev/null
ninja -C "$work/dav1d" install > /dev/null

echo "== ffmpeg $FFMPEG_VERSION"
# shellcheck disable=SC2054 # the commas belong to --enable-encoder's list
configure_args=(
  --prefix="$prefix" --cc=clang --arch=arm64
  --enable-gpl --disable-nonfree
  --enable-static --disable-shared
  --disable-autodetect --enable-zlib
  --enable-libx264 --enable-libx265 --enable-libmp3lame --enable-libdav1d
  --disable-encoders --enable-encoder=libx264,libx265,libmp3lame,aac,wrapped_avframe
  --disable-network --disable-devices --enable-indev=lavfi
  --disable-ffplay --disable-doc --disable-debug
  --pkg-config-flags=--static
  --extra-cflags="-I$prefix/include" --extra-ldflags="-L$prefix/lib"
  --extra-version=revault
)
(cd "$work/src/ffmpeg-$FFMPEG_VERSION" &&
  ./configure "${configure_args[@]}" > "$work/ffmpeg-configure.log" &&
  make -j"$jobs" > /dev/null && make install > /dev/null)

bin="$prefix/bin"
for b in ffmpeg ffprobe; do
  deps=$(otool -L "$bin/$b" | tail -n +2 | awk '{print $1}')
  if grep -vqE '^(/usr/lib/|/System/Library/)' <<< "$deps"; then
    echo "$b links a non-system library:" >&2; echo "$deps" >&2; exit 1
  fi
  minos=$(otool -l "$bin/$b" | awk '/LC_BUILD_VERSION/{f=1} f&&/minos/{print $2; exit}')
  [ "$minos" = "$MACOSX_DEPLOYMENT_TARGET" ] || { echo "$b minos is $minos" >&2; exit 1; }
done

echo "== smoke test (the arguments revault-core passes)"
t="$work/smoke"
mkdir -p "$t"
ff() { "$bin/ffmpeg" -hide_banner -loglevel error -y "$@"; }
probe() { "$bin/ffprobe" -v error -print_format json -show_format -show_streams "$1"; }
# 5 s 1080p clip with audio and a location tag; 1 s GOP like a phone camera, so
# the stream-copy trim below lands on a keyframe.
ff -f lavfi -i testsrc2=size=1920x1080:rate=30:duration=5 -f lavfi -i sine=frequency=440:duration=5 \
  -c:v libx264 -preset ultrafast -g 30 -c:a aac -metadata location=+40.4462-003.7083/ "$t/in.mov"
# compress_video, Balanced preset (libx264) with privacy Smart
ff -fflags +genpts -i "$t/in.mov" -c:v libx264 -crf 23 -preset slow -pix_fmt yuv420p \
  -profile:v high -level 4.1 -x264-params aq-mode=2:psy-rd=1.0:no-fast-pskip=1 \
  -sws_flags lanczos -vf 'scale=-2:min(720\,ih)' -map_metadata -1 -map 0:v:0 -map '0:a?' \
  -metadata creation_time=2026-01-01T00:00:00Z -map -0:d -map_chapters -1 -fflags +bitexact -flags +bitexact \
  -c:a aac -b:a 128k -movflags +faststart "$t/x264.mp4"
# compress_video, HighQuality preset (10-bit libx265)
ff -fflags +genpts -i "$t/in.mov" -c:v libx265 -crf 20 -preset slow -pix_fmt yuv420p10le -tag:v hvc1 \
  -x265-params aq-mode=3:psy-rd=1.5:psy-rdoq=2.0:rdoq-level=2:limit-sao=1:no-open-gop=1:strong-intra-smoothing=0 \
  -map 0:v:0 -map '0:a?' -c:a aac -b:a 192k -movflags +faststart "$t/x265.mp4"
# trim_video (stream copy) and extract_audio (mp3 re-encode, aac copy to m4a)
ff -ss 1.000 -i "$t/in.mov" -t 2.000 -c copy -avoid_negative_ts make_zero "$t/trim.mov"
ff -fflags +genpts -i "$t/x264.mp4" -map 0:a:0 -vn -c:a libmp3lame -b:a 192k "$t/audio.mp3"
ff -fflags +genpts -i "$t/x264.mp4" -map 0:a:0 -vn -c:a copy "$t/audio.m4a"
# export_gif: frames piped to gifski as yuv4mpeg
ff -fflags +genpts -ss 0 -i "$t/in.mov" -ss 0 -t 2 -vf fps=15,scale=480:-1:flags=lanczos \
  -f yuv4mpegpipe -pix_fmt yuv420p "$t/gif.y4m"

check() { # file python-assert-on-ffprobe-json(d)
  probe "$1" | python3 -I -c "import json,sys; d=json.load(sys.stdin); s=d['streams']; assert $2, d" ||
    { echo "smoke test failed: $1" >&2; exit 1; }
}
check "$t/x264.mp4" "s[0]['codec_name']=='h264' and s[0]['height']==720 and s[0]['profile']=='High' and s[1]['codec_name']=='aac' and 'location' not in d['format'].get('tags',{})"
check "$t/x265.mp4" "s[0]['codec_name']=='hevc' and s[0]['codec_tag_string']=='hvc1' and s[0]['pix_fmt']=='yuv420p10le'"
check "$t/trim.mov" "abs(float(d['format']['duration'])-2.0)<0.6"
check "$t/audio.mp3" "s[0]['codec_name']=='mp3' and len(s)==1"
check "$t/audio.m4a" "s[0]['codec_name']=='aac' and len(s)==1"
[ "$(head -c 9 "$t/gif.y4m")" = YUV4MPEG2 ] || { echo "smoke test failed: yuv4mpeg" >&2; exit 1; }
# No AV1 encoder here to make a sample: at least prove the decoder is registered.
grep -q " libdav1d " <<< "$("$bin/ffmpeg" -hide_banner -decoders)" || { echo "smoke test failed: libdav1d" >&2; exit 1; }
echo "smoke test OK"

(cd "$bin" && zip -q -X "$dist/ffmpeg-$FFMPEG_VERSION-macos-arm64.zip" ffmpeg &&
  zip -q -X "$dist/ffprobe-$FFMPEG_VERSION-macos-arm64.zip" ffprobe)

{
  echo "ffmpeg $FFMPEG_VERSION + ffprobe for macOS arm64 (static), built by scripts/build-ffmpeg-macos.sh"
  echo "source commit: ${GITHUB_SHA:-$(git -C "$(dirname "$0")" rev-parse HEAD 2>/dev/null || echo unknown)}"
  echo "build host: macOS $(sw_vers -productVersion), $(clang --version | head -1), MACOSX_DEPLOYMENT_TARGET=$MACOSX_DEPLOYMENT_TARGET"
  echo
  echo "Components (all statically linked; source tarballs attached):"
  echo "  FFmpeg $FFMPEG_VERSION  ffmpeg-$FFMPEG_VERSION.tar.xz (+ upstream .asc signature)  GPL-2.0-or-later as configured"
  echo "  x264 $X264_COMMIT (stable branch)  $x264_name.tar.xz (git archive of that commit)  GPL-2.0-or-later"
  echo "  x265 $X265_VERSION  x265_$X265_VERSION.tar.gz  GPL-2.0-or-later"
  echo "  LAME $LAME_VERSION  lame-$LAME_VERSION.tar.gz  LGPL-2.0-or-later"
  echo "  dav1d $DAV1D_VERSION  dav1d-$DAV1D_VERSION.tar.xz  BSD-2-Clause"
  echo "Exact build steps and flags: build-ffmpeg-macos.sh (attached)."
  echo
  echo "\$ ffmpeg -version"
  "$bin/ffmpeg" -version
  echo
  echo "\$ otool -L ffmpeg"
  otool -L "$bin/ffmpeg"
} > "$dist/BUILD-INFO.txt"

(cd "$dist" && rm -f SHA256SUMS && shasum -a 256 -- * > SHA256SUMS)
echo "OK: $dist"
ls -l "$dist"
