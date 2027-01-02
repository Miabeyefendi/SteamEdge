[← Zurück zur README](./README_DE.md)

# ❓ Häufige Fragen

<details>
<summary><b>Muss der Steam-Client laufen?</b></summary>

Nein. SteamEdge spricht direkt Steams eigenes Netzwerkprotokoll. Der Client wird nie gestartet, und ob er offen ist, ändert nichts.

</details>

<details>
<summary><b>Kann mein Konto dafür gesperrt werden?</b></summary>

Spiele im Leerlauf laufen zu lassen und Errungenschaften über das Protokoll freizuschalten, machen sehr viele Werkzeuge, und Valve hat sich dazu nie öffentlich festgelegt. Das heißt nicht, dass es sicher ist. Du nutzt es auf eigenes Risiko. Lies den Haftungsausschluss in der [README](./README_DE.md#haftungsausschluss), bevor du dich entscheidest.

</details>

<details>
<summary><b>Warum werden Preise nicht in meine Währung umgerechnet?</b></summary>

Sie sind es schon. Die Preise kommen von Steam in der Währung deines Guthabens und werden genau so angezeigt, wie sie ankommen. Eine Umrechnung hieße, einen Wechselkurs zu erfinden, und eine erfundene Zahl ist schlechter als keine.

</details>

<details>
<summary><b>Eine Errungenschaft lässt sich nicht freischalten. Warum?</b></summary>

Manche Errungenschaften schreibt der Spielserver, nicht der Client, und Steam lässt sie von keinem Client setzen. SteamEdge erkennt sie am Schema und überspringt sie, statt immer wieder zu scheitern. Einige wenige Spiele führen über dieses Protokoll gar keine Statistiken; dann siehst du `0 / N` und kannst nichts daran ändern.

</details>

<details>
<summary><b>Nach einem Update funktioniert es nicht mehr. Was nun?</b></summary>

**Jetzt aktualisieren** behält `settings/`, `cache/` und `logs/` und ersetzt den Rest, mehr ist nicht nötig. Wenn du von Hand aktualisiert hast, stelle sicher, dass die neue Version in einen leeren, neuen Ordner entpackt und nur `settings/` hineinkopiert wurde; Entpacken über den alten Ordner mischt Dateien aus zwei Versionen, und die App sagt dir das beim Start. Sieh danach im [Abschnitt zur Fehlerbehebung](./TUTORIAL_DE.md#-fehlerbehebung) der Anleitung und in den Protokollen im Ordner `logs/` nach (stelle vorher Einstellungen > Erweitert & Daten > Protokolldatei auf Ausführlich). Geht es dann noch immer nicht, öffne eine Fehlermeldung und hänge diese Protokolle an.

</details>

<details>
<summary><b>Wie bekomme ich eine Korrektur, die im selben 5.0.0-Release erschienen ist?</b></summary>

Korrekturen an 5.0.0 erscheinen im selben 5.0.0-Release, ohne neue Versionsnummer, deshalb bietet **Jetzt aktualisieren** sie nicht an. Die Versionshinweise führen sie als Update 1, Update 2 und so weiter auf. Um eine zu bekommen, lade die Dateien erneut von der [Release-Seite](https://github.com/Miabeyefendi/SteamEdge/releases/tag/5.0.0) herunter: Führe das Setup über der installierten Kopie aus, oder entpacke das portable Archiv in einen leeren, neuen Ordner und kopiere `settings/` hinein.

</details>

<details>
<summary><b>Kann ich es auf einem hochkant stehenden Monitor oder einem kleinen Nebenbildschirm nutzen?</b></summary>

Ja. Wähle unter Einstellungen > Allgemein > Fensterform ein Seitenverhältnis: 3:4 für einen hochkant stehenden Monitor, 9:16 für einen Bildschirm in Handygröße. In einem schmalen Fenster stapeln sich die Seiten, und der Text behält bis 640 Pixel Breite seine echte Größe; darunter wird die ganze Seite skaliert.

</details>
