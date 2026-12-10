[← Zurück zur README](./README_DE.md)

# ⚙️ Konfiguration

Die Einstellungen liegen in `settings/settings.json` neben der Programmdatei, die Daten pro Konto in `settings/accounts/<steamID>.json`. Fast alles lässt sich auf der Einstellungsseite der App und auf den Seiten der Funktionen ändern; es gibt keinen Grund, die Dateien von Hand anzufassen. Änderungen auf der Einstellungsseite gelten erst, wenn du Speichern drückst, und laufende Aufgaben übernehmen sie innerhalb weniger Sekunden.

> **Gib den Ordner `settings/` nie weiter.** Er enthält dein Steam-Sitzungstoken, und das reicht, um dein Konto zu benutzen.

| Schlüssel | Standard | Was er bewirkt |
|---|---|---|
| `boostMaxGames` | `32` | Wie viele Spiele der Stunden-Booster gleichzeitig offen hält |
| `boostSync` | `true` | Ausgewählte Spiele auf dieselbe Gesamtspielzeit bringen |
| `fetchAvgWithPrice` | `true` | Den Verkaufsdurchschnitt eines Gegenstands im selben Durchgang wie den Preis abrufen |
| `pauseFarmOnBoost` | `false` | Das Kartenfarmen pausieren, während Stunden-Booster oder Realistischer Modus läuft |
| `bulkSellLimit` | `50` | Sammelverkäufe werden in Pakete dieser Größe geteilt; `0` bietet an, bis Steam es stoppt |
| `priceDropThreshold` | `10` | Prozent unter Steams 24-Stunden-Durchschnitt, ab denen ein Preissturz markiert wird |
| `reconnectPolicy` | `unlimited` | Nach einem Verbindungsabbruch neu verbinden: `unlimited`, `10`, `3` oder `off` |
| `sessionTimeout` | `never` | Alle Sitzungen nach so vielen Minuten Leerlauf schließen; laufende Aufgaben zählen nicht als Leerlauf |
| `theme` | `auto` | Farbschema: `auto`, `dark` (VantaBlack), `white` (VantaWhite) |
| `uiScale` | `100` | Oberflächenskalierung in Prozent: `80`, `90`, `100`, `110`, `125`, `150` |
| `language` | `en` | Sprache der Oberfläche: `tr`, `en`, `de`, `es`, `zh`, `ru` |

Zwei Dinge auf der Einstellungsseite sind keine Schlüssel in dieser Datei. **Fensterform** (Allgemein) ändert die Fenstergröße, sobald du ein Seitenverhältnis wählst, ohne Speichern; die entstandene Größe steht in `settings/window.json`. **Profildetails** (rechte Spalte) zeigt nur, was Steam über das Konto sagt.

Die [Einstellungsreferenz](./TUTORIAL_DE.md#️-einstellungsreferenz) behandelt die Schlüssel, die man kennen sollte; der Rest sind die übrigen Bedienelemente der Einstellungsseite.
