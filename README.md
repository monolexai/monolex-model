# Monolex Model

Model a workspace and project it onto a display without opening a terminal
or connecting to an agent. A workspace organizes tabs and groups. A view
selects which work to show and how to place it. The command line and browser
simulator use the same Rust core.

## Build

```sh
cargo build --locked
```

- [Command guide](docs/COMMANDS.md) covers state files and CLI operations.
- [Simulator](docs/SIMULATOR.md) explains how to explore layouts in a browser.
- [Specification](SPEC.md) defines the data model and projection rules.
- [Examples](examples) provide starting layouts.

[Apache-2.0](LICENSE)
