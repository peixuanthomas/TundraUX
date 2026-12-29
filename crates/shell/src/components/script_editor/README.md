# Shell Script Editor

Loading a PDF switches to the document preview. Video playback runs in its own application.

The document page supplies its own translated search options to the shared inline bar. Switching language preserves the query and replacement text.

Script Editor binds a [document](../../../../sdk/src/document.rs) to script controls and terminal output. It supplies the initial script, syntax language and filename extension, waits for a successful save, tracks debugger sessions, and updates breakpoints after edits. A result from an earlier session or pause cannot overwrite the current variables or stop location. [Launch settings](launch.rs) define the fields, choose between the configured interpreter, script header and file defaults, and check the working directory and debugger requirements. The Run label and launch request use the same check for a saved, unchanged script. The host splits quoted arguments, checks permissions and file identity and starts the requested process. [Debugger state](debugger.rs) applies results and remaps breakpoints on edits, undo and redo. The component supplies each action group and its availability to the template. The component tests use simulated results and do not execute a script.

Run `cargo test --locked -p shell --lib components::script_editor::`.

[Keyboard help](help.rs) covers running scripts, using debugger panes and reading source markers. The editor shares document commands, including search navigation and the Linux configuration menu shortcut. Run, debug and step keys are shared by the controls and help, with availability determined by the current script session.

The script page reports whether the current document is saved and ready to run. The action label and launch check read that value. The host checks the revision of the native script path before starting a process.
