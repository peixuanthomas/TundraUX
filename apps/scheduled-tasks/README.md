# app-scheduled-tasks

The app chooses between the step-by-step form and the advanced task editor. The current schedule determines whether Pause or Resume is available. The host requests a preview before applying the draft.

Run `cargo test --locked -p app-scheduled-tasks` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) covers batch controls and the limits of scheduled task history.
