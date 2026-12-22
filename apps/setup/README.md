# app-setup

The first-run wizard keeps language and time, theme and border, and icon and motion choices in one draft. Completed steps stay available for review. Previewing a language waits for confirmation from the resource loader. Saving uses a request ID. Failure keeps the draft available for retry, and a reply to an earlier request cannot complete a later save.

Setup maps each wizard field to its preference key. Enter advances from a choice and activates focused navigation buttons. Space cycles switches and leaves list selections unchanged.

The host supplies available languages, themes, locked fields, launch overrides and terminal capabilities. Setup selects the initial values and builds the preferences to save, including the system timezone choice, custom timezone IDs and graphics fallback. Resetting the appearance keeps the chosen language and timezone. The host checks the account and profile version with SessionServices before completing setup.

Run `cargo test --locked -p app-setup` without a terminal or Shell process.

[Wizard commands](src/help.rs) supply key bindings and localized help together. The host uses them for step changes and option selection, and suppresses repeat presses for save and reset.
