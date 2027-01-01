# 🛠️ SteamEdge für Entwickler

[English](../DEVELOPERS.md) · [Türkçe](./DEVELOPERS_TR.md) · **Deutsch** · [Español](./DEVELOPERS_ES.md) · [简体中文](./DEVELOPERS_ZH.md) · [Русский](./DEVELOPERS_RU.md)

[← Zurück zur README](./README_DE.md)

Wie der Code aufgebaut ist, wie man ihn startet und testet und welchen Gewohnheiten das Projekt folgt. Wie du eine Änderung einreichst (Lizenz, Pull Requests), steht unter [Mitwirken](./CONTRIBUTING_DE.md); lies das zuerst.

## Zwei Versionen, zwei Branches

| Branch | Was darin liegt |
|---|---|
| `main` | Die Rust-Version in `rust/`, die Dokumente und die Screenshots |
| `electron` | Die Electron-Version (5.0.0) mit ihren Tests, ihren Build-Skripten und ihrer eigenen Fassung dieser Seite |

Kommentare im Rust-Code nennen Dateien wie `src/main/js/hours.js`: Sie liegen auf dem Branch `electron`, und die Rust-Version folgt ihren Regeln. Der Rest dieser Seite betrifft `main`. Für die Electron-Version:

```bash
git clone -b electron https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

## Einrichten

Du brauchst Windows 10 (1903) oder neuer, Rust 1.100 mit der Toolchain `x86_64-pc-windows-gnu` und MinGW-w64 im `PATH` (`gcc` und `windres`). Node.js und Inno Setup brauchst du nur zum Verpacken.

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge/rust
cargo run -p steamedge
```

| Befehl (in `rust/`) | Was er tut |
|---|---|
| `cargo test` | Führt alle Tests aus, auch den, der die fünf Wörterbücher vergleicht |
| `cargo clippy --all-targets` | Statische Prüfungen |
| `cargo fmt --check` | Formatierung |
| `cargo build --release -p steamedge` | Die Release-exe |
| `node package.js` | Verpackt diese exe nach `releases/`: Ordner, zip und Setup |

Die ersten drei müssen bestehen, bevor du einen Pull Request öffnest.

## Aufbau

```
rust/steam-core/         Steam ohne Fenster: Anmeldung, Verbindung, Kartenfarmen, Erfolge, Markt, Updateprüfung
rust/ui/src/             das Fenster (GPUI), eine Datei pro Seite: card.rs, hours_page.rs, inventory_page.rs...
  kit.rs, theme.rs       die gemeinsamen Teile der Seiten und die zwei Themes
  shell.rs, frame.rs     Titelleiste, obere Leiste, Seitenmenü
  engine/                was hinter den Seiten läuft: Konten, Aufgaben, Zeitpläne, Speicherung, Sicherung
rust/ui/lang/            die fünf Wörterbücher
rust/ui/*.json           Standardeinstellungen und die alten Namen umbenannter Schlüssel
rust/ui/assets/, fonts/  Symbol, Logo, Geist
rust/vendor/             steam-vent mit vier Änderungen, aufgeführt in rust/Cargo.toml
rust/changelog/          die Versionshinweise
rust/package.js          das Verpacken, mit setup.iss und setup-art/ für das Setup
assets/, design/         Abzeichen und Schaltflächen der README, Screenshots
```

- **Steam ist die einzige Quelle.** Eine Zahl, die sich nicht abrufen lässt, erscheint als Strich und wird nie geschätzt.
- **Die Daten liegen neben der exe** (`settings/`, `cache/`, `logs/`), mit denselben Dateien und Schlüsseln wie bei der Electron-Version.
- **Aufgaben laufen in der Engine,** pro Konto. Die Seiten starten, stoppen und zeigen sie nur, deshalb läuft eine Aufgabe bei verstecktem Fenster weiter.

## Gewohnheiten

- **Code auf Englisch:** Bezeichner, Kommentare, Log-Meldungen, Einstellungsschlüssel und Dateinamen. Kommentare sagen warum, nicht was.
- **Oberflächentext ist die Ausnahme.** Seine Ausgangssprache ist Türkisch, und der türkische Text ist der Schlüssel des Eintrags in den fünf Dateien unter `rust/ui/lang/` (`en`, `de`, `es`, `zh`, `ru`). Neuer Text braucht einen Eintrag in allen fünf, sonst schlägt `cargo test` fehl. Nimm kein kurzes, allgemeines Wort als Schlüssel (es würde dasselbe Wort auch anderswo übersetzen).
- **Gespeicherte Daten umbenennen.** Wenn du einen Schlüssel umbenennst, der unter `settings/` oder `cache/` geschrieben wird, trage den alten Namen in `rust/ui/key-migration.json` ein, damit Dateien älterer Versionen weiter funktionieren.
- **Keine Abhängigkeit ohne Grund.** Frag, bevor du eine hinzufügst.
- **Ein Geheimnis kommt nie in eine Datei, die committet wird.** Kein Token, kein Cookie, kein Schlüssel. Auch nicht ins Log.
- Eine Änderung an der Oberfläche wird in beiden Themes und in einem schmalen und einem breiten Fenster angesehen.

## Versionen

Jede Version hat einen Hinweis in `rust/changelog/<Version>.md` (er wird der Text des Releases), die Versionsnummer in `rust/Cargo.toml`, einen Build, ein Paket und den SHA-256 der Dateien in der README. Rust-Releases tragen das Tag `rust-<Version>`, Electron-Releases nur die Nummer. Änderungen kommen über einen Pull Request nach `main`, der CodeQL besteht.
