# terminal-types

[Terminal runtime](../terminal-runtime/README.md), [Vim](../vim-runtime/README.md) and [UI](../ui/README.md) share the same terminal data. This crate depends only on Serde for input serialization.

- [Input](src/input.rs) records keys, press and release events, repeats, modifiers and pointer coordinates.
- [Snapshots](src/snapshot.rs) store the visible cells in row order, cursor style, scrollback position, child controls and masked regions. Image fragments share their pixel data. Consumers supply their rectangle type for cell coordinates.

The host binds a terminal session to the [SDK page](../sdk/src/terminal.rs). Apps choose session actions without reading cells or drawing the terminal.

## Validation

```sh
cargo test --locked -p terminal-types
cargo test --locked -p ui --test input --test components --test screens
```

The first command checks sparse cells, shared image data and key phases without a renderer. The second covers the UI adapters and terminal drawing.
