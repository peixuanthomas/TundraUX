# app-explorer

File Explorer defines commands, menus and forms for folders, Trash, the editor and file pickers. It returns native paths independently of how names were displayed.

The [browser](src/browser/mod.rs) owns the selected paths, navigation history, available destinations, delete confirmation, conflict prompts and preferences. The UI Kit converts keys, taps and drags to path-based selection and transfer requests. Foreground and background transfers use the same rule for applying a choice to the remaining files. Explorer uses one [filter](src/browser/listing.rs) for local and recursive results, orders rows by the chosen column and removes selections that disappeared. [Open rules](src/browser/open.rs) use the registered readers’ file recognizers and the current user's associations to choose a directory, editor, archive, music queue, launcher or system opener.

[File properties](src/properties.rs) and directory rows share size and attribute labels. The dialog shows the original location in Trash, any opening restriction and a selection count when there is no single item.

The [archive dialog](src/archive.rs) selects names and formats, keeps native paths intact, resolves collisions and supplies localized form labels. The file service checks the destination identity again before replacing a file.

[Locations](src/locations.rs) chooses the startup and picker folders, orders shortcuts and retains known volumes when a scan fails. The host supplies native directory and volume information. The save picker validates one filename for both Save As and downloads using the same SDK check as the file service. Explorer also supplies the message for an unavailable Save As destination.

The host registers the browser, location, property and archive rules through SDK types and stores a separate browser state for each window. The file service provides borrowed directory records, checks permissions and performs native reads, transfers, shared clipboard operations and undo. Navigation history changes only after a directory read succeeds.

The app also registers its preferences with Settings through the SDK.

Run `cargo test --locked -p app-explorer` without a terminal or access to the selected files.

[Keyboard help](src/help.rs) covers browsing folders, changing files and using file pickers. The [actions](src/commands.rs) supply keys for the toolbar, menus, help and dispatch. The active folder and selection determine which action can run.
