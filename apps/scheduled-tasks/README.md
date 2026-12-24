# app-scheduled-tasks

The app chooses between the step-by-step form and the advanced task editor. The current schedule determines whether Pause or Resume is available. When an edit starts, the app fills in daily, weekly and one-time fields from the existing cron or systemd rule. Expressions that cannot be represented in those fields stay unchanged in the advanced editor. The host supplies the current date and native task data, then requests a preview before applying the draft.

The App declares which service and account choices to request and which field stores a selected script's directory. When editing a native task it preserves explicit form values, fills missing names and accounts from the record and reads the cron time zone. The management page creates an SDK draft. The host supplies field edits, native path results and preview replies. The [draft](src/draft.rs) chooses when to request a preview, rejects stale replies and enables submission only for the values that passed review.

Run `cargo test --locked -p app-scheduled-tasks` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) covers batch controls and the limits of scheduled task history.
