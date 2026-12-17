#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")" && pwd)"
cd "$root"
echo '1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433  ffmpeg-9.1.tar.xz' | sha256sum -c -
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
tar -xf ffmpeg-9.1.tar.xz -C "$work"
cd "$work"

# Zig already supplies these platform defaults and rejects the GNU/Apple linker options.
cat >link <<'EOF'
#!/usr/bin/env bash
args=()
for arg in "$@"; do
  case "$arg" in
    -Wl,-dynamic,-search_paths_first|-Wl,--pic-executable,*|-Wl,--image-base,*) ;;
    *) args+=("$arg") ;;
  esac
done
exec zig cc -target "$target" "${args[@]}"
EOF
chmod +x link

if [[ $# == 0 ]]; then
  set -- linux-x86_64 windows-x86_64 macos-aarch64
fi
for platform in "$@"; do
  ext=
  case "$platform" in
    linux-x86_64) arch=x86_64; os=linux; target=x86_64-linux-musl ;;
    windows-x86_64) arch=x86_64; os=mingw32; target=x86_64-windows-gnu; ext=.exe ;;
    macos-aarch64) arch=aarch64; os=darwin; target=aarch64-macos.11.0 ;;
    *) echo "Unknown target: $platform" >&2; exit 2 ;;
  esac
  export target
  mkdir "$platform"
  cd "$platform"
  ../ffmpeg-9.1/configure \
    --enable-cross-compile --arch="$arch" --target-os="$os" \
    --cc="zig cc -target $target" --ld=../link --nm=llvm-nm-18 --ar="zig ar" --ranlib="zig ranlib" \
    --disable-debug --disable-stripping --extra-ldflags=-s --disable-doc \
    --disable-autodetect --disable-network --disable-avdevice --disable-ffplay \
    --disable-everything --enable-small \
    --enable-protocol=file,pipe --enable-demuxer=mov,matroska,avi,mpegps,mpegts,asf,flv,ogg \
    --enable-parser=aac,aac_latm,ac3,flac,h263,h264,hevc,mjpeg,mpeg4video,mpegaudio,mpegvideo,opus,vorbis,vc1,vp8,vp9,dca \
    --enable-decoder=h264,hevc,mpeg1video,mpeg2video,mpeg4,h263,h263p,mjpeg,prores,dvvideo,vp6,vp6f,vp8,vp9,theora,flv,wmv1,wmv2,wmv3,vc1,msmpeg4v1,msmpeg4v2,msmpeg4v3,rawvideo,ffv1 \
    --enable-decoder='aac,aac_latm,ac3,eac3,alac,dca,flac,mp1,mp2,mp3,opus,vorbis,wmav1,wmav2,wmapro,pcm_*,adpcm_ima_wav,adpcm_ms' \
    --enable-encoder=rawvideo,pcm_f32le,mjpeg --enable-muxer=rawvideo,pcm_f32le,mpjpeg \
    --enable-filter=fps,scale,setsar,aresample,atempo
  make -j"${JOBS:-8}" "ffmpeg$ext" "ffprobe$ext"
  sha256sum "ffmpeg$ext" "ffprobe$ext" > "$root/$platform.sha256"
  tar --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=755 -cf - "ffmpeg$ext" "ffprobe$ext" \
    | xz -7 -T1 > "$root/$platform.tar.xz"
  cd ..
done
