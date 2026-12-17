# app-command-line

Command Line binds a [terminal session](../../crates/sdk/src/terminal.rs) to the embedded command prompt or a program opened from Launcher. It chooses when to return, keep output visible, restart or ask for confirmation. The page declares the available actions. Settings reads shell choices from `PREFERENCES`. The host manages the child process and terminal input and output.

Run `cargo test --locked -p app-command-line` without a terminal or subprocess.
