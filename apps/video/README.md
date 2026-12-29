# Video Player

Open Video Player from Launcher, press O to choose local videos, or open a selection in Explorer. Each selection replaces the current queue. Videos play in display order. Page Up and Page Down switch tracks. Space pauses or resumes, arrows seek or change volume, M mutes, and [ and ] change speed. F1 lists the controls.

The app owns the queue, picker requests and playback rules. Its Shell host runs the decoder and keeps it active while minimized. The notification panel controls the most recently activated player and returns to its window. Closing the window releases the decoder and audio device.

Run `cargo test -p app-video` to exercise the queue and playback without a device.
