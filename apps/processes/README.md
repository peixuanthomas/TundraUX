# app-processes

A process is identified by the PID and the backend identity, so reusing a PID cannot transfer selection to a new process. A paused process can be resumed. Process details link to open files, services and logs.

The view command passes only the sort key, direction and tree option to the next process query. Switching views clears the previous selection.

Run `cargo test --locked -p app-processes` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) covers process commands and batch selection. The listed keys come from the same action declarations as the command buttons.
