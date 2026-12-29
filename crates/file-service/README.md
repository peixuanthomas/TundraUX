# file-service

File operations, archive codecs, permission checks, directory scans and transfers run here. Native operations recheck child names with the same SDK rule used by the Explorer save picker. The host supplies [Explorer](../shell/src/components/explorer/README.md) rules through the [SDK](../sdk/src/files/browser.rs). Those rules control selection, navigation, filtering, sorting, drop targets and how to open files. Browser downloads use the same file service to publish staged data. The [Browser](../shell/src/components/browser/README.md) supplies the collision naming rule.

The directory projection exposes a revision for the current listing so a capture made before a sort, filter or reload can be discarded. File selection and transfer requests carry native paths. Opening a local HTML page requires the same file read permission as opening a document in Editor.

The controller passes the user's suffix overrides and saved Editor extensions to Explorer. A selection can open together if all files use Music, all use Video Player or all have the same command and arguments. Before handing a command to Shell, the service checks read, external-open and command-line permissions and rechecks the file type and platform policy for every path. A failed check cancels the whole request. The paths remain in display order.

Subfolder scans skip directory links and honor read permissions. `ExplorerTaskEngine` provides cancellation, checkpoints and recovery for lengthy file operations. [Platform](../platform/README.md) implements native path operations.

Copy planning rejects special files such as named pipes and sockets, including inside selected folders. Unix copy sources are opened without following final symlinks or waiting for a pipe writer. Explorer checks the opened handle is a regular file before it writes a staged copy.

`ExplorerFileService` shares copied and cut files across pages and app processes in the current Shell session. Workers use a bounded shared-operations backend; the services process owns the clipboard, busy state, and undo history and scopes them to that session. It records completed moves and renames within one filesystem for cross-page undo. Undo restores the location while preserving later content edits, checks the object and both parent-directory identities, and rejects replaced objects or an occupied original path without recursively scanning directories. Cross-volume moves, replacements, and directory merges cannot be undone and clear older undo records. Native paths retain their original bytes or UTF-16 units over IPC. The system file clipboard is not connected; the text clipboard does not carry file transfers.

Periodic session updates report the file revision, whether a clipboard exists, and the busy and undo flags. Explorer reuses paths from a successful Copy or Cut reply. Other Explorer views request the paths in the background when the revision changes. Both the login and file revisions must match before a view reuses cached paths. Paste reads the authoritative clipboard again before planning a transfer. File tasks wait for the shared busy reservation and publish their completed move records, consumed cut paths, and busy release together.

A shared undo reserves one batch, then releases the state locks before checking identities or renaming files. The Explorer worker waits for the final result over a separate authenticated connection so regular session updates can continue. The service checks the initiating account and worker before each rename. If a move fails, only the unfinished moves return to the history.

Task summaries return the submitted source paths, including aliases and symbolic links. Large moves limit the undo receipt to the service frame size. If it would exceed the limit, the completed move clears undo history and Explorer reports that undo is unavailable. Shell can consume large cut lists across several requests before releasing the busy flag.

Foreground transfers and background jobs use the same conflict queue. Explorer decides which targets to prompt for and when to apply an answer to the remaining items.

The SDK supplies shortcut records for directory, volume and Trash entries. It also shares archive formats, input paths and conflict choices with Explorer. The file service creates and extracts ZIP, 7z, RAR, TAR, and TAR.GZ archives. ZIP, 7z, and RAR support passwords. The managed Explorer worker runs the archive codecs and reports byte progress. The file task writes into a private sibling staging directory and publishes the result after checking cancellation and the identity of any confirmed replacement. Archive passwords stay in memory and are omitted from the recovery journal.

Run the combined App and service tests with `cargo test --locked -p shell --test explorer_service`.

Run `cargo test --locked -p file-service`.
