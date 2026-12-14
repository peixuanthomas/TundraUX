# git-runtime

The updater and the app build script use `GitProgram` to find Git. The first executable in an absolute directory on PATH wins. If Git is missing, the program unpacks the [matching Git tools](../../third_party/git/README.md) to a temporary directory and removes them after the check or build. The updater points Git at its own HTTPS helper. No global PATH or user Git settings change. On Windows the private copy uses the Git for Windows line-ending default so a clean CRLF checkout still reports a clean build.

The bundled targets are Windows x64, Linux x86_64 and Apple Silicon macOS. Other builds use system Git. The build script selects the host copy when cross-compiling. A source archive with an explicit commit ID needs no Git at build time.

Run `cargo test --locked -p git-runtime` to check selection, startup and cleanup. The app tests exercise branch history, cancellation and build identity.
