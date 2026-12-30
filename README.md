# MO Fence

**Organize Your Space. Elevate Your Desktop.**

MO Fence is a Rust-based Windows desktop organizer in active development. It is designed around movable desktop fences, file and folder shortcuts, workspace organization, and a restrained cosmic-blue visual identity.

> **Development status:** early-stage project. Some planned capabilities are not implemented yet, and real-world behavior must be verified on Windows. See the [roadmap](docs/ROADMAP.md).

## Current capabilities

The current source includes the following desktop-shell foundations:

- Create, move, resize, rename, lock, and delete desktop fences.
- Add file and folder references using drag and drop (the original files are not moved).
- Open referenced items and show them in File Explorer.
- Collapse fences, sort items, filter by typing, and snap fences to screen edges or other fences.
- Use Peek with `Ctrl + Alt + Space` or the system-tray icon.
- Persist workspace and fence configuration locally.
- Select from built-in visual themes, including the MO Fence Midnight palette.
- English and Arabic localization catalogs.

Tabs, auto-sort rules, live-folder refresh, global search, true backdrop blur, and application/CLI IPC are still on the roadmap and should not be treated as completed features.

## Repository layout

```text
MOFence/
├── assets/                 # Official app icon, in-app mark, and icon-generation script
├── crates/
│   ├── app/                 # Windows desktop application
│   ├── cli/                 # Command-line client scaffold
│   ├── core/                # Domain models and persistence data
│   ├── ipc/                 # Shared IPC message contract
│   ├── platform/            # Operating-system integration boundary
│   └── render/              # Glass-theme design tokens
├── docs/                   # Roadmap and project documentation
├── licenses/               # Third-party license and notice files
├── locales/                # English and Arabic strings
├── Cargo.toml              # Rust workspace manifest
├── Cargo.lock              # Locked dependency versions
├── THIRD_PARTY.md           # Third-party attribution
└── README.md
```

## Requirements

- Windows 11 x64 is the recommended development and test environment.
- Rust stable with the MSVC Windows target.
- Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK.

Install the toolchain if needed:

```powershell
rustup toolchain install stable-x86_64-pc-windows-msvc
rustup target add x86_64-pc-windows-msvc
```

## Build and run

Run these commands from the repository root on Windows:

```powershell
cargo build --release --locked
cargo run -p mo-fence-app
cargo run -p mo-fence-cli -- help
```

The Windows resource script embeds `assets/mofence.ico` in the executable. MSVC builds use `rc.exe`; GNU builds use `x86_64-w64-mingw32-windres`. Make sure the matching resource compiler is available in `PATH`.

The release binary is generated under `target/release/`.

## Official application icon

The supplied MO monogram artwork is the official application icon. Its multi-resolution Windows ICO is stored in `assets/mofence.ico`; the 48px PNG used inside the application is `assets/logo48.png`. To regenerate the in-app PNG from the ICO, run:

```powershell
python assets/logo.py
```

The script requires Pillow. Do not replace these files with a different logo unless the brand identity is intentionally updated.

## Configuration

The application stores its local configuration under `%LOCALAPPDATA%\\MOFence\\config.json` on Windows. The application does not move files added to a fence; it stores references to their paths.

## Design identity

The official MO Fence palette is defined in `crates/app/src/themes.rs` and uses Cosmic Black (`#020B20`), Night Navy (`#071B3B`), Cloud Blue (`#123766`), Sky Blue (`#3976B9`), Moonlight (`#A8CBEF`), and Star White (`#F0F6FF`).

## Licensing and attribution

The MO Fence workspace declares the MIT license. Some theme color values and corner radii were adapted from PecoFence theme files; the applicable Apache-2.0 license and notice are preserved in `licenses/` and documented in [`THIRD_PARTY.md`](THIRD_PARTY.md). Third-party notices must remain with redistributed versions.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for the project workflow and basic checks.
