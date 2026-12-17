# app-setup

The first-run wizard keeps language and time, theme and border, and icon and motion choices in one draft. Completed steps stay available for review. Previewing a language waits for confirmation from the resource loader. Saving uses a request ID. Failure keeps the draft available for retry, and a reply to an earlier request cannot complete a later save.

The host supplies the available choices, locked fields and terminal capabilities. It checks the account and profile version with SessionServices before completing setup.

Run `cargo test --locked -p app-setup` without a terminal or Shell process.

[Wizard commands](src/help.rs) supply key bindings and localized help together. The host uses them for step changes and option selection, and suppresses repeat presses for save and reset.
