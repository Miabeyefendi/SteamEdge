[← Zurück zur README](./README_DE.md)

# Richtlinien für Beiträge

[English](../../CONTRIBUTING.md) · [Türkçe](../../CONTRIBUTING.md#part-b---türkçe) · **Deutsch** · [Español](./CONTRIBUTING_ES.md) · [简体中文](./CONTRIBUTING_ZH.md) · [Русский](./CONTRIBUTING_RU.md)

> Dies ist eine Übersetzung zur Erleichterung. **Maßgeblich ist die englische
> Fassung** in [CONTRIBUTING.md](../../CONTRIBUTING.md). Weichen beide voneinander
> ab, gilt die englische.

Maintainer: **Mustafa Ihsan Albayrak (@miabeyefendi)** - https://github.com/Miabeyefendi

Danke, dass du dir Zeit für einen Beitrag nimmst. Einen Fehler melden, eine Funktion
vorschlagen oder Code schicken: Alles davon hilft wirklich. Lies bitte zuerst die
kurzen Grundregeln unten. Es gibt sie, um das Projekt ordentlich zu halten und die
Arbeit zu schützen, die darin steckt.

Ich bin ein unabhängiger Entwickler, kein Entwicklungsteam eines Konzerns. Klare,
einfache Beiträge sind mir lieber als Bürokratie, lange Besprechungen und schwere
Abläufe.

---

### 1. Lizenz der Beiträge (zuerst lesen)

Mit jedem Beitrag (Pull Request, Patch oder anderes Material) stimmst du zu:

- Dein Beitrag ist **dein eigenes, originales Werk**, oder du hast das Recht, ihn
  einzureichen, und er verletzt nicht wissentlich Urheber-, Patent-, Marken- oder
  andere Rechte anderer.
- Dein Beitrag steht unter der Lizenz des Projekts, der **GNU Affero General Public
  License v3.0 (AGPL-3.0)**, zu denselben Bedingungen wie der Rest des Projekts.
  Siehe die Datei [LICENSE](../../LICENSE).
- Das Urheberrecht an deinem Beitrag bleibt bei dir; du lizenzierst ihn lediglich
  unter der AGPL-3.0 an das Projekt (und seine Nutzer). Eine gesonderte Übertragung
  des Urheberrechts gibt es nicht.

Wenn du diesen Bedingungen nicht zustimmen kannst, reiche bitte keinen Code ein.

### 2. Die rote Linie: null Toleranz bei Plagiaten

Bei Open Source geht es darum, Wissen zu teilen. Die Arbeit anderer auszunutzen, ist
hier nicht willkommen. Wenn du beiträgst:

1. **Der Code muss von dir sein.** Kopiere keinen Code aus dem Repository eines
   anderen Entwicklers oder von anderswo ohne Erlaubnis und passende Lizenz, um ihn
   dann als deinen einzureichen. Schicke deine eigene Arbeit und deine eigenen
   Lösungen.
2. **Entferne keine Urheberangaben.** Ein PR, der die Nennung des Autors,
   Lizenzköpfe oder rechtliche Hinweise in den Dateien des Projekts entfernt,
   versteckt oder ändert, wird abgelehnt.
3. **Respektiere das Copyleft.** Nach dem Merge ist dein Code Teil eines
   AGPL-3.0-Projekts. Wenn du dieses Projekt nehmen, etwas Code hinzufügen und es in
   ein quellgeschlossenes oder gehostetes kommerzielles Produkt verwandeln willst,
   bist du hier falsch.

Wer beim Plagiieren oder beim Missbrauch der Lizenz ertappt wird, wird dauerhaft aus
dem Projekt ausgeschlossen.

### 3. Einen Fehler melden

Wenn etwas kaputt ist, öffne bitte ein Issue. Meldungen, die nur "geht nicht, Hilfe"
sagen, werden geschlossen. Halte dich bitte an diese Vorlage:

- **Was ist das Problem?** Eine kurze Zusammenfassung des Fehlers.
- **Schritte zum Nachstellen.** Was du der Reihe nach getan hast (zum Beispiel:
  1. Schaltfläche gedrückt, 2. Passwort eingegeben, 3. Bildschirm abgestürzt).
- **Erwartetes Ergebnis.** Was hätte passieren sollen.
- **Tatsächliches Ergebnis.** Was wirklich passiert ist. Füge wenn möglich das
  Fehlerprotokoll oder einen Screenshot bei.
- **Umgebung.** Betriebssystem, Version von Laufzeit oder Browser und Version oder
  Commit des Projekts.

Für alles, was nach einer **Sicherheitslücke** aussieht, öffne KEIN öffentliches
Issue, sondern folge den [Sicherheitsrichtlinien](./SECURITY_DE.md).

### 4. Eine Funktion vorschlagen

Du hast eine großartige Idee? Bevor du 500 Zeilen Code schreibst:

1. Öffne ein Issue und beschreibe die Idee ausführlich.
2. Lass uns besprechen, warum sie gebraucht wird und wie sie ins Projekt passt.
3. Wenn sie zur Richtung des Projekts passt, sage ich "leg los und schick einen PR".
   Das erspart dir die Enttäuschung, etwas zu schreiben, das dann abgelehnt wird.

### 5. Programmierstandards

Das hier ist nicht Google oder Microsoft. Bitte bring keine überkonstruierte
Konzernarchitektur mit 50 Schichten mit.

- **Kein Spaghetticode.** Halte den Code einfach und lesbar. Geradlinige Logik
  schlägt clevere Ketten.
- **Kommentare erklären das "Warum".** Schreib, warum der Code so ist, nicht was eine
  offensichtliche Zeile tut.
- **Halte dich an den Stil des Projekts.** Folge bei Einrückung, Zeilenenden und
  Leerraum den vorhandenen Regeln in `.editorconfig` und `.gitattributes`.
  Unterstützt dein Editor EditorConfig, geschieht das automatisch.
- **Code auf Englisch.** Bezeichner, Kommentare, Protokollmeldungen, Element-IDs,
  Namen von IPC-Kanälen, Einstellungsschlüssel und Dateinamen sind englisch. Die
  Ausnahme ist Text, den der Nutzer sieht: Seine Ausgangssprache ist Türkisch, und
  der türkische Text selbst ist der Schlüssel in den fünf Wörterbüchern unter
  `rust/ui/lang/` (`en`, `de`, `es`, `zh`, `ru`). Neuer Oberflächentext braucht
  einen Eintrag in allen fünf.
- **Führe die Prüfungen aus.** In `rust/` müssen `cargo test` (vergleicht auch die
  Wörterbücher), `cargo clippy --all-targets` und `cargo fmt --check` bestehen, bevor
  du einen PR öffnest.
- **Korrekturen an der Electron-Version gehen auf den Branch `electron`.** Dort prüfst
  du mit `npm run verify`, `npm run lang` und `npm test`.
- **Gespeicherte Daten umbenennen.** Wenn du einen Schlüssel umbenennst, der in eine
  Datei unter `settings/` oder `cache/` geschrieben wird, trage den alten Namen in
  `rust/ui/key-migration.json` ein, damit Dateien älterer Versionen weiter
  funktionieren.

Wie der Code aufgebaut ist und getestet wird, steht unter
[Für Entwickler](./DEVELOPERS_DE.md).

### 6. Ablauf eines Pull Requests

Wenn dein Code fertig ist:

1. **Fork und Branch.** Forke das Repository in dein eigenes Konto und lege einen
   neuen Branch mit klarem Namen an, zum Beispiel `fix/login-error` oder
   `feat/dark-mode`.
2. **Commit-Nachrichten.** Kurz, klar und auf den Punkt. Bevorzugt wird der Stil von
   [Conventional Commits](https://www.conventionalcommits.org/).
   - Schlecht: "changed some stuff in the files"
   - Gut: `fix: resolve timeout in the API connection`
3. **PR öffnen.** Beschreibe sauber, was du geändert hast und warum. Verlinke das
   zugehörige Issue, falls es eines gibt. Änderungen kommen nur über einen Pull
   Request nach `main`, und vor dem Merge muss die CodeQL-Prüfung bestehen.
4. **Durchsicht.** Ich sehe deinen Code Zeile für Zeile durch, sobald ich Zeit habe
   (und nicht gerade spiele oder beschäftigt bin). Muss etwas geändert werden,
   hinterlasse ich Feedback. Hab bitte Geduld, hier gibt es kein SLA.

Nochmals danke für deine Mühe und deinen Respekt. Lass uns bauen.
