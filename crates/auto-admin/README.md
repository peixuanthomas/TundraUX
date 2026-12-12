# auto-admin

AutoAdmin (AA) handles approval before built-in management operations run, passes passwords, options, and terminal input while they run, and receives the final results.

| Component | Responsibility |
| --- | --- |
| `auto-admin` | Approval state, task input, stop requests, results, and Linux authorization connections |
| Shell | Dialogs, focus, buttons, on-screen keyboard, and page navigation back |
| watchdog | Task creation, panic recording, and thread cleanup |
| platform | Fixed system operations and actual permission checks |

## Modules

| Location | Responsibility |
| --- | --- |
| [`lib.rs`](src/lib.rs) | `AutoAdminJob` owns approval, phase, display snapshot, questions, input handling, and the worker's result. It exposes prompt state to Shell without owning the dialog or focus. |
| [`tasks`](src/tasks.rs) | Starts a supervised job, waits for approval when required, hands off operation events, and finalizes the task and history. |
| [`stop`](src/stop.rs) | Tracks stop and force-stop requests and the state presented while the worker or helper exits. |
| [`linux`](src/linux.rs) | Bridges the job to Linux authorization and helper terminal I/O, including managed cleanup of the authorization process. |

## Operation lifecycle

```mermaid
flowchart LR
    Request[Operation request] --> Policy{AA setting}
    Policy -->|Deny| Rejected[Rejected]
    Policy -->|Manual| Approval[User approval]
    Policy -->|Automatic| OS[System authorization]
    Approval --> OS
    OS --> Task[Execute fixed operation]
    Task --> Interaction[Output, password, or options]
    Interaction --> Result[Completed, failed, or outcome unknown]
```

Shell can attach Add to Launcher to the finished result for a successful package install. The package page supplies the installed targets, and Launcher handles editing and saving the command.

When a task asks a question with two short choices, AA shows numbered buttons. Use the mouse, arrows and Enter, or type the original number. Cancel, restore or keep records is selected by default when available. Long lists keep their text input.

Linux authorization uses a compact, masked sign-in password field. Failed attempts reopen the field empty with a retry message. Cancelling that prompt returns to the previous page after the authorization worker stops. System settings show progress in one place and report the result once. AA retains the task history and any actual terminal output.

AA policies are `manual`, `automatic`, and `deny`. On the Ubuntu image, the owner chooses whether each built-in operation that needs administrator access asks for a password or runs automatically. Changing this choice requires the owner's password. Sign-in, terminal sudo and prompts from the running program keep their usual checks. Portable installations use automatic approval only to skip AA confirmation. Passwords are used only for the current input and are not written to logs, arguments, or configuration.

Approval, execution, cancellation, and results are synchronized to the shared task history. Output is archived in chunks; secret input is not archived. Pages and helpers use stable IDs, and read-only queries and previews are not registered as modification tasks.

Before starting the next operation, AutoAdmin releases watchdog records for completed jobs in the same task group.

Published output, questions, results, and worker completion notify the optional platform host-loop callback after releasing shared display state.

Homebrew operations also use AA. brew runs as the current macOS user, and native installers receive system passwords for Casks through the task terminal.

## Documentation and validation

- [Approval, input, and termination workflow](docs/workflow.md)
- [Authorization connections and revocation](../platform/docs/authorization.md)
- [Task history](../platform/docs/task-history.md)

```sh
cargo test --locked -p auto-admin
```

Shell's AA tests cover dialogs, focus, password masking, and external control snapshots. Linux authorization interactions are validated in the corresponding test environment.
