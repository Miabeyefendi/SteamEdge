[← Zurück zur README](./README_DE.md)

# 🧭 Roadmap

- [x] Steam-Chat: Freundesliste, Unterhaltungen und Senden, in der App
- [x] Russische Oberfläche, passend zur Dokumentation
- [x] Realistischer Modus nach der Designvorgabe neu gebaut
- [x] Marktwarteschlange pro Gegenstand, Preis und Durchschnitt zusammen abgerufen
- [x] Jeder Text zur Laufzeit übersetzt, mit Pluralformen in allen Sprachen (1.3.0)
- [x] Farbschemata, Anmeldebildschirm inklusive (1.3.0)
- [x] Electron 41 (1.3.2)
- [x] Englisch als Standard, übrige Oberflächentexte übersetzt (1.3.3)
- [x] Die gesamte Codebasis auf Englisch: Bezeichner, Kommentare, IDs, IPC-Kanäle, Einstellungsschlüssel und Dateinamen (1.4.0)
- [x] Ein flexibles Layout für kleine Bildschirme und ein Fenster, das sich seinen Platz merkt (1.4.9)
- [x] Module, ein leichter Modus und ein Layout für jedes Fenster (1.5.1 und 1.5.2)
- [x] Laufende Aufgaben machen nach einem Neustart dort weiter, wo sie aufgehört haben (1.5.3)
- [x] Oberflächenskalierung, lesbarer Text und Tastaturbedienung (1.5.4)
- [x] Befehlspalette, Tastenkürzel und ein Suchfeld in den Einstellungen (1.5.5)
- [x] Schwierigkeit im Realistischen Modus aus echten Spielzeiten (1.5.6)
- [x] Weniger Grafikspeicher, kein ständiges Neuzeichnen im Leerlauf und ein kleinerer Download (1.5.7)
- [x] Ein Modus mit wenig Speicherbedarf für schwache Rechner (1.5.8)
- [x] Ein leichter Timer statt endloser Animationen (1.5.9)
- [x] Konten und Aufgaben (1.6.0): Der erste Klick auf ein Konto wechselt dorthin, was auf jedem Konto läuft oder fertig ist, steht in der oberen Leiste und in der Kontoliste, Starten und Stoppen folgen auf jeder Seite dem Zustand ihrer Aufgabe, der Realistische Modus schaltet die Errungenschaften von der häufigsten bis zur seltensten frei, und der schnelle Modus farmt Spiele jenseits der Schwelle weiter, während die anderen hochgezogen werden
- [x] Der Realistische Modus spielt die Spiele der Warteschlange gleichzeitig, je fünf auf einmal (1.7.4 und 1.7.6)
- [x] Die Verbindung kommt nach einem Abbruch von selbst zurück, mit Verbindungsverlauf (1.7.8 und 1.8.0)
- [x] Ein Setup neben der portablen Kopie und ein Jetzt aktualisieren, das eine neue Version lädt, prüft und installiert (3.0.0 bis 4.3.2)
- [x] Zwei Farbschemata, VantaBlack und VantaWhite, aus Vantagraph (4.3.4)
- [x] Ein Ereignisprotokoll, `logs/events.log`, das zeigt, was an Steam ging und was zurückkam (4.3.3 und 4.3.5)
- [x] Die Kartenliste von Konten mit eigener Profiladresse wird wieder gelesen (4.4.0)
- [x] Profildetails des Kontos in den Einstellungen (4.4.3)
- [x] Ein Fenster für jeden Bildschirm: Formen von 16:9 bis 9:16, ein Layout für schmale Fenster, eine größere Seite auf 4K (5.0.0)
- [ ] Ein kleinerer Download
- [ ] Noch weniger Last für Grafikkarte und Grafikspeicher
- [ ] Noch weniger Arbeitsspeicher (RAM)
- [ ] Die übrigen Seiten nach der Designvorgabe neu bauen, eine Version nach der anderen
- [ ] **Linux und macOS - Hilfe gesucht.** Ich kann beides nicht testen. Wenn Leute mit diesen Systemen anbieten, Builds zu testen, baue ich sie; ohne Tester lasse ich es.
- Veröffentlicht: SteamEdge Rust (V1), eine zweite Version derselben App, gebaut mit Rust und Tauri auf dem WebView2, das mit Windows kommt. Gleiches Aussehen, gleiche Einstellungen, gleiche Funktionen; sie liegt in `rust/` und liest die Einstellungen der Electron-Version. Die Electron-Version (V5) bleibt das Hauptprogramm, die Releases enthalten beide. Zuerst zählt die Downloadgröße, dann der Grafikspeicher, dann der RAM.

Nichts davon ist ein Versprechen. Dies ist ein persönliches Projekt, und die Liste verschiebt sich mit meinen Prioritäten.
