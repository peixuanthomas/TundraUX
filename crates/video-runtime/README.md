# video-runtime

The read-only editor uses FFprobe for metadata and FFmpeg for local playback.
Install both programs on the system PATH. Codec support follows that installation.
MP4, MOV, Matroska, WebM, AVI, MPEG, transport streams, FLV and ASF/WMV
are supported. Network protocols and playlist demuxers are excluded.

The editor runs `Source::open` in its file loader and `Source::play` on a
cancellable worker. A seek, speed change or resize restarts decoding at the
requested media time. Paused seeks request one frame. A running decoder
samples up to 30 frames per second at the visible pixel size, respecting the
source aspect ratio and rotation. When seeking through MPEG program or
transport streams, the decoder can start up to ten seconds early to find a
keyframe. Only frames at the requested position or later reach the caller.

Audio goes to the default output through `audio_runtime::PcmOutput`. Playback
uses the consumed sample count as its clock, with a monotonic clock for silent
files or unavailable devices. The two managed decoders have bounded pipes and
are stopped and reaped when the worker returns.

Run `cargo test --locked -p video-runtime` for unit tests. With FFmpeg and
FFprobe installed, add `-- --include-ignored` for real decoding and seek tests.
