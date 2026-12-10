[← Zurück zur README](./README_DE.md)

# Sicherheitsrichtlinien

[English](../../SECURITY.md) · [Türkçe](../../SECURITY.md#part-b---türkçe) · **Deutsch** · [Español](./SECURITY_ES.md) · [简体中文](./SECURITY_ZH.md) · [Русский](./SECURITY_RU.md)

> Dies ist eine Übersetzung zur Erleichterung. **Maßgeblich ist die englische
> Fassung** in [SECURITY.md](../../SECURITY.md). Weichen beide voneinander ab, gilt
> die englische.

Maintainer: **Mustafa Ihsan Albayrak (@miabeyefendi)** - https://github.com/Miabeyefendi

> **Wichtiger Hinweis.** Dieses Projekt ist kein kommerziell unterstütztes Produkt. Es
> hat kein Bereitschaftsteam rund um die Uhr, kein Service-Level-Agreement (SLA) und
> keinen bezahlten Support. Es ist ein unabhängiges Open-Source-Projekt auf
> Hobbyniveau. Richte deine Erwartungen bitte danach aus.

---

### 1. Geltungsbereich und rechtliche Grundlage

Viele dieser Projekte sind Automatisierungswerkzeuge, Scraper, Browsererweiterungen
oder Hilfsprogramme, die mit Plattformen Dritter interagieren (zum Beispiel Instagram,
Letterboxd, Steam, Discord, GitHub und ähnliche). Deshalb gilt:

- **Du bist für deine Nutzung selbst verantwortlich.** Jeder Datenverlust,
  Hardwarefehler, jede Kontoeinschränkung, IP-Sperre oder rechtliche Folge aus dem
  Betrieb dieser Software liegt allein in deiner Verantwortung als Betreiber und
  Endnutzer.
- **Der Code ist ein neutrales Werkzeug.** Quellcode zu veröffentlichen, ist Ausdruck
  einer Programmiertechnik für Lernzwecke und private Nutzung. Es ist keine Anleitung,
  Gesetze oder die Nutzungsbedingungen einer Plattform zu brechen.
- **Keine Verbindung.** Die Plattformen Dritter, die ein Projekt nennt oder anspricht,
  stehen in keiner Verbindung oder Partnerschaft mit dem Maintainer und unterstützen
  ihn nicht. Alle Marken gehören ihren jeweiligen Inhabern und werden nur zur
  Bezeichnung und für die Interoperabilität genannt.
- **Gewährleistung und Haftung** regelt die Datei [LICENSE](../../LICENSE) (AGPL-3.0
  samt ergänzendem Haftungsausschluss). Die Software wird "wie besehen" ohne
  Gewährleistung bereitgestellt, und die Haftung des Maintainers ist im gesetzlich
  größtmöglichen Umfang ausgeschlossen.

Diese Richtlinien begründen keine neue Gewährleistung, Supportpflicht oder Haftung, die
über die LICENSE hinausgeht.

### 2. Unterstützte Versionen

Dies ist ein Hobbyprojekt, daher gibt es keine Rückportierungen. Sicherheitskorrekturen
kommen nur in den neuesten Code des Standardbranches.

| Version / Branch | Status | Anmerkung |
| :-- | :-- | :-- |
| `main` (neuestes Release) | Unterstützt | Kritische Probleme werden nur im aktiven Branch behoben. |
| `beta` / `dev` | Experimentell | In aktiver Entwicklung, keine Sicherheitsgarantie. |
| Ältere Tags / frühere Releases | Nicht unterstützt | Lücken in alten Versionen werden nicht behoben, bitte aktualisieren. |

### 3. Bedrohungsmodell: Was als Schwachstelle zählt

Damit weder du noch ich Zeit verschwenden, hier was ein Sicherheitsproblem ist und was
nicht.

**Im Geltungsbereich (bitte melden):**
- Die Software gibt deine API-Schlüssel, Passwörter, Token oder Sitzungscookies an
  Dritte weiter.
- Eine echte Lücke für Codeausführung aus der Ferne (RCE), Injection oder
  Cross-Site-Scripting (XSS) oder irgendeine Hintertür.
- Eine Lücke, die Zugriff auf die eigenen Server oder Konten des Maintainers gibt.
- Eine Abhängigkeit mit bekannter Schwachstelle, die in diesem Code tatsächlich
  ausnutzbar ist.

**Außerhalb des Geltungsbereichs (bitte NICHT als Sicherheitsproblem melden):**
- "Ich habe den Bot 24 Stunden am Stück laufen lassen, und mein Konto wurde gesperrt."
  Das ist eine Folge der Nutzung, keine Schwachstelle.
- Das Werkzeug funktioniert nicht mehr, weil eine Website ihre Oberfläche oder API
  geändert hat.
- Der Quellcode ist lesbar oder lässt sich zurückentwickeln. Er ist absichtlich offen,
  Lesbarkeit ist zu erwarten.
- Theoretische Funde eines automatischen Scanners ohne nachgewiesene praktische
  Auswirkung in dieser Codebasis.

### 4. Wie du eine Schwachstelle meldest

Für alles im Geltungsbereich gibt es genau einen richtigen Weg.

**Öffne für eine Sicherheitsmeldung KEIN öffentliches Issue, keine Diskussion und keinen
Pull Request.** Eine öffentliche Offenlegung gefährdet alle Nutzer, bevor es eine
Korrektur gibt.

Stattdessen:

1. **Kontaktiere mich vertraulich und direkt** über die Kontaktdaten in meinem
   GitHub-Profil oder per Direktnachricht an **@miabeyefendi** auf den dort verlinkten
   Konten (zum Beispiel Discord oder X/Twitter).
2. Beginne deine Nachricht mit **`[SECURITY VULNERABILITY]`**, auf Wunsch gefolgt vom
   Namen des Repositorys, damit sie sich leicht von Spam trennen lässt.
3. Füge Folgendes bei, damit sich das Problem nachstellen lässt:
   - die betroffene Datei und Zeile(n);
   - klare Schritt-für-Schritt-Anweisungen zum Nachstellen (Proof of Concept);
   - die realistische Auswirkung (zum Beispiel: "damit kann ein Angreifer Token von
     Nutzern stehlen");
   - deine Umgebung (Betriebssystem, Version der Laufzeit, Browser usw.).

### 5. Koordinierte Offenlegung und Nennung

- **Kein Bug-Bounty.** Dies ist keine Firma, erwarte also bitte keine Geldprämie.
- **Ehre, wem Ehre gebührt.** Sobald eine Meldung bestätigt und eine Korrektur
  veröffentlicht ist, wirst du in den Versionshinweisen und der README namentlich
  genannt, es sei denn, du möchtest anonym bleiben. Das respektiere ich.
- **Hab bitte Geduld.** Das Problem vertraulich zu halten, bis eine Korrektur erscheint,
  ist die Grundlage koordinierter Offenlegung in gutem Glauben. Gib mir angemessene Zeit
  zum Antworten und Beheben, bevor du es öffentlich erwähnst.

### 6. Schutz für Forschung in gutem Glauben

Wenn du in gutem Glauben nach diesen Richtlinien eine Schwachstelle suchst und meldest,
ohne die Privatsphäre von Nutzern zu verletzen, ohne Daten zu zerstören, ohne den Dienst
für andere zu beeinträchtigen und ohne auf mehr Daten zuzugreifen, als zum Nachweis nötig
ist, werde ich wegen dieser Forschung nicht gegen dich vorgehen und kein Vorgehen gegen
dich unterstützen, soweit es in meiner Macht liegt. Dieser Schutz erlaubt keine Tests
gegen Plattformen Dritter oder gegen Systeme, die dir nicht gehören oder für die du keine
Testerlaubnis hast.
