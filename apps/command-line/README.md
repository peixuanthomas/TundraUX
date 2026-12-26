# app-command-line

Command Line binds a [terminal session](../../crates/sdk/src/terminal.rs) to the embedded command prompt or a program opened from Launcher. It chooses when to return, keep output visible, restart or ask for confirmation. The page declares the available actions. Settings reads shell choices from `PREFERENCES`. The host manages the child process and terminal input and output.

Run `cargo test --locked -p app-command-line` without a terminal or subprocess.

[Keyboard help](src/help.rs) covers closing a session and passing keys to the terminal. In the built-in command line, Ctrl+C copies selected text or interrupts the current command when the selection is empty. F1 itself stays with the child process.

[Session commands](src/lifecycle.rs) register SDK rules for argument parsing, completion, delay validation, help and feedback. The host validates native launch options, marks errors with secret values hidden and sends the request to the workspace.

In the built-in prompt, [`/open <appname>`](../../crates/shell/docs/commands.md#opening-an-app-in-a-new-window) opens an app from the split window list while keeping the prompt running. Try `/open editor` or `/open "Command Line"`. Browser and Music reuse their running windows.

Built-in UX commands `/shutdown` and `/reboot` close or restart the current workspace through its normal close flow. Use `--delay SECONDS` to wait, and pass launch options to `/reboot` to select the next run. See the [command reference](../../crates/shell/docs/commands.md#closing-and-restarting-tundraux).
