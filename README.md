<p align="center"><img src="assets/logo.svg" alt="Mon IDE" width="104"></p>
<h1 align="center">Mon IDE</h1>

<p align="center">A simple, very fast code viewer and editor for Windows and Linux.<br>Written in pure Rust with Slint.</p>

<p align="center">
  <a href="https://github.com/Lib-LOCALE/mon-ide/actions/workflows/ci.yml"><img src="https://github.com/Lib-LOCALE/mon-ide/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/code-MIT-78e3cb" alt="Code: MIT"></a>
  <a href="https://github.com/Lib-LOCALE/mon-ide/releases"><img src="https://img.shields.io/github/v/release/Lib-LOCALE/mon-ide?include_prereleases" alt="Latest preview"></a>
</p>

![Mon IDE reading a Rust file](docs/screenshots/lecture.png)

## What you can do

- Open a file, a line or a project: `mon-ide FILE`, `mon-ide FILE:LINE` or `mon-ide FOLDER`. A second launch reuses the open window.
- Read first: files open read-only. **Modifier** turns editing on, and the same button then saves.
- Follow files as another program changes them. Your unsaved edits are never overwritten without asking.
- Find in the file, replace, jump to any project file with Ctrl+P, and zoom the text.
- Choose between the four Catppuccin palettes (Frappé by default).

Each letter is drawn once, then copied, and each visible line is an image. Syntax colours and the project tree load after the first frame.

![Editing and replacing](docs/screenshots/modification.png)

## Install

Build it from source below or package it as a Linux Flatpak using [`packaging/flatpak/io.github.lib_locale.mon_ide.yml`](packaging/flatpak/io.github.lib_locale.mon_ide.yml).

| Platform | Run |
| --- | --- |
| Windows | Build with `cargo build --release --locked` and run `target\release\mon-ide.exe .` |
| Linux Wayland (native) | Build with `cargo build --release --locked` and run `./target/release/mon-ide .` |
| Linux Flatpak | Build with `flatpak-builder` from `packaging/flatpak/io.github.lib_locale.mon_ide.yml`, then run `flatpak run io.github.lib_locale.mon_ide` |

## Build from source

Use Rust **1.92 or newer**. Linux also needs the Wayland development libraries below.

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
| Edit or read-only | Ctrl+E | Save | Ctrl+S |
| Find | Ctrl+F | New file | Ctrl+N |
| Undo / Redo | Ctrl+Z / Ctrl+Y | Select all | Ctrl+A |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V | Zoom text | Ctrl++ / Ctrl+- |
| Show or hide files | Ctrl+B | Close a panel | Esc |

## Local data

Preferences (palette and text size) are stored in a human-readable JSON file:

| Platform | Configuration file |
| --- | --- |
| Windows | `%APPDATA%\io.github.lib_locale.mon_ide\settings.json` |
| Linux | `$XDG_CONFIG_HOME/io.github.lib_locale.mon_ide/settings.json` (defaults to `~/.config/io.github.lib_locale.mon_ide/settings.json`) |

While a window is open, `fenetre.txt` in the same folder holds its loopback port and a random token, so that later launches can reach it.

## Development

```sh
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo run -- --smoke-test src/app.rs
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
