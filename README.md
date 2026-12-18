# TundraUX

>Please be aware that most of this project are **vibe coded**.

English | [简体中文](docs/README.zh-CN.md) · [Download and run](#run) · [User guide](docs/user-guide.md) · [Documentation](docs/README.md)

TundraUX lets you split one terminal into up to four windows for files, apps and system tools.

![Four windows in one Linux terminal with files, music, observation notes and a web page](docs/screenshots/en-US/workspace.png)

## Make Home your own

Turn on **Image icons** for the five default shortcuts, then pin your favorite apps from Launcher and drag them into place.

![Linux Home with image icons for Explorer, Launcher, Browser, Settings and Packages](docs/screenshots/en-US/home.png)

## Keep your files and notes together

Switch a Markdown draft to reading view to see formatted tables and links, or preview photos, PDFs and Office documents.

![Explorer above a note with a formatted observation table and links](docs/screenshots/en-US/notes.png)

## Browse the web

Follow a link from your notes, compare pages in separate tabs and choose where to save downloads in Explorer.

![Browser with the Moon and Earth pages from NASA Science open in two tabs](docs/screenshots/en-US/browser.png)

## Pick up where you left off

Turn on **Restore previous tabs** in Browser settings to reopen your pages the next time you launch Browser.

![Browser settings with Restore previous tabs turned on](docs/screenshots/en-US/tabs.png)

## Keep music playing

Shuffle a folder of songs and control playback from the notification panel while Music is minimized.

![Music playing Northern Lights from a local queue in shuffle mode](docs/screenshots/en-US/music.png)

## Play a local video

Drag the timeline in [NASA’s Moon phase animation](https://svs.gsfc.nasa.gov/5415/) to a scene you like, then watch it at half speed.

![The Moon animation paused in Editor with the timeline and playback speed controls visible](docs/screenshots/en-US/video.png)

## Get help as you type

Type `/config set motion r` and press **Tab** to complete the suggested value, `reduced`.

![Command Line showing colorful text from rolltext and rainbowtext, motion options and a Tab completion hint](docs/screenshots/en-US/command-line.png)

## Find a software package

Filter installed packages by name and select one to see its version and description alongside the results.

![Packages filtered by alsa with the version and description of alsa-utils on the right](docs/screenshots/en-US/packages.png)

## Schedule tasks on Linux

Set up a weekly software update and check the next five runs before saving the schedule.

![Scheduled tasks showing the next five Monday morning updates before anything is saved](docs/screenshots/en-US/schedule.png)

## Choose your look

Preview themes and window borders during setup, then change colors, icons or motion anytime in Settings.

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
