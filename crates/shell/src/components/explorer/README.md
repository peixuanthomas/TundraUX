# Shell Explorer

File Explorer defines commands, menus and forms for folders, Trash, the editor and file pickers. It returns native paths independently of how names were displayed.

File selection runs inside the requesting window. Pickers allow navigation and selection without file transfers, deletion, terminal launches or global preference changes. Save dialogs can also create a destination folder.

The [browser](browser/mod.rs) owns the selected paths, navigation history, available destinations, delete confirmation, conflict prompts and preferences. The UI Kit converts keys, taps and drags to path-based selection and transfer requests. Foreground and background transfers use the same rule for applying a choice to the remaining files. Explorer uses one [filter](browser/listing.rs) for local and recursive results, orders rows by the chosen column and removes selections that disappeared. [Open rules](browser/open.rs) use the registered readers’ file recognizers and the current user's associations to choose a directory, editor, archive, music or video queue, launcher or system opener.

Settings → Default apps uses the same [open rules](browser/open.rs) as Explorer. The longest matching suffix takes priority, ignoring case. Without a matching override, Explorer keeps the saved Editor extensions and the default routes for web pages, audio, video, documents and archives. Explicit Edit and Extract actions bypass suffix overrides. Platform restrictions and Trash rules still apply.

For a selection using the same command, Shell opens one terminal. Each path is a separate argument in the order shown. A standalone `{file}` marks where to insert the paths, or they are appended when the placeholder is omitted. Selecting files for a single built-in player opens a music or video queue. Other mixed selections have Open disabled.

[File properties](properties.rs) and directory rows share size and attribute labels. The dialog shows the original location in Trash, any opening restriction and a selection count when there is no single item.

The [archive dialog](archive.rs) selects names and formats, keeps native paths intact, resolves collisions and supplies localized form labels. The file service checks the destination identity again before replacing a file.

[Locations](locations.rs) chooses the startup and picker folders, orders shortcuts and retains known volumes when a scan fails. The host supplies native directory and volume information. The save picker validates one filename for both Save As and downloads using the same SDK check as the file service. Explorer also supplies the message for an unavailable Save As destination.

Shell uses Explorer’s browser, location, property and archive rules directly and stores a separate browser state for each window. The file service provides borrowed directory records, checks permissions and performs native reads, transfers, shared clipboard operations and undo. Navigation history changes only after a directory read succeeds.

Settings reads Explorer’s preferences directly from the Shell catalog.

Run `cargo test --locked -p shell --lib components::explorer::` without a terminal or access to the selected files.

[Keyboard help](help.rs) covers browsing folders, changing files and using file pickers. The [actions](commands.rs) supply keys for the toolbar, menus, help and dispatch. The active folder and selection determine which action can run.
