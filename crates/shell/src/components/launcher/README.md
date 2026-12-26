# Shell Launcher

Launcher accepts the current account's catalog and returns matching grid IDs. It applies a saved order or column sort and keeps the selection by ID across catalog refreshes. When an entry disappears, Launcher selects the closest remaining position. After a batch addition it reports skipped entries and selects the last successful addition. Search checks the localized name, description and custom entry type. An exact name takes priority when searching. Empty results cannot activate a former selection. Organizing and entry changes require management access. Removing a saved entry asks for confirmation and keeps the file.

Locating a file matches the catalog's native path. A command can prefill the add form without saving. The host sends the shortcut list resolved from the Home defaults and the saved profile. Pinning an item publishes the change only after the host confirms the new list.

The component chooses menu actions, validates names and commands, and keeps the name, text icon and exit behavior when converting a program to a command. Its launch policy handles direct launches, confirmation, embedded terminals and the choice of interpreter. Home and workspace requests use the same policy while Launcher is closed. The launch service reads the current record, verifies access and paths, and persists accepted changes.

The [icon editor](../../../../ui/src/screens/launcher/edit.rs) rejects pastes with unsupported control characters or too many rows and fits text to the icon canvas. The launch service validates the result. Launcher decides when to switch between icons and details. Search, the list and launch confirmations use the same localized categories.

Run `cargo test --locked -p shell --lib components::launcher::` without a terminal or Shell process.

Launcher chooses which toolbar actions to show and enable for the current selection and account. The toolbar, [keyboard help](help.rs) and keyboard input use the same SDK grid action keys. Typing into Search still edits the query.

Reordering identifies both the moved entry and its neighbor by ID. The icon grid and details list share the current entry when changing views.

Launcher supplies search, action, details, edit and confirmation labels through the grid page and effects. Home and the workspace call the same launch policy directly, including when Launcher is closed. It sends addition results and view changes through the same event interface.
