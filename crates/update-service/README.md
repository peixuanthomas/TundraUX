# update-service

Checks releases and source revisions, downloads and verifies packages, and handles installation, startup confirmation and rollback. [Settings](../shell/src/components/settings/README.md) and [Browser](../shell/src/components/browser/README.md) share the same optional browser installation and progress data. The service re-exports checked revisions, releases and progress from the [SDK](../sdk/src/install.rs) so Settings can handle results without linking the installer.

Both source updates and builds use [git-runtime](../git-runtime/README.md). They prefer Git on PATH and unpack a private copy when it is missing. The embedded command line keeps the user’s own tools.

Build identity follows the Git checkout and its index, including linked worktrees and packed refs. A nonempty `TUNDRAUX_BUILD_COMMIT` is the sole input for the release identity. Source archives default to `unknown`.

Update and rollback restarts carry the active Shell username, configuration file and temporary settings into the replacement process.

Updates prepare Shell and the complete `vim/` together, validate the Vim bundle, and roll back on failure or startup timeout. On Windows and portable Linux, [v2.3.0 can install v3 in place](docs/update.md#installing-v3-after-v2). Both versions use the same user data directories. Linux Release updates unpack the verified archive directly into the installation transaction and flush the complete payload before recording it as ready. Vim installation packages are checked for SHA-256, directory contents, and the pinned version; Windows also checks the iconv DLL, license, and source code.

The restarted desktop receives the update result and acknowledges startup. On Linux, a successful portable update also installs the target build's `README-LINUX.txt`. A rollback retains the guide for the restored build. New app windows and later desktop restarts start with a fresh environment.

Source updates can build a commit from any branch in the public remote history. Git reads the history and draws its branches and merges without checking out files. After confirmation, the updater downloads and builds the selected commit. It reuses a complete installed Vim when its upstream metadata matches the selected source's pin. Cargo and Vim output goes to an `update-*.log` file that remains after build failure or cancellation.

See [updates and browser installation](docs/update.md) and [update tests](docs/update-tests.md).

Run `cargo test --locked -p update-service`.
