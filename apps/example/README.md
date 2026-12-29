# Example App

In **Settings → Reset → Debug**, turn on **Show Example App**. Open Launcher and search for **Example App** or **示例应用**. The switch is off by default. It also controls saved Home shortcuts and the new-app list in the split menu. Turning it off leaves an already open window available until you close it.

## Try a demo

1. Select a row. Type a topic or SDK name in Search and press Enter to narrow the list. Esc clears the search.
2. Use **Try input…** (F2) to choose either input. For example, compare revisions 7 and 8 in **Replace preview**. The first applies the replacement to sample text. The second rejects the stale preview.
3. Use **Open details** (F4) to see the result, SDK names and input together. F1 lists the available commands.
4. Use **Select multiple** and **Run defaults** (F5) to run several demos together. **Clear results** affects only the selected rows.
5. Run **Cancellable task** and press F10 within three seconds. The host cancels that request and the previous result stays visible.
6. Search for **Default apps** and try both inputs. `Demo.LIVE.MP3` matches the longer `.live.mp3` rule and previews `mpv --no-video {file}`. `Demo.mp3` and `Demo.mp4` preview Music and Video Player. These examples do not start a player.
7. Try **Open configuration file** to see how access to global settings affects the action. The demo uses a sample path and leaves your settings untouched.

## What runs

[Example](src/lib.rs) uses a single SDK list and detail page. The template handles search input, sorting, range selection, choices, help, keyboard and pointer controls. The app handles the resulting events, retains localized results by ID and rebuilds the visible records on language changes.

| Group | Examples | Source |
| --- | --- | --- |
| Interface | List selection, grid shortcuts, Launcher command permissions, key bindings, wizard choices, settings and forms | [Catalog and controls](src/samples.rs), [form validation](src/samples/services.rs) |
| Files and text | Picker availability, file names, default apps, archives, transfers, document close, clipboard, search, encoding, cursor controls, scripts, breakpoints, config review and draft recovery | [Documents](src/samples/documents.rs) |
| Services | Alarms, management actions, logs, dashboard layout, metrics, diagnostics, package approval, updates, progress and terminal exit | [Services](src/samples/services.rs) |
| Media and web | Queue and device snapshots, seeking, video volume, URL handling, restoring tabs, downloads and engine recovery | [Playback and web](src/samples/playback.rs) |

The [registered service](../../crates/shell/src/process_host/registry.rs) accepts one typed request per window and returns a report. Only the sample installation delays its reply. The examples use SDK types and rules with in-memory inputs. No request goes to a package manager, file system, shell, device or network. Closing the window discards the results.

## Keeping the examples current

Every SDK capability addition or change must include the matching interactive demo, both language catalogs and tests in the same change. Add each demo to [DEMOS](src/samples.rs) with a stable ID, group, API names and a function for the two inputs. Keep the default path successful. Use the alternate input to demonstrate a different result or a validation failure. Keep side effects simulated.

Run `cargo test --locked -p app-example`, `bash scripts/check-sdk-dependency-boundary.sh` and `python3 -B scripts/check-localization.py`. The [tests](tests/example.rs) drive both inputs for every row in both languages, including the choice and service reply path.
