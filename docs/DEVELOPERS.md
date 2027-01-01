# 🛠️ SteamEdge for developers

**English** · [Türkçe](./locales/DEVELOPERS_TR.md) · [Deutsch](./locales/DEVELOPERS_DE.md) · [Español](./locales/DEVELOPERS_ES.md) · [简体中文](./locales/DEVELOPERS_ZH.md) · [Русский](./locales/DEVELOPERS_RU.md)

[← Back to the README](../README.md)

How the code is laid out, how to run and test it, and the habits the project follows. For how to send a change (license, pull requests), read [CONTRIBUTING.md](../CONTRIBUTING.md) first.

## Two versions, two branches

| Branch | What is in it |
|---|---|
| `main` | The Rust version in `rust/`, the documents and the screenshots |
| `electron` | The Electron version (5.0.0) with its tests, its build scripts and its own copy of this page |

Comments in the Rust code name files such as `src/main/js/hours.js`: those are on the `electron` branch, and the Rust version follows their rules. The rest of this page is about `main`. For the Electron version:

```bash
git clone -b electron https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

## Set up

You need Windows 10 (1903) or newer, Rust 1.100 with the `x86_64-pc-windows-gnu` toolchain, and MinGW-w64 in `PATH` (`gcc` and `windres`). Node.js and Inno Setup are needed only for packaging.

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge/rust
cargo run -p steamedge
```

| Command (in `rust/`) | What it does |
|---|---|
| `cargo test` | Runs every test, including the one that compares the five dictionaries |
| `cargo clippy --all-targets` | Static checks |
| `cargo fmt --check` | Formatting |
| `cargo build --release -p steamedge` | The release exe |
| `node package.js` | Packages that exe into `releases/`: the folder, the zip and the Setup |

The first three must pass before you open a pull request.

## Layout

```
rust/steam-core/         Steam with no window: sign-in, connection, farming, achievements, market, update check
rust/ui/src/             the window (GPUI), one file per page: card.rs, hours_page.rs, inventory_page.rs...
  kit.rs, theme.rs       the shared parts of the pages and the two themes
  shell.rs, frame.rs     title bar, top bar, side menu
  engine/                what runs behind the pages: accounts, jobs, schedules, storage, backup
rust/ui/lang/            the five dictionaries
rust/ui/*.json           default settings and the old names of renamed keys
rust/ui/assets/, fonts/  icon, logo, Geist
rust/vendor/             steam-vent with four changes, listed in rust/Cargo.toml
rust/changelog/          the release notes
rust/package.js          packaging, with setup.iss and setup-art/ for the Setup
assets/, design/         badges and buttons for the README, screenshots
```

- **Steam is the only source of truth.** A number that cannot be fetched is shown as a dash, never estimated.
- **Data lives next to the executable** (`settings/`, `cache/`, `logs/`), with the same files and keys as the Electron version.
- **Jobs run in the engine,** per account. The pages only start, stop and display them, so a job goes on while the window is hidden.

## Habits

- **Code in English:** identifiers, comments, log messages, setting keys and file names. Comments say why, not what.
- **Interface text is the exception.** Its source language is Turkish, and the Turkish text is the key of the entry in the five files under `rust/ui/lang/` (`en`, `de`, `es`, `zh`, `ru`). New text needs an entry in all five, `cargo test` fails otherwise. Do not use a short, general word as a key (it would translate the same word elsewhere).
- **Renaming stored data.** If you rename a key that is written under `settings/` or `cache/`, add the old name to `rust/ui/key-migration.json`, so files from older versions keep working.
- **No dependencies without a reason.** Ask before adding one.
- **A secret never goes in a file that is committed.** Not a token, not a cookie, not a key. Never log one either.
- A change to the interface is looked at in both themes, in a narrow and a wide window.

## Releases

Each release has a note in `rust/changelog/<version>.md` (it becomes the release text), the version in `rust/Cargo.toml`, a build, a package, and the SHA-256 of the files in the README. Rust releases are tagged `rust-<version>`, Electron releases carry the version alone. Changes reach `main` through a pull request that passes CodeQL.
