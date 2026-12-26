# app-music

The player factory returns an SDK instance. Its state contains playback data and request IDs. The host owns the audio worker and delivers its replies.

Music is an independent [SDK](../../crates/sdk/README.md) application. It owns queue selection, output choices, playback commands, recovery messages and English and Chinese translations. Music supplies the audio extensions and requests multiple files or one folder. The host shows the shared file picker inside the Music window and returns the selection to the matching request. Playback and mini player controls stay active during selection. Closing Music also dismisses its picker.

Launcher, a pinned shortcut and opening audio files all use the same Music window. Opening more files appends them to the queue and restores the window. While minimized, playback and the notification panel remain active. Stopping or closing removes the mini player.

Press O to open audio files, or select Add folder. Use the arrow keys to select a track, Enter to play, Space to pause or resume, Left and Right to seek, + and - to adjust volume and M to mute. Tab moves between controls. Output device shows the available devices, including the system default. Esc returns to the queue.

Run `cargo test --locked -p app-music` without an audio device or Shell. The tests feed playback snapshots and picker results directly to the app.
