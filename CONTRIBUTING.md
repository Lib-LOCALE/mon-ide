# Contributing to Mon IDE

Use the [build prerequisites](README.md#build-from-source) to set up Rust 1.92+ and, on Linux, the Wayland development libraries.

```sh
cargo run --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --workspace
```

The declarative Slint desktop interface lives in `ui/`. Rust connects its callbacks in `src/main.rs`, keeps the state in `src/app.rs`, draws code lines in `src/rendu.rs` and delegates core operations across modular workspace crates under `crates/`:

- `crates/editor-core`: `ropey::Rope` text buffer, grapheme-aware cursor navigation, multi-line selection, undo/redo and atomic file saving.
- `crates/editor-view`: virtualised viewport (`VisibleLine`) and per-line syntax token cache.
- `crates/syntax`: pure-Rust `syntect` (`default-fancy`) highlighting mapped to the four Catppuccin palettes.
- `crates/workspace`, `crates/search`, `crates/terminal`, `crates/settings`.

Use a temporary configuration directory when testing settings changes:

```sh
XDG_CONFIG_HOME="$(mktemp -d)" cargo run --locked
```

For UI changes, run the smoke test (it saves a capture of each screen) and check all four Catppuccin palettes (Mocha, Latte, Frappé, Macchiato):

```sh
cargo run -- --smoke-test src/app.rs
```

Open an [issue](https://github.com/Lib-LOCALE/mon-ide/issues) with your system and reproduction steps. Report vulnerabilities through the [security policy](SECURITY.md).
