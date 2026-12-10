# 🛠️ SteamEdge für Entwickler

[English](../DEVELOPERS.md) · [Türkçe](./DEVELOPERS_TR.md) · **Deutsch** · [Español](./DEVELOPERS_ES.md) · [简体中文](./DEVELOPERS_ZH.md) · [Русский](./DEVELOPERS_RU.md)

[← Zurück zur README](./README_DE.md)

Wie der Code aufgebaut ist, wie man ihn startet und testet und welchen Gewohnheiten das Projekt folgt. Wie du eine Änderung einreichst (Lizenz, Pull Requests), steht unter [Mitwirken](./CONTRIBUTING_DE.md); lies das zuerst.

## Einrichten

Du brauchst Node.js 20 oder neuer (entwickelt wird mit Node 24 und npm 11) und für den gepackten Build Windows 10 oder neuer.

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

| Befehl | Was er macht |
|---|---|
| `npm start` | Startet die App aus dem Quellordner |
| `npm test` | Führt alle Tests aus: die Node-Tests in `tests/unit` und die Electron-Tests in `tests/integration` (`npm test -- unit`, `npm test -- integration` oder ein Teil eines Dateinamens, um weniger auszuführen) |
| `npm run verify` | Statische Prüfungen: fehlende und doppelte Element-IDs, nicht geschlossene Tags, IPC-Kanäle ohne Gegenstück, lange Gedankenstriche, tote Einstellungsschlüssel |
| `npm run lang` | Prüft die fünf Wörterbücher der Oberfläche (fehlende Einträge, Platzhalter, Schlüssel mit HTML) |
| `npm run build` | Packt den portablen Build für Windows x64 nach `releases/` |
| `npm run changelog` | Fügt die Hinweise aus `build/changelog/<version>.md` hinzu, die noch nicht in `CHANGELOG.md` stehen |

`npm run verify` und `npm run lang` müssen beide bestehen, bevor du einen Pull Request öffnest.

## Aufbau

```
main.js                  Hauptprozess: Fenster, Steam-Verbindungen, IPC-Handler, Aufgaben
preload.js               die Brücke: window.imu.* in der Seite, eine Funktion pro IPC-Kanal
src/core/                Logik ohne Seite
  steamEngine.js         die Steam-Verbindung: Anmeldung, Inventar, Markt, Errungenschaften, Chat
  farmController.js      der Ablauf des Kartenfarmens (Modi, Warteschlange, Position)
  realisticPlan.js       Realistischer Modus: Ziele, Dauern, Freischaltzeiten
  resumeJobs.js          was beim Ende der App lief und wie es wieder startet
  windowFit.js           wie die Seite an Fenster und Oberflächenskalierung angepasst wird
  inventorySources.js    die Inventare anderer Spiele
  localProxy.js          der kleine lokale Proxy, durch den SOCKS5-Proxys im Fenster funktionieren
  keyMigration.js        alte Namen von Einstellungen, Schlüsseln und Dateien, auf die neuen abgebildet
  logger.js              die Protokolle unter logs/: Ereignisse, Verbindungsverlauf, Abstürze
  translation.js         Übersetzung für Texte, die im Hauptprozess entstehen
src/services/            Anmeldung, das Skript für die Marktgebühr, die Update-Prüfung
src/utils/               csv.js (Inventarexport), quickNav.js (Rangfolge der Befehlspalette)
src/main/                die Oberfläche: main.html, pages/, js/, style/, fonts/
src/login/               der Anmeldebildschirm
src/main/js/lang/        die fünf Wörterbücher
build/                   build.js, verify.js, lang.js, changelog.js, changelog/ (die Versionshinweise)
tests/                   unit/, integration/, run.js
assets/, design/         Abzeichen und Schaltflächen für die README, Screenshots
```

