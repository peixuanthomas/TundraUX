# Linux update tests

Run Linux tests as a normal user. Use WSL on a Windows development machine.

```sh
cargo test --workspace --locked
```

Main test locations:

| File | Coverage |
| --- | --- |
| `crates/app/tests/unit/update_release.rs` | Stable release selection, checksums, corrupt contents, portable and Ubuntu archive extraction |
| `crates/platform/tests/unit/linux/installation/tests.rs` | System and portable installation ownership, marker, symlink and permission checks |
| `crates/shell/tests/unit/session/controller/settings/update_tests.rs` | System update availability, channel restrictions and waiting for reboot |
| `crates/app/tests/unit/update.rs` | Preparation, replacement, interrupted-update recovery, and rollback state |
| `crates/app/tests/unit/update_cancellation.rs` | Cancellation, cleanup, and races |
| `crates/app/tests/unit/update_build_log.rs` | Complete stdout/stderr, long lines, live persistence, failure/cancellation, and log retention after cleanup |
| `crates/app/tests/unit/update_vim.rs` | Reusing unchanged Vim without a build, rebuilding changed or incomplete engines, runtime copying, permissions, cancellation, and rollback |
| `crates/app/tests/unit/vim_install.rs` | Vim package validation, cancellation, and file safety |
| `crates/shell/tests/update_linux.rs` | Real update helper, replacement, rollback after startup failure, and foreground waiting |
| `crates/shell/tests/settings.rs` | Keyboard and mouse operation of update modes and persistence |

The fixed test suite uses in-memory data and temporary directories, without making HTTP requests or starting local HTTP servers. Full Release downloads, Beta builds, and real restarts are checked during release acceptance on the corresponding platforms.

On Ubuntu, use a trusted local build to check the pre-login switch and rollback offline. The test uses a private mount namespace with a temporary `/opt`. A failed probe before or after replacement should produce a diagnostic and keep the original installation. The final check runs the binary from the new system archive as `nobody`.

```sh
bash scripts/package-linux.sh --ubuntu-system
sudo bash packaging/linux/qemu/tests/system-update.sh target/release/tundra-shell dist/tundraux-*-ubuntu-system-x86_64.tar.gz
```

See [Application self-updates](update.md) for update behavior.
