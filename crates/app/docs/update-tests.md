# Linux update tests

The current update system targets portable directories. Run Linux tests as a normal user; use WSL on a Windows development machine:

```sh
cargo test --workspace --locked
```

Main test locations:

| File | Coverage |
| --- | --- |
| `crates/app/tests/unit/update_release.rs` | Dual-file v2 and single-file v3 release selection, checksums, probe mismatches and portable archive extraction |
| `crates/app/tests/unit/update.rs` | Preparation, replacement, v3 CLI retirement, interrupted-update recovery and rollback state |
| `crates/app/tests/unit/update_cancellation.rs` | Cancellation, cleanup, and races |
| `crates/app/tests/unit/update_build_log.rs` | Complete stdout/stderr, long lines, live persistence, failure/cancellation, and log retention after cleanup |
| `crates/app/tests/unit/update_vim.rs` | Reusing unchanged Vim without a build, rebuilding changed or incomplete engines, runtime copying, permissions, cancellation, and rollback |
| `crates/app/tests/unit/vim_install.rs` | Vim package validation, cancellation, and file safety |
| `crates/cli/tests/update_linux.rs` | Real update helper, replacement, rollback after startup failure, and foreground waiting |
| `crates/shell/tests/settings.rs` | Keyboard and mouse operation of update modes and persistence |

The fixed test suite uses in-memory data and temporary portable directories, without making HTTP requests or starting local HTTP servers. Full Release downloads, Beta builds, and real restarts are checked during release acceptance on the corresponding platforms.

See [Application self-updates](update.md) for update behavior.