- **Ein Fenster, einfache Skripte.** Die Oberfläche besteht aus HTML und einfachen Skripten, ohne Bundler. Die Seiten teilen sich einen globalen Gültigkeitsbereich, eine Funktion aus `common.js` ist also in `settings.js` aufrufbar. Ein Skript, das etwas von einer anderen Seite braucht, prüft zuerst `typeof fn === 'function'`.
- **Die Ladereihenfolge zählt.** `main.html` lädt `theme.js`, `i18n.js` und `common.js` (Tabs und gemeinsame Helfer), die daraus herausgelösten gemeinsamen Teile (`format` für Geld und Datum, `modules`, `keyboard`, `rail`, `tooltip`, `notify` für Kurzmeldungen und Desktop-Benachrichtigungen), dann die Teile des Fensters, die jede Seite nutzt (`sounds`, `profile`, `update`, `topbar`, `connection`, `accounts`), dann ein Skript pro Seite. Eine Seite kann eigene Helfer haben, die vor ihr (`prices.js` und `sell.js` für das Inventar) oder nach ihr (`realistic-options.js`) geladen werden. Code, der beim Laden eines Skripts läuft, kann nur nutzen, was ein früheres Skript deklariert hat; Code in einer Funktion oder einem Ereignishandler kann alles nutzen.
- **Der Hauptprozess ist genauso aufgeteilt.** `main.js` richtet die Datenordner ein und verbindet die Module unter `src/backend/`, eines pro Bereich (`accountjobs` für das, was pro Konto läuft, `cardfarm`, `connectionstate`, `hours`, `realistic`, `inventory`, `profile`, `achievements`, `market`, `sell`, `auth`, `system`, `settingsipc`...). Jedes ist eine Funktion, die als `ctx` erhält, was sie braucht, und zurückgibt, was andere nutzen.
- **Die Seite berührt Node nie.** Die Kontextisolierung ist an, die Node-Integration aus, und eine Content Security Policy begrenzt, was geladen wird. Alles, was die Seite kann, ist ein Kanal in `preload.js` mit einem Handler im Hauptprozess; `npm run verify` schlägt fehl, wenn einer Seite das Gegenstück fehlt.
- **Steam ist die einzige Quelle der Wahrheit.** Eine Zahl, die sich nicht abrufen lässt, erscheint als Strich und wird nie geschätzt.
- **Die Daten liegen neben der Programmdatei** (`settings/`, `cache/`, `logs/`). Jede JSON-Datei wird in eine temporäre Datei geschrieben, auf die Platte gebracht und über die alte umbenannt; die letzte gute Kopie bleibt als `.bak`.
- **Aufgaben laufen im Hauptprozess,** pro Konto: Kartenfarmen (`farmController`), Stunden-Booster, Realistischer Modus, Einlösen von Schlüsseln. Die Seite startet, stoppt und zeigt sie nur an, eine Aufgabe überlebt es also, wenn das Fenster verborgen wird.

## Gewohnheiten

- **Code auf Englisch:** Bezeichner, Kommentare, Protokollmeldungen, Element-IDs, IPC-Kanäle, Einstellungsschlüssel und Dateinamen. Kommentare sagen warum, nicht was.
- **Oberflächentext ist die Ausnahme.** Seine Ausgangssprache ist Türkisch, und der türkische Text ist der Schlüssel des Eintrags in den fünf Dateien unter `src/main/js/lang/` (`en`, `de`, `es`, `zh`, `ru`). Neuer Text braucht einen Eintrag in allen fünf, danach `npm run lang`. Nimm kein kurzes, allgemeines Wort als Schlüssel (es würde dasselbe Wort auch anderswo übersetzen).
- **Gespeicherte Daten umbenennen.** Wenn du einen Schlüssel umbenennst, der unter `settings/` oder `cache/` geschrieben wird, trage den alten Namen in `src/core/keyMigration.js` ein, damit Dateien älterer Versionen weiter funktionieren.
- **Keine Abhängigkeit ohne Grund.** Zur Laufzeit braucht die App nur `steam-user`, `steam-session` und `qrcode`. Frag, bevor du eine hinzufügst.
- **Ein Geheimnis kommt nie in eine Datei, die eingecheckt wird.** Kein Token, kein Cookie, kein Schlüssel. Auch nie ins Protokoll.
- **Oberflächentext wird maskiert.** Alles, was von Steam kommt (Namen, Nachrichten, Fehler), geht durch `esc()`, bevor es ins HTML kommt.

## Tests

`npm test` führt alles aus und dauert einige Minuten.

- **`tests/unit`** laufen in Node. Sie decken die reine Logik ab (Kartenfarmen, Plan des Realistischen Modus, Dateien zum Fortsetzen, Markt- und Schlüsselwarteschlange, die Steam-Engine gegen eine falsche Verbindung) und einen Teil des Hauptprozesses: Der Test schneidet einen Block zwischen Markierungskommentaren heraus und führt ihn gegen Platzhalter aus.
- **`tests/integration`** starten Electron mit einer falschen IPC-Schicht aus `preload.js` und öffnen die echten Seiten in einem Fenster, das nie gezeigt wird; dann klicken, tippen und lesen sie. Ein Test, den man ansehen muss, kann Screenshots schreiben (`SHOTS=<Ordner>`) und sein Fenster zeigen (`SHOW=1`). Das Layout wird in mehreren Sprachen der Oberfläche geprüft, weil längere Wörter zuerst keinen Platz mehr haben.
- Eine Änderung an der Oberfläche bringt eine Prüfung in einem dieser Tests mit. Zahlen können lügen, ein Screenshot nicht: Sieh ihn dir an.

## Releases

Jedes Release hat einen Hinweis in `build/changelog/<version>.md` (daraus werden der Release-Text und ein Eintrag in `CHANGELOG.md`), eine neue Version mit `npm version`, einen Build und den SHA-256 jeder Release-Datei in der README und im Hinweis. Änderungen kommen nur über einen Pull Request nach `main`, der CodeQL besteht.
