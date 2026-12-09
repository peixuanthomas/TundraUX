# Dual-file update compatibility

The protocol 3 updater invokes Cargo with `-p shell -p cli` and expects `tundra-cli` next to `tundra-shell`. This package keeps that Cargo package ID for the migration helper. It implements only the update probe, apply, and recovery entry points.

Shell uses this package as a library for the same probe and helper dispatch. The package is excluded from workspace membership, so `cargo build --workspace` and `cargo build -p shell` produce one application executable. Explicitly selecting `-p cli` builds the migration helper for the old updater. See [update and rollback](../app/docs/update.md).
