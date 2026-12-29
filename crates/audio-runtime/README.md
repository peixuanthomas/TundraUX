# audio-runtime

Each Music AppHost owns a `Player`. Playback commands and snapshots use the
[SDK media types](../sdk/src/media.rs), re-exported here for existing callers.
A watchdog worker handles queue edits, shuffle and track advancement.
Shell reads the newest `Snapshot` after a task notification. Minimizing the window does not
stop the worker. Closing it cancels the worker and releases the output device.

Symphonia decodes MP3, PCM WAV, FLAC, Ogg Vorbis, M4A with AAC-LC and ADTS AAC.
Lofty reads track, artist and album tags without decoding cover art.
Music and the Default apps page share the [SDK list of audio extensions](../sdk/src/associations.rs).
Explorer sends tracks associated with Music to a single queue in display order.
The decoder checks the actual format and codec. Adding a folder reads its immediate, regular audio files.
Folder scans run one at a time on a separate watchdog task so decoding and
playback controls stay responsive. File and folder additions enter the queue in
request order. A later pause or stop prevents delayed additions from restarting
playback. Clearing the queue or closing Music cancels pending additions.

Music uses the device API in `maudio` 0.1.13. Later versions through 0.1.16
require the optional engine, whose sound flags fail to compile on Windows GNU.
Device discovery and playback use the same native backend so the selected
device ID stays valid. Miniaudio loads Linux audio libraries at runtime.

Only playback opens a device. Pausing or stopping releases it. The device
callback reads a bounded, lock-free PCM queue from `ringbuf`. Volume and mute
apply only to this stream. The editor video decoder shares this queue and device
setup through `PcmOutput`. Its playback clock counts samples delivered to the
device and excludes silence inserted when the queue runs dry.

Refreshing the output list follows the selected device by ID even if its name
changes. If the output disappears or fails to start, playback pauses with the
queue intact. Select an available output and press Play to continue. Seeking
and retrying work without reopening the track.

Run `cargo test --locked -p audio-runtime` for the device-independent tests.
The optional format test generates temporary files using FFmpeg. The native
output test requires an available audio device and plays only silent PCM with
the player's volume set to zero.

```sh
cargo test --locked -p audio-runtime generated_audio -- --ignored
cargo test --locked -p audio-runtime native_silent -- --ignored
```
