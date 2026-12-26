# Shell Setup

The first-run wizard keeps language and time, theme and border, and icon and motion choices in one draft. Completed steps stay available for review. Previewing a language waits for confirmation from the resource loader. Saving uses a request ID. Failure keeps the draft available for retry, and a reply to an earlier request cannot complete a later save.

Setup maps each wizard field to its preference key. Enter advances from a choice and activates focused navigation buttons. Space cycles switches and leaves list selections unchanged.

The host supplies available languages, themes, locked fields, launch overrides and terminal capabilities. Setup selects the initial values and builds the preferences to save, including the system timezone choice, custom timezone IDs and graphics fallback. Resetting the appearance keeps the chosen language and timezone. The host checks the account and profile version with SessionServices before completing setup.

Run `cargo test --locked -p shell --lib components::setup::` without a terminal or Shell process.

[Wizard commands](help.rs) supply key bindings and localized help together. UI uses them for step changes and option selection and handles key repeats for save and reset.

Setup declares each step, choice, review action and preview in [its wizard page](page.rs). The UI turns keyboard and pointer input into stable field, option and action IDs. Theme and locale refreshes keep the selected values and the component revalidates their availability before applying them. The host accepts and persists the requested preferences through the existing account services.
