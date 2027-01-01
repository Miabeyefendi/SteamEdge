[← Zurück zur README](./README_DE.md)

# 🔐 Sicherheit und deine Steam-Anmeldung

> [!WARNING]
> **SteamEdge kann in deinem Steam-Konto handeln: Karten farmen, Stunden sammeln, Errungenschaften freischalten und Gegenstände auf dem Markt anbieten. Hier steht genau, was es mit deiner Anmeldung macht, wo es sie aufbewahrt und was es über das Netz sendet, damit du entscheiden kannst, ob du es nutzen möchtest.**

| Was | Was damit geschieht |
|---|---|
| **Passwort** | Wird auf dem Anmeldebildschirm eingegeben und über HTTPS direkt an Steams eigenen Anmeldedienst übergeben. Es bleibt nur für diesen Aufruf im Arbeitsspeicher. Es wird **nie auf die Festplatte geschrieben** und nie protokolliert. |
| **Steam-Guard-Codes** | Werden einmal an Steam gesendet und verworfen. Nicht gespeichert. Die App besitzt keines deiner Authenticator-Geheimnisse (die alte maFile-Funktion wurde in 1.1.9 entfernt) und kann deshalb keine mobilen Bestätigungen für dich erteilen. |
| **Sitzungstoken** | Nach der Anmeldung gibt Steam der App ein Refresh-Token, damit sie nicht erneut fragt. Es ist nicht dein Passwort. Es liegt in `settings/session.json` und `settings/accounts.json` neben der exe. **Standardmäßig im Klartext.** Schalte *Einstellungen > Datenschutz & Sicherheit > Anmelde-Token verschlüsseln* ein, um es mit Windows DPAPI zu versiegeln, sodass nur dein Windows-Benutzer auf diesem PC es lesen kann. Web-Cookies liegen nur im Arbeitsspeicher. |
| **Cookie-Anmeldung (Ausweichweg)** | Wenn du statt der normalen Anmeldung die Cookie-Anmeldung nutzt, bewahrt `settings/web-session.json` diese Cookies im Klartext auf, bis du dich abmeldest. |
| **Profildetails** | Dein Steam-Name, Avatar, Level und was *Einstellungen > Profildetails* zeigt (Land sowie echter Name und Ort, falls dein Profil sie enthält) werden von Steam gelesen und im Klartext in `settings/accounts/<steamID>.json` gespeichert, damit die Karte beim nächsten Start gefüllt ist. Sie werden nirgendwohin gesendet und gehören nicht zum Export der Einstellungen. |
| **Protokolldateien** | `logs/` enthält Ereignisse (`steamedge.log`), eine Zeile pro Änderung, etwa die gesendete Sichtbarkeit oder eine gespeicherte Einstellung (`events.log`), Abbrüche und Rückkehr der Steam-Verbindung (`connection.log`) und unerwartete Fehler (`crash.log`), nie Passwörter, Token oder Cookies. |
| **Exporte** | Der Export der Einstellungen lässt Token, Proxy-Adressen (samt Passwörtern) und die Familien-PIN weg. |

**Was über das Netz geht**

- **Steam selbst**: dieselben Verbindungen, die der Steam-Client herstellt (Anmeldung, Chat, Status "spielt gerade"), über die Bibliotheken `steam-user` und `steam-session`.
- **`steamcommunity.com`**: Inventar-, Markt-, Angebots- und Errungenschaftsseiten, mit deiner Sitzung.
- **`api.steampowered.com`**: Anmelde- und Sitzungsaufrufe.
- **`*.steamstatic.com`**: Spielbilder und Steams eigenes Skript für die Marktgebühr (es läuft in einem verborgenen, abgeschotteten Fenster ohne Node-Zugriff).
- **`api.github.com`**: einmal beim Start und wenn du die Update-Schaltfläche drückst, um die öffentliche Liste der Releases zu lesen. Dabei wird nichts über dich gesendet. Erst wenn du "Jetzt aktualisieren" drückst, lädt die App die neue Version aus dem GitHub-Release dieses Projekts (`github.com` und GitHubs eigene Download-Server), vergleicht ihren SHA-256 mit dem Wert, den GitHub angibt, und installiert sie; eine Datei, die nicht übereinstimmt, wird gelöscht und nie ausgeführt.
- **Dein eigener Proxy**, nur wenn du einen pro Konto oder für die Anmeldung einträgst.
- Sonst nichts. **Kein Server von mir, keine Analyse, keine Telemetrie, keine Absturzberichte, keine Werbung.** Die Schriften sind enthalten, also auch keine Schriftserver.

**Verkaufen**: Angebote gehen so an den Steam-Markt, wie es die Website macht. Mit aktivem mobilem Authenticator wartet jedes Angebot auf deine Bestätigung in der Steam-App, und SteamEdge kann diese Bestätigung nicht geben. Die App hält Abstand zwischen ihren Anfragen (mindestens 1,5 Sekunden) und sendet denselben Gegenstand nie zweimal.

**Wie das App-Fenster abgesichert ist**: Es kann nur eigene Dateien laden, keine Webseiten öffnen, und der Node-Zugriff darin ist aus (Kontextisolierung und eine Content Security Policy).

**Wie du das alles selbst prüfst**: Der Code ist offen (AGPL-3.0), jede Änderung wird von CodeQL untersucht, der SHA-256 jeder Release-Datei ist veröffentlicht, und du kannst die App mit `cargo build --release -p steamedge` selbst bauen.

**Schütze dich**
- Gib deinen Ordner `settings/` nie weiter (Zip-Dateien, Screenshots, Support-Anfragen). Er kann dein Token enthalten.
- Schalte die Token-Verschlüsselung ein (siehe oben) und nutze *Abmelden*, wenn du die App auf einem PC nicht mehr verwendest.
- Um alle gespeicherten Sitzungen zu beenden, nutze in den Steam-Guard-Einstellungen Steams eigene Funktion zum *Abmelden aller anderen Geräte*.

**Ehrliche Grenzen**: Dies ist das persönliche Projekt einer einzelnen Person, es stammt nicht von Valve und steht in keiner Verbindung dazu, und das Automatisieren eines Kontos kann gegen Steams Regeln verstoßen. Nutzung auf eigenes Risiko.

## 🛡️ Sicherheit

Eine Schwachstelle gefunden? Öffne kein öffentliches Issue. Folge dem vertraulichen
Ablauf in den [Sicherheitsrichtlinien](./SECURITY_DE.md).
