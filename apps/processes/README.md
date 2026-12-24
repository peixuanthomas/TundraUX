# app-processes

A process is identified by the PID and the backend identity, so reusing a PID cannot transfer selection to a new process. For a range selection, the app receives the process IDs resolved by the list and keeps only valid targets when records refresh. A paused process can be resumed. Process details link to open files, services and logs.

The process list identifies names, process IDs, percentages and byte sizes by service field ID. The host sizes each column. Both CPU column names use the same localized label.

The view command passes only the sort key, direction and tree option to the next process query. Switching views clears the previous selection.

Run `cargo test --locked -p app-processes` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) covers process commands and batch selection. The listed keys come from the same action declarations as the command buttons.
