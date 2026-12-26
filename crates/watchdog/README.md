# watchdog

`watchdog` provides the workspace guardian and the in-process runtime for managed tasks, panic boundaries, operation journals, resource cleanup, and incident reports. Worker executables create a `WatchdogRuntime`; libraries use the existing instance through `AppWatchdog`.

## Modules

| Location | Responsibility |
| --- | --- |
| [`supervisor`](src/supervisor.rs), [`supervisor/`](src/supervisor/) | Guardian-side registry, event-loop health probes, verified process ownership, native resource containment and termination, and worker launch. |
| [`runtime`](src/runtime.rs), [`config`](src/config.rs) | Initialize each worker's watchdog, register apps, define panic boundaries, and set paths, retention and recovery policy. |
| [`task`](src/task.rs), [`owned_task`](src/owned_task.rs), [`resource`](src/resource.rs) | Run managed work with cancellation and replay policies, own low-level asynchronous adapters, and track resources that require cleanup. |
| [`journal`](src/journal.rs), [`durable`](src/durable.rs) | Persist operation checkpoints, recover pending work, and replace or remove journal data durably. |
| [`model`](src/model.rs), [`error`](src/error.rs), [`log_error`](src/log_error.rs) | Define identities, runtime events, error/report data, and capture structured error details for runtime logs. |
| [`report`](src/report.rs), [`report_catalog`](src/report_catalog.rs), [`sanitize`](src/sanitize.rs), [`writer`](src/writer.rs) | Build and redact incident data, persist reports and run markers, and list prior incidents subject to retention. |

## Workspace guardian

`Supervisor` runs in the parent guardian and owns the Shell, application, and shared service processes. Workers report progress from their actual event loops every 250 ms. After two seconds without progress the guardian sends a probe, then allows two seconds for a matching reply carrying a newer progress counter. A scheduling pause on the guardian triggers a fresh probe.

The guardian assigns worker generations in increasing order across the run, so its supervisor retains only the latest successful generation instead of a record for each closed window. Messages still match the full identity of a tracked worker. `Supervisor::new` remains available for callers that number generations independently by role.

An unresponsive app or service remains available for inspection. Shell failure triggers force termination and workspace shutdown. Responsive workers have up to two seconds to close after Shell stops. An ordinary app close that takes more than two seconds prompts the user for a decision.

Shell assigns each local component instance its own watchdog path, so two Settings views can run tasks with the same name. `AppWatchdog::reap_finished_groups` releases completed groups in this subtree when the last group handle is gone. Active tasks remain visible to process shutdown. Local views have no guardian PID and closing one leaves the Shell process alive.

The guardian initiates force termination with an owned process identity and publishes exit after confirming cleanup and reaping the worker. Workers register managed Unix process groups, PTY sessions, and additional Windows jobs through the guardian. After an unregister request, the guardian checks asynchronously and retries if descendants remain or the check fails. It releases each registration as soon as that resource is confirmed empty. On macOS, an independently daemonized process that has already lost its parent link and left all registered sessions falls outside the tracked tree.

An operating-system shutdown gives Shell up to two seconds to close even if it keeps reporting progress. After Shell stops, the guardian closes and reaps the remaining workers. On macOS, workers watch their guardian with a blocking kernel event. If the guardian is killed, a stuck worker's watcher stops its registered process groups and PTY sessions after a short IPC cleanup window, then exits the worker. It remembers surviving descendants before reaping a leader and signals by verified process identity. macOS versions without identity-checked signals keep the original group leader unreaped until its group is stopped. On those versions the watcher cannot safely signal other groups within a PTY session.

On Linux, each worker watches its direct guardian with a process descriptor (`pidfd`). If the guardian dies, the worker has up to two seconds for ordinary IPC cleanup before exiting independently of its main loop.

## Host initialization

```rust,no_run
use watchdog::{AppCriticality, AppDescriptor, AppId, WatchdogConfig, WatchdogRuntime};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let (runtime, process) = WatchdogRuntime::start(WatchdogConfig::new(
    "logs", "fallback", "data", "host", env!("CARGO_PKG_VERSION"),
))?;
let process = process.install_global()?;
let app = process.register_app(AppDescriptor::new(
    AppId::from_static("example"),
    "Example",
    env!("CARGO_PKG_VERSION"),
    AppCriticality::Optional,
))?;

// The host can pass this handle to a supervised service.
runtime.shutdown()?;
# Ok(())
# }
```

The process host handles incident display and deduplication. Shell uses a dedicated panic page; other hosts may use stderr or native error messages. `watchdog` does not depend on `platform`.

## Tasks and recovery

- Production background work is created through `ManagedTaskGroup` and declares `ReplaySafety`.
- `Never + RestartTask` is rejected.
- `Idempotent` tasks can be recreated within the configured restart window and backoff policy.
- `Checkpointed` tasks require a registered `RecoveryHandler` to restore a safe state first.
- Modification operations use `begin_operation` and persistent checkpoints. After results are handled manually, the journal is retained and related writes are blocked.
- On Windows, journal replacement retries short-lived file locks while both file paths still exist.
- Closing a task group cancels and waits for managed work; merely dropping a handle does not stop a thread.
- Long waits must respond to cancellation; cancellation itself is not reported as a panic.

Guardian bootstrap and low-level socket adapters can use `OwnedTask` before an `AppWatchdog` exists. It retains the Tokio handle, cancels on Drop (including early errors), and remains the owner while awaited. Server listener tasks own their bounded peer `JoinSet`, so cancelling a listener also cancels its peers. These adapters do not report worker progress; only the actual business loop does. Application background work continues to use `ManagedTaskGroup`.

The blocking adapter requires bounded admission and shares Tokio's rule that already running blocking work finishes before its resources are released. Window codecs enforce their process-wide concurrency limit before spawning it.

Internal commands use `platform::ManagedCommand`; their owner stops and reaps child processes on errors and Drop. `ManagedResource` also covers PTY child processes. Resources are unregistered after successful cleanup; failed cleanup retains the registration for retry.

External desktop programs use a separate launch path and may continue running after Tundra exits. Update replacement retains an explicit launch owner. A supervised Linux management helper keeps its existing authorized process and watches the originating worker by pidfd. It closes its own process tree when that worker exits. Disconnecting the listening interface preserves an operation while its owner is alive.

## Reports and run markers

Reports are saved as matching JSON and text files. Operation journals reside in:

```text
<data>/watchdog/operations/<app-id>/
```

Active run markers reside in `<data>/watchdog/runs/`. A clean shutdown removes the marker. A fatal desktop panic saves its incident ID in the marker, so the next desktop startup can find the original report. A dead process with an unmarked cause gets an unclean-exit report containing its last heartbeat. Startup consumes the marker once. The CLI checks its own markers and leaves desktop reports for the desktop.

Incident context uses minimal structured metadata, without passwords, tokens, clipboard contents, pasted content, or raw user input. Centralized redaction and size limits are also applied before persistence.

The runtime requires `panic = "unwind"` and catches Rust panics at declared boundaries. Process exits outside those boundaries are recorded at the next startup using run markers. The workspace guardian ends the run when Shell stops responding.

See [Runtime, recovery, and reports](docs/runtime.md) for detailed rules.

## Validation

```sh
cargo test --locked -p watchdog
cargo test --locked -p watchdog --features tokio
cargo test --locked -p watchdog --features native-tests
```

The journal tests use temporary files and synchronize an in-progress commit with a recovery scan. Enable `native-tests` to check forced process exit and, on Unix, the guardian's process registration, signals, and timeouts.
