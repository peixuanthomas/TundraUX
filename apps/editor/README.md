# app-editor

Editor selects the [document template](../../crates/sdk/src/document.rs). It tracks the current document generation and decides whether to save, open the next file or close. The document template exposes the revision, preview type and available editing actions. The host supplies the text buffer, file picker, recovery store, Vim session and previews. Settings reads the file association and cursor options declared in `PREFERENCES`. No terminal or user files are required for the App tests.

Run `cargo test --locked -p app-editor`.

[Keyboard help](src/help.rs) covers editing text, reading previews and changing editor settings. Toolbar actions, menus and shortcuts share the [document commands](../../crates/sdk/src/document/commands.rs). Search buttons, result counts and keyboard help use the same next and previous match bindings. The configuration menu shortcut is available on Linux. The host checks the current document mode and permissions on each action.
