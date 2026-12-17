# app-explorer

File Explorer prepares records for the visible range, including relative search results and extension visibility. It owns the actions, menus and forms available for a folder, Trash, the editor and file pickers. It checks the current selection on submission and returns native paths independently of how names were displayed. The file service owns directory access, platform checks, the shared clipboard, transfers and undo. The host supplies current selection and navigation facts and applies each requested operation to the original window.

The app also registers its preferences with Settings through the SDK.

Run `cargo test --locked -p app-explorer` without a terminal or access to the selected files.

[Keyboard help](src/help.rs) covers browsing folders, changing files and using file pickers. The [actions](src/commands.rs) supply keys for the toolbar, menus, help and dispatch. The active folder and selection determine which action can run.
