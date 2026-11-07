<p align="center"><img src="assets/logo.svg" alt="Mon IDE" width="104"></p>
<h1 align="center">Mon IDE</h1>

<p align="center">A minimalist, human-friendly code editor and Rust IDE for Linux and Wayland.<br>Written in pure Rust, built with Slint, powered by Ropey and Catppuccin.</p>

<p align="center">
  <a href="https://github.com/Lib-LOCALE/mon-ide/actions/workflows/ci.yml"><img src="https://github.com/Lib-LOCALE/mon-ide/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/code-MIT-78e3cb" alt="Code: MIT"></a>
  <a href="https://github.com/Lib-LOCALE/mon-ide/releases"><img src="https://img.shields.io/github/v/release/Lib-LOCALE/mon-ide?include_prereleases" alt="Latest preview"></a>
</p>

![Mon IDE editor with multi-line mouse selection and Catppuccin Mocha](docs/screenshots/editor-mocha.png)

## What you can do

- Edit source files of **1 MB+ (`34,000+` lines)** with $O(\log N)$ insertions and deletions through a virtualised [`ropey::Rope`](crates/editor-core/src/lib.rs) buffer and a per-line syntax token cache.
- Highlight code in pure Rust (zero C/Oniguruma dependencies) using [`syntect`](crates/syntax/src/lib.rs) (`default-fancy`) mapped to the four official **Catppuccin** palettes (**Mocha**, **Latte**, **Frappé** and **Macchiato**).
- Select single or multiple lines with the mouse (drag across text or click/drag in the line-number gutter) and use the floating contextual action bar (**Copy**, **Cut**, **Paste**, **Delete**, **Select all**).
- Navigate and act without memorising shortcuts thanks to plain-language top actions (**New**, **Save**, **Undo**, **Redo**, **Find word**, **Run program**, **`A-` / `A+` text zoom** and a 3-step **Simple guide** banner).
- Search files and actions instantaneously through a fuzzy command palette powered by [`nucleo-matcher`](crates/search/src/lib.rs), or verify and test Rust projects from the bottom command panel (with optional `flatpak-spawn --host` bridge).

<details>
<summary>Appearance and Catppuccin palettes</summary>

### Catppuccin Latte (light mode, enlarged text and 3-step guide banner)
![Mon IDE in Catppuccin Latte light mode](docs/screenshots/editor-latte.png)

### Catppuccin Frappé (fuzzy command palette)
![Mon IDE command palette in Catppuccin Frappé](docs/screenshots/palette-frappe.png)

### Catppuccin Macchiato (1 MB / 34,200-line virtualised benchmark)
![Mon IDE 1 MB virtualised benchmark in Catppuccin Macchiato](docs/screenshots/benchmark-macchiato.png)

</details>

## Install

**Mon IDE is a 0.1 preview.** Build it from source below or package it as a Linux Flatpak using [`packaging/flatpak/io.github.lib_locale.mon_ide.yml`](packaging/flatpak/io.github.lib_locale.mon_ide.yml).

| Platform | Run |
| --- | --- |
| Linux Wayland (native) | Build with `cargo build --release --locked` and run `./target/release/mon-ide .` |
| Linux Flatpak | Build with `flatpak-builder` from `packaging/flatpak/io.github.lib_locale.mon_ide.yml`, then run `flatpak run io.github.lib_locale.mon_ide` |

## Build from source

Use Rust **1.92 or newer** and the standard Linux Wayland development libraries.

```sh
git clone https://github.com/Lib-LOCALE/mon-ide.git
cd mon-ide
# Debian / Ubuntu / Pop!_OS
sudo apt install build-essential pkg-config libfontconfig1-dev \
  libxkbcommon-dev libwayland-dev libegl1-mesa-dev libgl1-mesa-dev
cargo run --locked -- .
```

For a fully optimised release binary (`opt-level = 3`, thin LTO):

```sh
cargo build --release --locked
./target/release/mon-ide .
```

If GPU acceleration is unavailable in a headless or container environment, select software rendering with `SLINT_BACKEND=winit-software cargo run --locked`.

## Everyday shortcuts

| Action | Shortcut | Action | Shortcut |
| --- | --- | --- | --- |
| Quick open file | Ctrl+P | Command palette | Ctrl+Shift+P |
| Save active file | Ctrl+S | Find & replace | Ctrl+F |
| Undo / Redo | Ctrl+Z / Ctrl+Y | Select all | Ctrl+A |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V | Zoom text in / out | Ctrl++ / Ctrl+- |
| Toggle file explorer | Ctrl+B | 1 MB Rope benchmark | Ctrl+Shift+B |

All primary actions are also available as one-click buttons in the top bar and the contextual selection bar.

## Local data

Preferences (active Catppuccin palette, font size, open tabs and Flatpak host-mode toggle) are stored in a human-readable JSON file:

| Platform | Configuration file |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME/io.github.lib_locale.mon_ide/settings.json` (defaults to `~/.config/io.github.lib_locale.mon_ide/settings.json`) |

## Project status

**0.1 preview.** Linux/Wayland (including Pop!_OS COSMIC) is the primary target platform. The workspace is organised into 10 focused Rust crates under [`crates/`](crates/) with zero Electron, Chromium, WebKit, JavaScript or C syntax-parser dependencies.

## Development

```sh
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo run -- --smoke-test
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the crate architecture and [Issues](https://github.com/Lib-LOCALE/mon-ide/issues) for bug reports. For security issues, see the [security policy](SECURITY.md).

## Credits and licences

- **Application code and SVG artwork** under the [MIT licence](LICENSE).
- **Slint** under the [Royalty-free Desktop, Mobile, and Web Applications License 2.0](https://github.com/slint-ui/slint/blob/v1.18.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md). The application includes `AboutSlint` in its About dialog.
- **Colour palettes** from [Catppuccin](https://github.com/catppuccin/catppuccin) (Mocha, Latte, Frappé, Macchiato) under the MIT licence.
- **Bundled fonts**: Inter (SIL Open Font License 1.1) and DejaVu Sans Mono (Bitstream Vera / Arev license).

<p align="center">
  <a href="https://slint.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/slint-ui/slint/v1.18.1/internal/compiler/widgets/common/MadeWithSlint-logo-dark.svg">
      <img src="https://raw.githubusercontent.com/slint-ui/slint/v1.18.1/internal/compiler/widgets/common/MadeWithSlint-logo-light.svg" alt="Made with Slint" width="160">
    </picture>
  </a>
</p>
