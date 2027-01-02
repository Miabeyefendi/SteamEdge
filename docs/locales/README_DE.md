<div align="center">

<img src="../../assets/logo-mark.svg" width="120" alt="SteamEdge">

# SteamEdge

**Sammle Steam-Sammelkarten, baue Spielzeit auf und verwalte Errungenschaften, ohne den Steam-Client je zu öffnen.**

[![Lizenz: AGPL v3](https://img.shields.io/badge/Lizenz-AGPL_v3-A78BFA?style=for-the-badge&logo=gnu&logoColor=white)](../../LICENSE)
[![Version](https://img.shields.io/github/v/release/Miabeyefendi/SteamEdge?style=for-the-badge&color=F59E0B&label=Version)](https://github.com/Miabeyefendi/SteamEdge/releases/latest)
[![Plattform](https://img.shields.io/badge/Windows-1E293B?style=for-the-badge&logo=windows&logoColor=white)](#-installation)
[![Status](https://img.shields.io/badge/Status-aktiv-22C55E?style=for-the-badge)](#)
[![Autor](https://img.shields.io/badge/von-Miabeyefendi-0EA5E9?style=for-the-badge&logo=github&logoColor=white)](https://github.com/Miabeyefendi)

[English](../../README.md) · [Türkçe](./README_TR.md) · **Deutsch** · [Español](./README_ES.md) · [简体中文](./README_ZH.md) · [Русский](./README_RU.md)

[Installation](#-installation) · [Funktionen](./FEATURES_DE.md) · [Verwendung](#-schnellstart) · [Anleitung](./TUTORIAL_DE.md) · [Änderungen](../../CHANGELOG.md)

<a href="https://github.com/Miabeyefendi/SteamEdge/releases/latest">
  <img src="../../assets/btn-download.svg" height="52" alt="Neueste Version herunterladen">
</a>
<a href="./TUTORIAL_DE.md">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-tutorial-dark.svg">
    <img src="../../assets/btn-tutorial.svg" height="52" alt="Anleitung lesen">
  </picture>
</a>

<img src="../../design/screenshots/de/Overview.webp" width="92%" alt="SteamEdge farmt Karten, sammelt Stunden und verwaltet Errungenschaften ohne den Steam-Client">

</div>

---

<div align="center">

<img src="../../assets/security-banner.svg" width="100%" alt="Sicherheit: zuerst lesen">

</div>

## 🔐 Sicherheit und deine Steam-Anmeldung

> [!WARNING]
> **SteamEdge kann in deinem Steam-Konto handeln: Karten farmen, Stunden sammeln, Errungenschaften freischalten und Gegenstände auf dem Markt anbieten. Hier steht genau, was es mit deiner Anmeldung macht, wo es sie aufbewahrt und was es über das Netz sendet, damit du entscheiden kannst, ob du es nutzen möchtest.**

**Kurz gesagt:** Dein Passwort wird nie auf die Festplatte geschrieben, die App spricht nur mit Steam, dessen Bildservern und der öffentlichen Release-Liste von GitHub, und es gibt keine Telemetrie, keine Analyse und keinen Server von mir. Was sie wo aufbewahrt und wie du das selbst prüfst, steht unter [Datenschutz und Sicherheit](./PRIVACY_DE.md).

---

## ✨ Das Wichtigste

- **Karten farmen** - Zeigt deine Spiele als "wird gespielt" an, damit Sammelkarten droppen.
- **Stunden-Booster** - Hält bis zu 32 Spiele gleichzeitig offen, auf Wunsch mit Stundenabgleich, der eine Auswahl auf dieselbe Gesamtzeit bringt.
- **Errungenschaften** - Liest den echten gesperrten und freigeschalteten Zustand direkt aus dem Steam-Protokoll und schaltet gesammelt frei oder sperrt wieder.
- **Realistischer Modus** - Schaltet die Errungenschaften eines Spiels von der häufigsten bis zur seltensten frei, verteilt über die Zeit, die ein echter Spieler bräuchte, sodass das Profil wirklich gespielt aussieht. Die Spiele der Warteschlange können gleichzeitig laufen, je fünf auf einmal.
- **Inventar und Markt** - Echte Verkaufshistorie, Orderbuch, Durchschnittspreise in einem Rutsch und Verkauf, alles in der Währung deines Guthabens.
- **Produktschlüssel** - Füge eine Liste von Schlüsseln ein, sie werden im Hintergrund nacheinander eingelöst.
- **Mehrere Konten** - Mehrere Konten gleichzeitig verbunden, jedes farmt im Hintergrund, Wechsel ohne Verlust des Fortschritts.
- **Jeder Bildschirm** - Quer, hochkant oder ein Nebenbildschirm in Handygröße: Wähle eine Fensterform, und die Seiten ordnen sich passend an.
- **Kein Steam-Client** - Spricht Steams eigenes Netzwerkprotokoll.
- **Setup oder portabel** - Installiere es mit dem Setup, oder entpacke das Archiv und starte es. In beiden Fällen bleiben deine Daten neben der Programmdatei, und **Jetzt aktualisieren** holt die nächste Version.

**[Alle Funktionen ansehen →](./FEATURES_DE.md)**

---

## 📸 Screenshots

<div align="center">

| | |
|:-:|:-:|
| <img src="../../design/screenshots/de/CardFarming.webp" alt="Karten farmen"><br><sub>Karten farmen</sub> | <img src="../../design/screenshots/de/HourBoostr.webp" alt="Stunden-Booster"><br><sub>Stunden-Booster</sub> |
| <img src="../../design/screenshots/de/Achievements.webp" alt="Errungenschaften"><br><sub>Errungenschaften</sub> | <img src="../../design/screenshots/de/RealisticMode.webp" alt="Realistischer Modus"><br><sub>Realistischer Modus</sub> |
| <img src="../../design/screenshots/de/RealisticModeAdvanced.webp" alt="Realistischer Modus, erweitert"><br><sub>Realistischer Modus, erweitert</sub> | <img src="../../design/screenshots/de/Market.webp" alt="Inventar & Markt"><br><sub>Inventar & Markt</sub> |
| <img src="../../design/screenshots/de/Market2.webp" alt="Markt, Orderbuch"><br><sub>Markt, Orderbuch</sub> | <img src="../../design/screenshots/de/Chat.webp" alt="Steam-Chat"><br><sub>Steam-Chat</sub> |
| <img src="../../design/screenshots/de/SettingsGeneral.webp" alt="Einstellungen"><br><sub>Einstellungen</sub> |  |

</div>

---

## 📦 Installation

### Voraussetzungen

| | |
|---|---|
| Betriebssystem | Windows 10 oder neuer, 64 Bit |
| Steam-Konto | Mit eingerichtetem Steam Guard, mobil oder per E-Mail |
| Speicherplatz | Etwa 300 MB entpackt |
| Steam-Client | Nicht erforderlich und nicht verwendet |

> [!WARNING]
> **Versionen vor 4.4.0 werden nicht mehr unterstützt.** Sie werden nicht mehr gepflegt und nicht mehr korrigiert. Seit 1.9.4 ließ sich die Kartenliste von Konten mit eigener Steam-Profiladresse nicht lesen (Steam leitet ihre Seiten inzwischen um), deshalb aktualisierte das Kartenfarmen seine Warteschlange nicht mehr. Wechsle zu 4.4.0 oder neuer: Drücke in der App **Jetzt aktualisieren** oder lade die Version von der [Release-Seite](https://github.com/Miabeyefendi/SteamEdge/releases/latest) herunter.

### Installieren

Zwei Wege, dasselbe Programm:

**Installiert.** Lade `SteamEdge-Electron-Setup-v<Version>.exe` von der [Release-Seite](https://github.com/Miabeyefendi/SteamEdge/releases/latest) herunter. Das Setup zeigt die Lizenz und fragt, wohin installiert werden soll (standardmäßig Program Files, jeder Ordner geht) und in welcher Sprache SteamEdge startet. Deine Einstellungen und Konten liegen wie bei der portablen Kopie in den Ordnern `settings` und `cache` neben der exe; du kannst sie also durch Kopieren dieser Ordner zwischen beiden umziehen. Ein Update rührt sie nie an.

**Portabel.** Lade `SteamEdge-Electron-v<Version>-win-x64.rar` (oder die `.zip`) herunter, entpacke sie an einen beliebigen Ort und starte `SteamEdge.exe`. Es wird nichts installiert und nichts außerhalb dieses Ordners geschrieben.

Zum Aktualisieren drückst du im Update-Fenster **Jetzt aktualisieren**: Die App lädt die neue Version aus dem GitHub-Release dieses Projekts, prüft ihren SHA-256 und installiert sie (eine installierte Kopie startet das neue Setup, bei einer portablen Kopie werden die Dateien an Ort und Stelle ersetzt; die Einstellungen bleiben erhalten). Kopien vor 3.0.0 können sich nicht selbst aktualisieren: Entpacke die neue Version in einen leeren, neuen Ordner und kopiere den Ordner `settings/` aus dem alten hinein.

Korrekturen an 5.0.0 erscheinen ohne neue Nummer im selben Release, deshalb bietet **Jetzt aktualisieren** sie nicht an: Wie du eine bekommst, steht in den [häufigen Fragen](./FAQ_DE.md).

Den SHA-256 jeder Datei findest du in der [englischen README](../../README.md#install) und in den Versionshinweisen. Prüfen kannst du ihn in PowerShell mit `Get-FileHash .\<Dateiname>`.

### SteamEdge Rust

Ein zweiter Build derselben App, in Rust geschrieben, die Oberfläche wird mit GPUI gezeichnet. Gleiche Seiten, gleiche Einstellungen, gleiche Funktionen; es ist eine einzige exe und braucht keine Browser-Komponente. Der Electron-Build oben bleibt das Hauptprogramm.

| | Electron 5.0.0 | Rust 3.0.0 |
|---|---|---|
| Download | 132 MB zip | 10,8 MB zip, 9,7 MB Setup |
| Auf der Platte | etwa 300 MB | 23,9 MB |
| Speicher nach dem Start (privat) | etwa 143 MB | etwa 96 MB |

Gemessen auf demselben Rechner mit denselben Einstellungen, beide im Infobereich gestartet. Braucht Windows 10 (1903 oder neuer) oder 11, 64 Bit, und eine Grafikkarte mit DirectX 11.

**Installiert.** `SteamEdge-Rust-Setup-v3.0.0.exe` ([rust-3.0.0](https://github.com/Miabeyefendi/SteamEdge/releases/tag/rust-3.0.0)). Es installiert in einen eigenen Ordner (`SteamEdge Rust`), neben dem Electron-Build, wenn du beide hast.

**Portabel.** `SteamEdge-Rust-v3.0.0-win-x64.zip` entpacken und `SteamEdge.exe` starten.

**Umstieg vom Electron-Build.** Kopiere dessen Ordner `settings` und die Datei `cache\chromium\Local State` an dieselben Stellen neben der Rust-`SteamEdge.exe`. Deine Konten öffnen sich angemeldet.

Der Quellcode der Rust-Version liegt auf `main`, der der Electron-Version auf dem Branch [`electron`](https://github.com/Miabeyefendi/SteamEdge/tree/electron).

Gebaut aus `rust/` mit `cargo build --release -p steamedge`, verpackt mit `node rust/package.js` (Setup: Inno Setup, `rust/setup.iss`).

SHA-256 von `SteamEdge-Rust-Setup-v3.0.0.exe`:
`8444aad4b1f8221dd770cfa5f6d25fe2d82a435764a74bcd097360da9d217f4c`

SHA-256 von `SteamEdge-Rust-v3.0.0-win-x64.zip`:
`e8c6c47bf52b250fc2976cc576db66c3a77058580bc707d9f2b98bdeb0f931e5`

---

## 🚀 Schnellstart

Beim ersten Start erscheint der Anmeldebildschirm. Scanne den QR-Code mit der mobilen Steam-App, oder wechsle zum Passwort-Tab und gib deine Zugangsdaten samt Steam-Guard-Code ein. Gespeichert wird nur ein Sitzungstoken in `settings/` neben der Programmdatei, sonst nichts.

Danach zeigt die Übersicht, was läuft und was bereitsteht. Öffne **Karten farmen**, aktualisiere die Liste, wähle einen Modus und drücke Starten. Alles andere kann warten, bis du die [Anleitung](./TUTORIAL_DE.md) gelesen hast.

---

## 📖 Dokumentation

- [**Funktionen**](./FEATURES_DE.md) - alles, was die App kann
- [**Anleitung**](./TUTORIAL_DE.md) - jede Funktion und jede Einstellung, vollständig erklärt
- [**Einstellungen**](./SETTINGS_DE.md) - wo die Einstellungen liegen und welche Schlüssel man kennen sollte
- [**Datenschutz und Sicherheit**](./PRIVACY_DE.md) - was mit deiner Anmeldung geschieht und was über das Netz geht
- [**Häufige Fragen**](./FAQ_DE.md) - Sperren, Preise, Errungenschaften, die sich nicht freischalten lassen, Updates
- [**Roadmap**](./ROADMAP_DE.md) - was fertig ist und was als Nächstes kommt
- [**Änderungen**](../../CHANGELOG.md) - was sich in jeder Version geändert hat (Englisch)
- [**Für Entwickler**](./DEVELOPERS_DE.md) - Aufbau des Codes, Tests, Gewohnheiten
- [**Mitwirken**](./CONTRIBUTING_DE.md) - wie du eine Änderung einreichst
- [**Sicherheitsmeldungen**](./SECURITY_DE.md) - wie du eine Schwachstelle vertraulich meldest

---

## 🤝 Mitwirken

Beiträge sind willkommen. Lies zuerst [Mitwirken](./CONTRIBUTING_DE.md) und den
[Verhaltenskodex](./CODE_OF_CONDUCT_DE.md). Mit deinem Beitrag stimmst du zu,
deine Arbeit unter der AGPL-3.0 zu lizenzieren.

<div align="center">
<a href="https://github.com/Miabeyefendi/SteamEdge/issues/new?template=bug_report.yml">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-report-bug-dark.svg">
    <img src="../../assets/btn-report-bug.svg" height="52" alt="Fehler melden">
  </picture>
</a>
<a href="https://github.com/Miabeyefendi/SteamEdge/stargazers">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-star-dark.svg">
    <img src="../../assets/btn-star.svg" height="52" alt="Dem Repository einen Stern geben">
  </picture>
</a>
</div>

---

## 📜 Lizenz

Dieses Projekt steht unter der **GNU Affero General Public License v3.0
(AGPL-3.0)**, zusammen mit den Zusatzbedingungen in der Datei
[NOTICE](../../NOTICE). Kurz gefasst:

- Du darfst diese Software kostenlos nutzen, untersuchen, ändern, weitergeben und
  sogar Geld damit verdienen, **solange** du den vollständigen Quellcode unter der
  AGPL-3.0 verfügbar hältst, auch bei gehosteter Nutzung, SaaS oder Nutzung über
  ein Netzwerk (AGPL Abschnitt 13), und die Urheberangabe unten erhältst.
- Um dieses Werk in einem quellgeschlossenen oder proprietären Produkt zu verwenden
  oder als geschlossenes SaaS zu betreiben, brauchst du eine **gesonderte
  schriftliche kommerzielle Lizenz**, die eine Lizenzgebühr oder Umsatzbeteiligung
  enthalten kann. Siehe [NOTICE](../../NOTICE), Abschnitt 8, und melde dich bei mir.

### Urheberangabe (erforderlich)

Nach AGPL-3.0 Abschnitt 7(b) muss die folgende Angabe in jeder Kopie, jedem Fork
und jeder Bereitstellung dieses Projekts sichtbar und unverändert erhalten bleiben:

> **Miabeyefendi (Mustafa Ihsan Albayrak)** - https://github.com/Miabeyefendi

### Haftungsausschluss

Diese Software wird "wie besehen" bereitgestellt, ohne jede Gewährleistung. Du
betreibst sie vollständig auf eigenes Risiko und bist allein für deine Nutzung
verantwortlich, einschließlich der Einhaltung der Nutzungsbedingungen aller
Drittplattformen, mit denen sie interagiert. Valve und Steam stehen in keiner
Verbindung zum Autor und unterstützen dieses Projekt nicht; ihre Namen und Marken
gehören den jeweiligen Inhabern. Der Autor haftet im gesetzlich größtmöglichen
Umfang nicht für Kontosperren, Datenverlust oder sonstige Schäden. Die vollständigen
Bedingungen stehen in den Dateien [LICENSE](../../LICENSE) und [NOTICE](../../NOTICE).

---

## 📬 Kontakt

- GitHub: [@miabeyefendi](https://github.com/Miabeyefendi)
- Für kommerzielle Lizenzen oder Umsatzbeteiligung erreichst du mich über mein
  GitHub-Profil.
