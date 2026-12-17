# app-script-editor

Script Editor binds a [document](../../crates/sdk/src/document.rs) to script controls and terminal output. It supplies the initial script, waits for a successful save, tracks debugger sessions, and updates breakpoints after edits. A result from an earlier session or pause cannot overwrite the current variables or stop location. The host checks permissions and file identity and runs the interpreter or debugger. The App tests use simulated results and do not execute a script.

Run `cargo test --locked -p app-script-editor`.

[Keyboard help](src/help.rs) covers running scripts, using debugger panes and reading source markers. The editor shares document commands, including search navigation and the Linux configuration menu shortcut. Run, debug and step keys are shared by the controls and help, with availability determined by the current script session.
