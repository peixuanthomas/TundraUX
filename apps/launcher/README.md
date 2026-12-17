# app-launcher

Launcher accepts the current account's catalog and returns matching grid IDs. Search checks the localized name, description and custom entry type. An exact name takes priority when searching. Empty results cannot activate a former selection. Organizing and entry changes require management access. Removing a saved entry asks for confirmation and keeps the file.

Locating a file matches the catalog's native path. A command can prefill the add form without saving. Pinning an item publishes the change only after the host confirms the new shortcut list.

The host supplies the catalog, checks executable permissions and persists accepted changes. Run `cargo test --locked -p app-launcher` without a terminal or Shell process.

Launcher chooses which toolbar actions to show and enable for the current selection and account. The toolbar, [keyboard help](src/help.rs) and keyboard input use the same SDK grid action keys. Typing into Search still edits the query.
