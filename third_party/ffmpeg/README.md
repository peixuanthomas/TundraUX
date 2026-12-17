# FFmpeg for local video playback

Cargo embeds the compressed `ffmpeg` and `ffprobe` pair for the target OS and
CPU. The [video runtime](../../crates/video-runtime/README.md) checks the
unpacked programs against the matching `.sha256` file before launching them.
Ordinary builds need no compiler for FFmpeg, download step or system codecs.
The source archive stays in the repository and is excluded from the executable.

All three bundles include the MJPEG encoder and multipart JPEG muxer. The
player uses them to send one length-prefixed JPEG per frame over a local pipe.
Raw video and PCM output remain available for still frames, other terminal
protocols and sound.

## Source and license

The unmodified [FFmpeg 9.1 source archive](ffmpeg-9.1.tar.xz) comes from
[ffmpeg.org](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz). The upstream
[signature](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz.asc) was checked
against the [release key](https://ffmpeg.org/ffmpeg-devel.asc)
`FCF986EA15E6E293A5644F10B4322F04D67658D8`. The build script verifies the
archive's SHA-256 before extraction.

The tools use LGPL 2.1 or later. The [distributed notices](../../crates/ascii-assets/assets/licenses/ffmpeg.txt)
include the license and source location. The configure options in
[build.sh](build.sh) restrict input to local files and pipes, select the
decoders and playback filters, and keep only raw video and float audio output.

## Rebuilding the bundles

The checked-in builds use Linux x86_64, Zig 0.15.2, NASM 2.16.01, LLVM 18
(`llvm-nm-18`), GNU Make, GNU tar and XZ Utils. Put the tools on PATH and run
from the repository root. Pass one or more platform names to rebuild a subset.

```sh
bash third_party/ffmpeg/build.sh
bash third_party/ffmpeg/build.sh windows-x86_64
```

The script builds each pair in a temporary directory and writes the archive
and checksums here. Test on each target with `cargo test --locked -p video-runtime`.
When changing the upstream version, verify the new source signature, update
the pinned source hash and notices, and regenerate all three bundles.
