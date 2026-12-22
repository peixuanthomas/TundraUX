# launch-service

The [registry](../shell/src/process_host/registry.rs) supplies the built-in catalog. [Home](../../apps/home/README.md) chooses shortcuts and [Launcher](../../apps/launcher/README.md) controls ordering, menus, edits and launch decisions. This service reads saved records, validates files, rechecks authorization by ID and prepares the requested process even if no Launcher page is open.

A catalog refresh reuses a verification result only for the same ID, native path, executable kind and command type. Saved entries and pending confirmations use the same conversion from a recorded executable kind to an SDK launch target.

Home, Launcher and the text icon editor read the same drawing from a saved executable or custom command. The two rows allow five terminal cells each, including any spaces used to position characters.

Launcher validates an ICO path by reading up to 8 MiB from a regular file and decoding its icon at up to 256 × 256 pixels. An invalid file leaves the previous choice intact. The image and the text drawing are independent.

Launcher lists the built-in applications available on the current platform, plus custom Shell commands and approved external programs. Home shows user-selected shortcuts into the same catalog. Built-in application IDs identify their shared theme icons. Custom entries support a name, a 5×2 terminal-cell text icon, arguments, a working directory, and retained output after exit. Each new custom command uses the current Command Line interpreter unless the user selects a separate shell for Launcher. Approved executables still launch directly.

Run `cargo test --locked -p launch-service`.
