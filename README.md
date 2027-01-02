<div align="center">

<img src="./assets/logo-mark.svg" width="120" alt="SteamEdge">

# SteamEdge

**Collect Steam trading cards, bank playtime and manage achievements without ever opening the Steam client.**

[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-A78BFA?style=for-the-badge&logo=gnu&logoColor=white)](./LICENSE)
[![Version](https://img.shields.io/github/v/release/Miabeyefendi/SteamEdge?style=for-the-badge&color=F59E0B&label=version)](https://github.com/Miabeyefendi/SteamEdge/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-1E293B?style=for-the-badge&logo=windows&logoColor=white)](#-installation)
[![Status](https://img.shields.io/badge/status-active-22C55E?style=for-the-badge)](#)
[![Author](https://img.shields.io/badge/by-Miabeyefendi-0EA5E9?style=for-the-badge&logo=github&logoColor=white)](https://github.com/Miabeyefendi)

**English** · [Türkçe](./docs/locales/README_TR.md) · [Deutsch](./docs/locales/README_DE.md) · [Español](./docs/locales/README_ES.md) · [简体中文](./docs/locales/README_ZH.md) · [Русский](./docs/locales/README_RU.md)

[Install](#-installation) · [Features](./docs/FEATURES.md) · [Usage](#-quick-start) · [Tutorial](./docs/guides/TUTORIAL.md) · [Changelog](./CHANGELOG.md)

<a href="https://github.com/Miabeyefendi/SteamEdge/releases/latest">
  <img src="./assets/btn-download.svg" height="52" alt="Download the latest release">
</a>
<a href="./docs/guides/TUTORIAL.md">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/btn-tutorial-dark.svg">
    <img src="./assets/btn-tutorial.svg" height="52" alt="Read the tutorial">
  </picture>
</a>

<img src="./design/screenshots/Overview.png" width="92%" alt="SteamEdge farming cards, boosting hours and managing achievements without the Steam client">

</div>

---

<div align="center">

<img src="./assets/security-banner.svg" width="100%" alt="Security: read this first">

</div>

## 🔐 Security and your Steam login

> [!WARNING]
> **SteamEdge can act on your Steam account: farm cards, boost hours, unlock achievements and list items on the market. Below is exactly what it does with your login, where it keeps it and what it sends over the network, so you can decide if you are comfortable using it.**

**In short:** your password is never written to disk, the app talks only to Steam, its image servers and GitHub's public list of releases, and there is no telemetry, no analytics and no server of mine. What it keeps, where, and how to check it yourself is in [Privacy and security](./docs/PRIVACY.md).

---

## ✨ Highlights

- **Card farming** - Runs your games as "playing" so trading cards drop.
- **Hours booster** - Keeps up to 32 games open at once, with optional playtime syncing that pulls a selection up to the same total.
- **Achievement manager** - Reads the real locked and unlocked state straight from Steam's protocol, then unlocks or relocks in bulk.
- **Realistic Mode** - Unlocks a game's achievements from the most common to the rarest, spread across the time a real player would need, so the profile reads like it was actually played. The games of the queue can run at the same time, five at a time.
- **Inventory and market** - Real sale history, order book, bulk average prices and selling, all in your wallet's own currency.
- **Product keys** - Paste a list of keys and they are redeemed in the background, one at a time.
- **Multiple accounts** - Several accounts connected at once, each farming in the background, switchable without losing progress.
- **Any screen** - Landscape, upright or a phone-sized side screen: pick a window shape and the pages rearrange themselves to fit.
- **No Steam client** - Talks Steam's own network protocol.
- **Setup or portable** - Install it with the Setup or extract the archive and run it. Either way your data stays next to the executable, and **Update Now** brings the next version in.

**[See every feature →](./docs/FEATURES.md)**

---

## 📸 Screenshots

<div align="center">

| | |
|:-:|:-:|
| <img src="./design/screenshots/CardFarming.png" alt="Card Farming"><br><sub>Card Farming</sub> | <img src="./design/screenshots/HourBoostr.png" alt="Hour Booster"><br><sub>Hour Booster</sub> |
| <img src="./design/screenshots/Achievements.png" alt="Achievements"><br><sub>Achievements</sub> | <img src="./design/screenshots/RealisticMode.png" alt="Realistic Mode"><br><sub>Realistic Mode</sub> |
| <img src="./design/screenshots/RealisticModeAdvanced.png" alt="Realistic Mode, advanced"><br><sub>Realistic Mode, advanced</sub> | <img src="./design/screenshots/Market.png" alt="Inventory & Market"><br><sub>Inventory & Market</sub> |
| <img src="./design/screenshots/Market2.png" alt="Market, order book"><br><sub>Market, order book</sub> | <img src="./design/screenshots/Chat.png" alt="Steam chat"><br><sub>Steam chat</sub> |
| <img src="./design/screenshots/SettingsGeneral.png" alt="Settings"><br><sub>Settings</sub> |  |

</div>

---

## 📦 Installation

### Requirements

| | |
|---|---|
| Operating system | Windows 10 or newer, 64 bit |
| Steam account | With Steam Guard set up, mobile or email |
| Disk space | About 300 MB extracted |
| Steam client | Not required, and not used |

> [!WARNING]
> **Versions before 4.4.0 are discontinued.** They are no longer maintained or fixed. Since 1.9.4 the card list could not be read for accounts that have a custom Steam profile address (Steam now redirects their pages), so card farming stopped updating its queue. Update to 4.4.0 or newer: press **Update Now** in the app, or download it from the [releases page](https://github.com/Miabeyefendi/SteamEdge/releases/latest).

### Install

Two ways, same program:

**Installed.** Download `SteamEdge-Electron-Setup-v5.0.0.exe` from the [releases page](https://github.com/Miabeyefendi/SteamEdge/releases/latest). The Setup shows the license, asks where to install (Program Files by default, any folder works) and which language SteamEdge opens in. Your settings and accounts live in the `settings` and `cache` folders next to the exe, exactly like the portable copy, so you can move them between the two by copying those folders. Updating never touches them.

**Portable.** Download `SteamEdge-Electron-v5.0.0-win-x64.rar` (or the `.zip`), extract it anywhere you like and run `SteamEdge.exe`. Nothing is installed and nothing is written outside that folder.

To update, press **Update Now** in the update window: the app downloads the new version from this project's GitHub release, checks its SHA-256 and installs it (an installed copy runs the new Setup, a portable copy has its files replaced in place; settings are kept). Copies older than 3.0.0 cannot update themselves: extract the new version into an empty, new folder and copy the `settings/` folder from the old one into it.

Fixes to 5.0.0 are published on the same release without a new number, so **Update Now** does not offer them: the [FAQ](./docs/FAQ.md) says how to get one.

The `.rar` and the `.zip` hold the portable Windows x64 build of the Electron source (tag `5.0.0`), produced by `npm run build` (`@electron/packager`, app code in `resources/app.asar`). The Setup is built from the same folder with Inno Setup (`build/setup.iss`). Nothing in them is minified beyond what Electron itself ships.

SHA-256 of `SteamEdge-Electron-Setup-v5.0.0.exe`:
`b34f297873073ce20d3f55b00dc30ea3b03b8b349cf3dbeb0a5ded9ffc9d1075`

SHA-256 of `SteamEdge-Electron-v5.0.0-win-x64.zip`:
`cddb1161a293ea1ad83811008ecd4e0b0b32d8bd0aadec04ea677fa4818b66a9`

SHA-256 of `SteamEdge-Electron-v5.0.0-win-x64.rar`:
`a43535bcf3b6cd061dc335236136914f69a906b71f41ee6d6dba45cc97c6366b`

Check one in PowerShell with `Get-FileHash .\<file name>`.

### SteamEdge Rust

A second build of the same app, written in Rust with the interface drawn by GPUI. Same pages, same settings, same features; it is a single exe and needs no browser runtime. The Electron build above stays the main program.

| | Electron 5.0.0 | Rust 3.0.0 |
|---|---|---|
| Download | 132 MB zip | 10.8 MB zip, 9.7 MB Setup |
| On disk | about 300 MB | 23.9 MB |
| Memory after start (private) | about 143 MB | about 96 MB |

Measured on the same machine with the same settings, both started in the tray. Needs Windows 10 (1903 or newer) or 11, 64 bit, with a DirectX 11 capable graphics card.

**Installed.** `SteamEdge-Rust-Setup-v3.0.0.exe` ([rust-3.0.0](https://github.com/Miabeyefendi/SteamEdge/releases/tag/rust-3.0.0)). It installs into its own folder (`SteamEdge Rust`), next to the Electron build if you have both.

**Portable.** `SteamEdge-Rust-v3.0.0-win-x64.zip`, extract and run `SteamEdge.exe`.

**Moving over from the Electron build.** Copy its `settings` folder and its `cache\chromium\Local State` file into the same places next to the Rust `SteamEdge.exe`. Your accounts open signed in.

The source of the Rust version is on `main`, the source of the Electron version is on the [`electron` branch](https://github.com/Miabeyefendi/SteamEdge/tree/electron).

Built from `rust/` with `cargo build --release -p steamedge` and packaged by `node rust/package.js` (Setup: Inno Setup, `rust/setup.iss`).

SHA-256 of `SteamEdge-Rust-Setup-v3.0.0.exe`:
`8444aad4b1f8221dd770cfa5f6d25fe2d82a435764a74bcd097360da9d217f4c`

SHA-256 of `SteamEdge-Rust-v3.0.0-win-x64.zip`:
`e8c6c47bf52b250fc2976cc576db66c3a77058580bc707d9f2b98bdeb0f931e5`

---

## 🚀 Quick Start

On first launch you get the login screen. Scan the QR code with the Steam mobile app, or switch to the password tab and enter your credentials plus a Steam Guard code. Nothing is stored anywhere except a session token in `settings/`, next to the executable.

Once you are in, the Overview shows what is running and what is available. Open **Card Farming**, refresh the list, pick a mode and press Start. Everything else can wait until you have read the [tutorial](./docs/guides/TUTORIAL.md).

---

## 📖 Documentation

- [**Features**](./docs/FEATURES.md) - everything the app does
- [**Tutorial**](./docs/guides/TUTORIAL.md) - every feature and every setting, explained in full
- [**Settings**](./docs/SETTINGS.md) - where the settings live and the keys worth knowing
- [**Privacy and security**](./docs/PRIVACY.md) - what it does with your login and what goes over the network
- [**FAQ**](./docs/FAQ.md) - bans, prices, achievements that will not unlock, updates
- [**Roadmap**](./docs/ROADMAP.md) - what is done and what is next
- [**Changelog**](./CHANGELOG.md) - what changed in each release
- [**For developers**](./docs/DEVELOPERS.md) - code layout, tests, habits
- [**Contributing**](./CONTRIBUTING.md) - how to send a change
- [**Security reports**](./SECURITY.md) - how to report a vulnerability privately

---

## 🤝 Contributing

Contributions are welcome. Read [CONTRIBUTING.md](./CONTRIBUTING.md) and
[CODE_OF_CONDUCT.md](./CODE_OF_CONDUCT.md) first. By contributing you agree to
license your work under the AGPL-3.0.

<div align="center">
<a href="https://github.com/Miabeyefendi/SteamEdge/issues/new?template=bug_report.yml">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/btn-report-bug-dark.svg">
    <img src="./assets/btn-report-bug.svg" height="52" alt="Report a bug">
  </picture>
</a>
<a href="https://github.com/Miabeyefendi/SteamEdge/stargazers">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/btn-star-dark.svg">
    <img src="./assets/btn-star.svg" height="52" alt="Star this repository">
  </picture>
</a>
</div>

---

## 📜 License

This project is licensed under the **GNU Affero General Public License v3.0
(AGPL-3.0)**, together with the supplemental terms in the [NOTICE](./NOTICE)
file. In short:

- You may use, study, modify, redistribute and even make money with this software
  for free, **as long as** you keep the complete source code available under the
  AGPL-3.0, including for any hosted, SaaS or network use (AGPL Section 13), and
  you preserve the author attribution below.
- To use this work in a closed-source or proprietary product, or to run it as a
  closed SaaS, you need a **separate written commercial license**, which may
  include a royalty or revenue share. See [NOTICE](./NOTICE), Section 8, and
  contact me.

### Attribution (required)

Per AGPL-3.0 Section 7(b), the following attribution must be preserved, visibly
and unmodified, in any copy, fork or deployment of this project:

> **Miabeyefendi (Mustafa Ihsan Albayrak)** - https://github.com/Miabeyefendi

### Disclaimer

This software is provided "as is", without warranty of any kind. You run it
entirely at your own risk and are solely responsible for your own use, including
compliance with the terms of service of any third-party platform it interacts
with. Valve and Steam are not affiliated with or endorsed by the author; their
names and trademarks belong to their respective owners. The author accepts no
liability for account bans, data loss or any other damages, to the maximum extent
permitted by applicable law. Full terms are in the [LICENSE](./LICENSE) and
[NOTICE](./NOTICE) files.

---

## 📬 Contact

- GitHub: [@miabeyefendi](https://github.com/Miabeyefendi)
- For commercial licensing or revenue-sharing enquiries, reach me through my
  GitHub profile.
