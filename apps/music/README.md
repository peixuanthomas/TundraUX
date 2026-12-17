# app-music

Music is an independent [SDK](../../crates/sdk/README.md) application. It owns queue selection, output choices, playback commands, recovery messages and English and Chinese translations. The host provides the player template, Explorer pickers and a supervised audio worker.

Launcher, a pinned shortcut and opening audio files all use the same Music window. Opening more files appends them to the queue and restores the window. While minimized, playback and the notification panel remain active. Stopping or closing removes the mini player.

Press O to open audio files, or select Add folder. Use the arrow keys to select a track, Enter to play, Space to pause or resume, Left and Right to seek, + and - to adjust volume and M to mute. Tab moves between controls. Output device shows the available devices, including the system default. Esc returns to the queue.

Run `cargo test --locked -p app-music` without an audio device or Shell. The tests feed playback snapshots and picker results directly to the app.
