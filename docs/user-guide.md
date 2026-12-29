# TundraUX user guide

This guide takes you from first launch to everyday tasks. On pages with contextual help, press **F1** or select **Help** in the header to see the shortcuts for that page.

- [Install and start](#install-and-start)
- [Navigate and arrange windows](#navigate-and-arrange-windows)
- [Browse and edit files](#browse-and-edit-files)
- [Listen to music and browse the web](#listen-to-music-and-browse-the-web)
- [Launch programs and run commands](#launch-programs-and-run-commands)
- [Manage the system and view its status](#manage-the-system-and-view-its-status)
- [Use Clock, weather, and appearance settings](#use-clock-weather-and-appearance-settings)
- [Update or troubleshoot](#update-or-troubleshoot)

## Install and start

1. Download the archive for your OS and architecture from the project's releases. On Linux x86_64 choose the filename ending in `-portable.tar.gz`. On Windows and portable Linux, you can [upgrade from v2.3.0 to v3](../crates/update-service/docs/update.md#installing-v3-after-v2) in **Settings → Update**. From v2.2.1, install v2.3.0 first. See the [v2 release notes](packaging/releases/v2.2.1.md#download-and-installation) for the v1 data compatibility notice.
2. Extract it somewhere permanent. Keep `tundra-shell`, `assets/`, and `vim/` together, plus the installation marker when one is included.
3. Open a terminal in that directory. On Linux or macOS run `./tundra-shell`; in PowerShell on Windows run `./tundra-shell.exe`. The Linux archive also has `./install-tux.sh`, which puts `tux` on your PATH through `~/.local/bin`. Optional desktop integration and package requirements are in the [Linux runtime guide](packaging/linux/README-LINUX.txt).
4. Start with a terminal of at least **108 columns × 20 rows**. On first use, choose your language and display time zone, then your theme and window frame, then your app icons and motion. Linux uses the system time zone by default. Press **F10** to continue or open Home on the last step. **F9** opens Home directly with the default appearance.

Click a completed step on the left to revisit it. Your choices stay in place. The mouse wheel scrolls through a list, and clicking a row selects it.

The image icon option is available when the terminal confirms graphics support at startup. Otherwise setup selects ASCII and explains why the image option is disabled. This fallback preserves the icon preference in a file supplied with `--config`. Options supplied with `--set` appear locked for the current run.

When setup finishes, Home opens with a one-time guide. Click the title to open the power menu, the status area to view notifications or the time to open Clock. Each action also closes the guide. To go straight to Home, click **Close** or press **Esc**.

Launch as your normal OS user; TundraUX uses that account for file access and saved preferences. Linux system operations that need more permission ask for authorization separately. To build from source instead of using an archive, follow [Building and running](README-TECHNICAL.md#building-and-running).

## Navigate and arrange windows

Home starts with **Explorer**, **Launcher**, **Browser**, **Settings**, and **Packages**, in that order. Open **Launcher** for other apps. Click a tile or select it with the arrow keys and press **Enter** or **Space**. Press **F2** to rearrange the tiles. Inside a page, **Tab** and **Shift+Tab** move between regions, and arrow keys usually move within the active region. Where a text field is focused, shortcut keystrokes are treated as text.

| What you want to do | How |
| --- | --- |
| Read help or a status message | Select **Help** or press **F1**. Click the status text beside the title for the full message and recent warnings. The message updates while the panel is open. Use **×** on a card or **Clear all**. Press **Esc** to return. |
| Go back or dismiss an overlay | Press **Esc** or click the header’s **Back** button to cancel the top dialog, menu, drag, or edit. Press again to return to the previous location in the focused app. At its starting page the app stays open. Vim and terminals handle their own **Esc**. |
| Open the power menu or Tasks | Click the title at the top left of any page, or press **Esc** on idle Home. Choose **Tasks** to see running work. **Esc** closes the menu. |
| Minimize, restore, or close | Use the window frame's **Minimize** or **Close** button. In the bottom window bar, click a title to focus or restore it, or click its **×** button to close it normally. |
| Split the workspace | Choose **Split → Left/right** or **Top/bottom**, then pick an app or a minimized window. Cancel the chooser to undo that split. Repeat where space permits, up to four panes. |
| Resize split windows | Hold the left mouse button in the gap between windows and drag. The outlines follow the pointer. Release to apply the size or press **Esc** to cancel. |
| Swap two windows | Hold the left mouse button on a window title and drag it to another pane. The original window dims. Release over the highlighted pane to swap the two windows, or press **Esc** to cancel. Dragging A onto C changes A B C to C B A. |
| Make a pane full screen | Choose **Split → Full screen**. Other panes minimize and remain available in the window bar. |
| Open another instance | Use **New session** when available in the entry or window menu. Opening an existing app normally restores its current window. |

When one app opens content in another, such as Logs opening a read-only Editor, close the new window to return to the original app. A split workspace temporarily uses the first unfocused pane and restores it afterward. A single pane tries left/right, then top/bottom, then temporarily replaces the original window.

Press **Ctrl+Q** to close the focused window. Unsaved edits and running commands get the same confirmation as the window’s × button. Vim keeps its own **Ctrl+Q**.

Outside the editor canvas and native terminal areas, press **Ctrl+W**, release it, then press a second key: **v** / **s** split, **arrows** or **h/j/k/l** change focus, **o** makes the pane full screen, **b** minimizes, **w** lists windows, **n** opens notifications, and **q** closes normally. **Ctrl+W** followed by **Shift+X** force stops the window and can lose unsaved work. Use the frame buttons when the app itself handles Ctrl+W.

For three portrait windows, choose **Split → Left/right** or press **Ctrl+W** then **v**, pick an app, then repeat from either pane. The new pane opens immediately to its right. At 146 × 48, each window is 48 columns wide with 46 × 44 cells for its app.

In a 2×2 grid, drag the vertical gap in one row to change just that row’s widths, or the horizontal gap in one column to change just that column’s heights. If the two gaps no longer line up, drag one back toward the other. It snaps into place within one cell. Once aligned, you can resize in either direction again.

With the default 46 × 16 content minimum per pane, left/right needs 108 × 20 cells and three columns need 146 × 20. At 108 × 39 you can split a pair top/bottom on one side for a T layout or on both sides for a 2×2 grid. A child application can ask for more space. Enlarge the terminal to show panes hidden by a resize or to bring back a pending save confirmation. See [all window controls](../crates/shell/README.md#windows) and the [on-screen keyboard](../crates/shell/docs/session.md#on-screen-keyboard-for-aa-and-command-line).

## Browse and edit files

- **Open a location:** Beside the path, **<** and **>** follow your visits and **^** opens the parent folder. **Esc** goes back one visit. **Ctrl+L** (**Cmd+L** on macOS) edits the path. Use **Tab** or **Shift+Tab** to focus the sidebar or file list, arrows to select, and **Enter** to open. Find sorting and file details under **More** and shortcuts under **F1**. In Trash, **Properties** also shows where a file will be restored.
- **Organize files:** In the file list, **N** creates a folder, **T** creates a text file, **F2** renames, **C/X/V** copies, cuts, or pastes, and **Delete** moves items to Trash where supported. Right-click or press **Shift+F10** to see the current entry's actions. In a regular directory, the empty-area menu can open Command Line in that directory.
- **Act on several entries:** Use the selection toggle, **Ctrl/Cmd+click** for individual entries, **Shift+click** for a range, or **Shift+Enter** to toggle the current row. **Ctrl/Cmd+A** selects all, **Ctrl/Cmd+I** inverts selection, and **Ctrl/Cmd+Shift+A** clears it. [Multi-selection](list-selection.md) spells out what stays selected when you filter, sort, or refresh.
- **Create an archive.** Select files or folders and choose **More → Compress to…** or use the right-click menu. Pick a format and output path, then press **F10**. ZIP, 7z, and RAR accept a password for this operation. TAR and TAR.GZ (including `.tgz`) use plain archives.
- **Extract an archive.** Open it, keep the suggested sibling folder or edit the destination, then press **F10**. If the password prompt returns, enter the password to retry. An occupied destination offers **Keep both**, **Replace**, **Skip**, and **Cancel**. You can cancel a running task from Explorer. Extraction accepts single-volume archives and rejects links and entries that would write outside the destination.
- **Undo a move or rename:** Use **Undo Move/Rename** in Explorer or **Ctrl/Cmd+Z** while browsing. Explorer windows in this run share the file clipboard and undo history. Cross-volume moves, replacements, and directory merges cannot be undone. Undo also refuses when the original location is occupied or the moved object has changed identity.
- **Open and save in Editor.** **File → Open**, a first save, and **Save As** show the file picker in the current window. Choose a file, or choose a folder and enter a filename for saving. The picker closes and returns you to the Editor. **Tab** moves between save controls, **F10** submits, and **Esc** cancels. **F8** switches between the standard editor and real Vim for the current window.

Markdown files opened in the standard editor are edited as source text. In Vim, commands such as `:w` and `:wq` go through the workspace's save checks. Linux also has a Script Editor with run and debug actions. See [Editor and script workspace](source-editor.md) for the editing, Vim, and Bash debugger controls.

Use **Ctrl+C**, **Ctrl+X**, and **Ctrl+V** in the ordinary editor, a search box, or an editable form. TundraUX shares copied text between your windows until you sign out or close the workspace. Paste from your terminal emulator to type outside text into the focused field.

Open a local video in Explorer or launch [Video Player](source-editor.md#video-playback) and press **O**. Minimize the window and click the header status to control playback. The built-in decoder works offline, including on first use. Use Space to pause, the arrow keys to seek or set the volume, and `[` or `]` to adjust playback speed.

### Choose default apps

Open **Settings → Default apps**. Search for a suffix such as `.mp3`, an app name or part of a command. Press **Enter** or click a row to change it. Choose **Add extension** for a new suffix. A leading dot is optional, and `.MP3` and `.mp3` refer to the same entry. For a file such as `notes.d.ts`, an explicit `.d.ts` rule takes precedence over `.ts`.

To use a terminal player for several formats, follow these steps.

1. Search for **Music** and choose **Select Multiple**. Check `.mp3`, `.flac` and `.wav`. You can also use **Ctrl/Cmd+click**, **Shift+click** or **Shift+Enter**.
2. Choose **Edit → Custom command** and enter `mpv --no-video {file}`. Press **Enter** to save. You can change each suffix separately later.
3. In Explorer, select the tracks and press **Enter**. If all use the same command, it starts once in a new terminal with the paths in list order. A successful exit closes the terminal. If the program fails, the terminal retains its output.

Use a program installed on your computer. Quote arguments containing spaces and use `{file}` at most once as a separate argument. Omitting it appends all paths. The command runs directly, without shell expansion. Only enter commands you trust.

**Restore defaults** applies to the selected rows. By default, HTML pages open in Browser, supported audio in Music, archives in the extraction dialog and supported documents in Editor. Other files open with the system default. These choices apply inside TundraUX. Existing custom editor associations remain in effect until changed.

### Edit the configuration file

Choose **Settings → System → Open configuration file** to edit the active TOML in the built-in editor. If you started with `--config`, this opens the selected file. Press **Ctrl+S** to save. If the draft contains a mistake, the warning identifies the field or TOML line and column. The attempted change is ignored, the saved file stays intact and your draft remains open for correction. See [file association examples](../crates/storage/README.md).

## Listen to music and browse the web

Open **Browser** from Home and **Music** from Launcher. If either shortcut is missing from Home, use **Add to Home** in Launcher.

### Play a local queue

Open an audio file in Explorer or press **O** in Music to browse files inside the player window. Pick one or several files and press **F10**. **Add folder** queues audio files directly inside the chosen folder. Supported recordings include MP3, PCM WAV, FLAC, Ogg Vorbis, M4A with AAC-LC, and ADTS AAC. The encoding determines whether a particular file can play.

Use **↑/↓** and **Enter** to start a track. Press **Space** to pause or continue, **←/→** to seek five seconds, **+** or **−** to adjust the player volume, and **M** to mute. You can also drag the time and volume sliders. Use the queue controls to move or remove tracks and cycle through sequential, shuffle, repeat-one and repeat-all playback. If your speakers disconnect, refresh the output list, choose an available device and resume.

Minimize Music or split the workspace before opening Browser. Opening another recording in Explorer sends it to the same player. Closing Music or quitting TundraUX stops playback.

### Visit a site

The first launch offers an optional download of Brave's stable Chromium engine for Linux x86-64, Windows x86-64 or Apple Silicon macOS. Review the version, size and destination. Choose **Download and install** in Browser or press **Enter**. If the version check is still running, the download starts when it finishes. TundraUX verifies the signed checksum, checks the archive and tests startup before activating the engine. Use **Settings → Application settings → Browser** to check for updates, reinstall, restore a previous working version or uninstall. Finish pending transfers before changing engines. If you close Browser during installation or after choosing a download destination, press **Esc** in the confirmation to keep the task running. See [installation and recovery](../crates/update-service/docs/update.md).

Press **Ctrl+L**, enter a web address or keywords and press **Enter**. Search defaults to Google. **More → Browser settings** opens the browser page in system settings, where you can change your search engine. Settings opens below Browser when both windows fit. On shorter screens it opens full screen. Click **×** to return to your previous layout. In Explorer you can enter an HTTP or HTTPS link in the path field. In Markdown reading view click a link. In a rich document use **Ctrl+click** or place the caret on the link and press **Ctrl+Enter**.

| Task | Control |
| --- | --- |
| Go back, forward or refresh | **Alt+←**, **Alt+→**, **F5**. Choose **Refresh** under **More**. While loading, **Go** becomes **Stop**. |
| Open, switch or close a tab | **Ctrl+T**, **Ctrl+Tab**, or the **×** on each tab. The **+** after the tabs opens a new tab with up to four bookmarks per row. Click a title to visit the site or scroll to see more. Scroll the tab strip to see more tabs. |
| Follow a link or fill a form | **Tab** or **Shift+Tab** to move focus, **Enter** to activate. Type to filter options in a selection list. **Esc** returns from editing. |
| Copy, paste, find or zoom | Select text and use **Ctrl+C** or **Ctrl+V**. **Ctrl+F** opens Find. **F3** repeats the search. **Ctrl++/−** changes page zoom. |
| Save or revisit a page | **Ctrl+D** edits a bookmark. Use **More** for bookmarks, history, downloads and copying the current address. |

Graphical icons default to **Original view**. ASCII icons and terminals without image support default to **Text view**. With Sixel, Kitty or iTerm2 support you can switch views without losing form values. The view switch applies to the current window. Reopening Browser uses the global icon setting again.

Choose **Reading mode** in the footer to center each line with one blank row between lines. Links appear as plain text. Buttons and forms are hidden. Pictures are centered when the terminal supports them. Otherwise you see centered image descriptions. **Exit reading** returns to the previous view. Switching tabs or loading a new document also ends reading mode.

Use **Original view** for embedded controls and manual verification. If a site refuses access (HTTP 403) or limits requests (HTTP 429), retry later or choose **More → Open in system browser**. This passes the current address only. The two browsers have separate sign-in sessions. The browser samples up to 30 frames per second. Actual video smoothness depends on terminal graphics throughput. DRM playback is unsupported.

### Move files between Browser and Explorer

Review the source, filename and available size, then choose a destination in the file picker inside Browser. Existing names get a numbered suffix. Browser-generated files may begin in private temporary storage before you choose a destination. Use **Ctrl+J** to check progress, cancel, open a finished file or show its folder. Programs and scripts never run automatically. To upload, review the requesting site, choose the allowed file or files in Explorer and press **F10**. **Esc** cancels.

The browser has a private user profile. Removing the engine keeps bookmarks, history and site data. Under **Privacy and data**, clearing site data signs you out of websites and restarts Browser if it is running. Deleting personal browser data requires a separate confirmation and leaves saved files in place. [中文操作与系统验收](daily-apps.md)

## Launch programs and run commands

Open **Launcher** and type an app’s name in your current interface language. An exact name is selected first. **Enter** opens the selected result and **↓** moves into the results. Search also looks at descriptions, paths, commands and types. **Esc** clears the search, then returns to the screen that opened Launcher. Launcher lists available built-in and user-added apps, including apps removed from Home. Use a tile’s right-click menu to add or remove a Home shortcut. In organize mode, draggable names on both pages show **#**. Drag anywhere on a tile and release at the vertical line. Right-click empty space in Launcher to add a custom entry. **F4** opens Run settings for supported entries.

In **Command Line**, type a normal command such as `pwd` (Unix) or `cd` (Windows) to use the OS command interpreter. Prefix a TundraUX command with a slash, for example `/help` or `/doctor`; from an external terminal, use `tundra-shell help` or `tundra-shell doctor` without the slash. The built-in session keeps its working directory and exported environment. At the end of the input, **Right** cycles completion candidates and **Tab** accepts the gray suggestion. Type `exit` to close that session normally.

Drag over terminal output and press **Ctrl+C** to copy the selection. **Ctrl+V** pastes from TundraUX. Press `Ctrl+\` to interrupt the foreground program. Right-click or press **Shift+F10** for the same actions. Hold **Shift** to select or open the menu when a child program handles mouse reporting. These controls also work in Script Output and Launcher terminal windows.

In the built-in Command Line, **Ctrl+C** also interrupts the current command when no text is selected. You can then type another command at the same prompt.

To choose which shell runs system commands, open **Settings → Applications → Command Line → Shell**. Windows offers CMD, Windows PowerShell, and PowerShell 7 (`pwsh.exe`). macOS and Linux offer sh, Bash, Zsh, and Fish. Start a new Command Line session to apply the change. PowerShell 7 and Fish must be available on PATH when TundraUX starts.

See the [CLI command reference](../crates/shell/docs/commands.md) and [external UI control](../crates/shell/docs/ui-control.md). External input is off by default; turn it on in **Settings → System → Shell UI commands**.

## Manage the system and view its status

On Linux, open the [system management tools](../crates/platform/docs/linux-management.md) in Launcher for services, processes, packages, network, disks, users, firewall, SSH, backups, and scheduled tasks. **Packages** uses [Homebrew](../crates/platform/docs/homebrew.md) on macOS and [WinGet](../crates/platform/docs/windows-packages.md) on Windows. A visible entry can still depend on a native tool or service; check its details or run `tundra-shell doctor` if it is unavailable.

For a system change, review the targets and choose the action. AutoAdmin shows approval, interactive prompts, and progress for supported operations. System authorization can still be required after you approve the task. Open **Tasks** from Launcher to return to pending input or inspect task output. If the outcome is unknown after a disconnect, refresh the real system state before you retry. See [AutoAdmin](../crates/auto-admin/docs/workflow.md) and [task history](../crates/platform/docs/task-history.md).

**System Status** shows processor, memory, storage, and network metrics. Press **E** to edit the widget layout and **Ctrl+S** to save it. Use **Diagnostics** to check prerequisites and **Logs** to inspect runtime events, incidents, or available system logs. The [log guide](../crates/runtime-log/docs/logs.md) covers filters, following, and export.

## Use Clock, weather, and appearance settings

- **Clock:** Select the clock in the header or open **Clock** from Launcher. **N** opens the creation dialog for an alarm or countdown and **M** manages the selected entry. Clock windows share your items. On Linux, the clock follows the OS time and timezone.
- **Weather:** The workspace shows weather after the configured period of inactivity. Settings controls the screen timeout and weather location. Press a key or tap to return to your open windows without signing in again.
- **Top bar:** Click the title for the power menu and Tasks, or click the status for notifications. **Settings → System → Top bar contents** controls status alignment and the visibility of Help, time, and Back. With **Show Back button** on, the upper-right corner shows **Esc** and its current action. A dimmed **Esc** means the tool has no step to go back. On idle Home, click **Esc Power menu** to open the menu.
- **Appearance and input:** Choose **Settings → Appearance → Color scheme** to change the app background, page surfaces and accent together. Full color offers Tundra, Night, and the 20 reference schemes. Older profiles keep their colors until you choose a scheme. You can also change language, icons and motion in Settings. ASCII icons work in terminals without image support. Use the header's keyboard button for supported text fields and embedded terminals.
- **Settings → Reset** offers **Reset all settings** to restore workspace and personal preferences while keeping alarms, drafts, history, and Launcher entries. **Reset user data** also clears saved TundraUX data, cache, and logs. Both actions ask for confirmation and restart the app. If an open document has unsaved changes, its usual save prompt appears first.

## Update or troubleshoot

- **Update the portable app:** On Linux, open **Settings → Update** and choose **Release** for the stable portable archive or **Beta** to build a selected commit from the Git tree. Windows uses the source update screen too. macOS has no built-in application updater; use the matching release archive or build locally. See [update requirements and rollback](../crates/update-service/docs/update.md).
- **Something does not open:** From another terminal, run `tundra-shell doctor` and `tundra-shell debug paths` to see missing capabilities and resolved data directories. If `tundra-shell` is not on PATH, use its executable in the portable directory.
- **A window is stuck:** Try a normal close first. If it cannot respond, [watchdog commands](../crates/shell/docs/commands.md#watchdog) can list or stop the window from a second terminal under the same account, even when external UI control is disabled.
- **A session stopped or data failed to load:** Check the next-startup message, the Logs app, and any reported backup paths. Back up your configuration and state before using [the data reset command](../crates/shell/docs/commands.md#data-reset), which deletes saved data.
