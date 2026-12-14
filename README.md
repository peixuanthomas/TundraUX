# TundraUX

>Please be aware that most of this project are **vibe coded**.

English | [简体中文](docs/README.zh-CN.md) · [Download and run](#run) · [User guide](docs/user-guide.md) · [Documentation](docs/README.md)

TundraUX brings your files, apps and system tools into one terminal. Split the screen into up to four windows and use the keyboard or mouse to switch between them.

![Four windows in one Linux terminal with files, music, observation notes and a web page](docs/screenshots/en-US/workspace.png)

## Make Home your own

Find an app in Launcher and pin it to Home. You can add your own programs and rearrange shortcuts by dragging them.

![A customized Home screen with Browser, Music and Linux system tools](docs/screenshots/en-US/home.png)

## Keep your files and notes together

Open a note from Explorer and switch to reading view to see the formatted draft. You can also preview photos, PDFs and Office documents.

![Explorer above a note with a formatted observation table and links](docs/screenshots/en-US/notes.png)

## Browse the web

Follow links from your notes, compare pages in separate tabs and choose where to save downloads in Explorer.

![Browser with the Moon and Earth pages from NASA Science open in two tabs](docs/screenshots/en-US/browser.png)

## Keep music playing

Add a folder of songs to the queue and minimize Music. Use the notification panel to pause, skip tracks or move through a song.

![Music playing Northern Lights from a local queue in shuffle mode](docs/screenshots/en-US/music.png)

## Play a local video

Open a video in Explorer and drag the timeline to find a scene. Try slowing down [NASA’s animation of the Moon’s phases](https://svs.gsfc.nasa.gov/5415/) to see the surface in detail.

![The Moon animation paused in Editor with the timeline and playback speed controls visible](docs/screenshots/en-US/video.png)

## Manage a Linux machine

Check services, manage software and schedule tasks even without a graphical desktop. Preview the next five runs before scheduling a weekly software update.

![Scheduled tasks showing the next five Monday morning updates before anything is saved](docs/screenshots/en-US/schedule.png)

## Choose your look

Preview colors and window borders on first launch. You can change the theme, icons and motion later in Settings.

![First-run setup previewing the Midnight Bloom theme and rounded window borders](docs/screenshots/en-US/setup.png)

<a name="run"></a>

## Run TundraUX

[Download the archive for your system](https://github.com/peixuanthomas/TundraUX/releases), extract it and open a terminal in the extracted folder. Use at least **108 columns × 20 rows**.

| System | Command |
| --- | --- |
| Linux or macOS | `./tundra-shell` |
| Windows (PowerShell) | `.\tundra-shell.exe` |

The screenshots show the Linux development build. Some system tools are Linux-only, and new features may appear here before they reach a release.

To run from source, enter `cargo run --locked -p shell --bin tundra-shell` in the project folder. See the [technical guide](docs/README-TECHNICAL.md#building-and-running) for requirements and optional features.

Project code is licensed under [GPL-3.0-only](LICENSE). Bundled third-party components retain their own licenses.

---

On the [QEMU branch](https://github.com/peixuanthomas/TundraUX/tree/codex/ubuntu-qemu), still in development, an Ubuntu virtual machine boots directly into TundraUX for first-time setup, sign-in and desktop use.
