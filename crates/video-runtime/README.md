# video-runtime

[Video Player](../../apps/video/README.md) uses FFprobe for metadata and FFmpeg for local playback.
Windows x64, Linux x86_64 and Apple Silicon builds embed one compressed
[FFmpeg bundle](../../third_party/ffmpeg/README.md) in Shell. If an absolute
directory on PATH contains both `ffmpeg` and `ffprobe`, the player uses that
pair to retain access to additional codecs such as AV1. Otherwise it extracts
the embedded pair to a private directory in the current profile's cache.
Each use of the bundle checks both SHA-256 hashes and restores missing or
damaged programs. Seeking and audio playback reuse the same decoder. The
three release targets work offline without a separate installation. Other
source-build targets still need the two programs on PATH.

Supported containers include MP4, MOV, Matroska, WebM, AVI, MPEG, transport
streams, FLV, Ogg and ASF/WMV. The embedded programs decode common video
formats including H.264, HEVC, VP8, VP9 and MPEG-4, with AAC, MP3, Opus,
Vorbis and other audio decoders. Network protocols and playlists are excluded.

The player runs `Source::open` in a cancellable file loader and `Source::play` on a
cancellable worker. A seek, speed change or resize restarts decoding at the
requested media time. Paused seeks request one frame. A running decoder
samples up to 30 frames per second at the visible pixel size, respecting the
source aspect ratio and rotation. When seeking through MPEG program or
transport streams, the decoder can start up to ten seconds early to find a
keyframe. Only frames at the requested position or later reach the caller.

For terminals that display inline JPEG, the worker reads a stream of JPEGs
from FFmpeg. Each part has a bounded length. A change to the height limit
restarts only the picture decoder at the next playback time. If the installed
FFmpeg cannot start that stream, the player retries with raw pixels.
Paused stills and other terminals use the full fitted RGBA frame.

Audio goes to the default output through `audio_runtime::PcmOutput`. Playback
uses the consumed sample count as its clock, with a monotonic clock for silent
files or unavailable devices. The two managed decoders have bounded pipes and
are stopped and reaped when the worker returns.

Run `cargo test --locked -p video-runtime` to check cache repair, metadata,
playback and seeking with an empty PATH. The 20-second H.264/AAC fixture
uses FFmpeg's `testsrc2` pattern and silent `anullsrc` audio. Add
`-- --include-ignored` to generate more test files with a system FFmpeg
that has VP9, MPEG-2, MPEG-4 and AAC encoders. These tests also check that
1920×1200 frames keep arriving both from the start and after a seek.
