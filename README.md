# DBR · Heizungsprüfer

## [⬇ Heizungsprüfer herunterladen (ZIP)](https://github.com/falcowitschel-byte/DBR/releases/latest/download/Heizungspruefer.zip)

**Für die Nutzung genügt ein Browser.** Das ZIP enthält eine einzige Datei. Du brauchst weder ein GitHub-Konto noch KI, Node.js oder eine Installation. Nach dem Download funktioniert die Anwendung auch ohne Internet.

Der Heizungsprüfer zeigt, ob Heizkörper und Heizflächen über das Rohrnetz genug Wärme für jeden Raum bekommen. Du kannst zum Beispiel prüfen, was bei einer niedrigeren Vorlauftemperatur passiert und in welchem Raum zuerst Leistung fehlt.

## Herunterladen und starten

1. Klicke oben auf **Heizungsprüfer herunterladen (ZIP)**. Öffne anschließend auf deinem Rechner den Ordner **Downloads**.
2. Entpacke die Datei passend zu deinem Betriebssystem.
   - **Windows** · Klicke mit der rechten Maustaste auf `Heizungspruefer.zip`, wähle **Alle extrahieren…** und dann **Extrahieren**.
   - **macOS** · Entpacke die ZIP-Datei per Doppelklick, falls der Browser das noch nicht erledigt hat.
   - **Linux** · Wähle im Dateimanager **Hier entpacken** oder die entsprechende Entpackfunktion.
3. Öffne die entpackte Datei **`Heizungspruefer.html`** per Doppelklick. Falls ein Textprogramm startet, wähle per Rechtsklick **Öffnen mit** und einen aktuellen Browser mit aktiviertem JavaScript.
4. Das Beispiel **Bad mit RTL und Heizkörper** öffnet sich automatisch. Für den nächsten Start genügt ein Doppelklick auf dieselbe HTML-Datei.

Auf der [Downloadseite mit allen Versionen](https://github.com/falcowitschel-byte/DBR/releases) findest du das Programm unter **Assets → Heizungspruefer.zip**. Die zusätzlichen Archive „Source code“ und „Code → Download ZIP“ enthalten den Quellcode des Projekts.

## In einer Minute ausprobieren

Öffne im Startbeispiel unter **Versorgung** den Reiter **Varianten**. Lass **Abgeglichen**, den Raum **Bad** und **Vorlauf in °C** ausgewählt. Die Tabelle zeigt bereits mehrere Rechnungen. Für eigene Werte gib unter **Prüfwerte** zum Beispiel `35 42 45` ein und klicke auf **Vergleichen**.

| Vorlauf | Nutzwärme im Bad | Im Bad fehlen | Gesamtnetz |
| --- | ---: | ---: | --- |
| 35 °C | 618 W | 389 W | Last fehlt |
| 42 °C | 1.007 W | 0 W | Last fehlt |
| 45 °C | 1.007 W | 0 W | Prüfen |

Bei 42 °C bekommt das Bad genug Wärme. Im zweiten Raum fehlt noch Leistung. Wähle **Wohnen**, um den Unterschied zu sehen. Bei 45 °C ist die Last in beiden Räumen gedeckt, aber es gibt noch Prüfpunkte. Die Werte gelten für dieses Beispiel.

## Eine eigene Anlage eingeben

In der Auswahl findest du zwölf Rechenbeispiele und **Neue Anlage anlegen**. Für eine eigene Rechnung brauchst du die Heizlast jedes Raums aus einer separaten Berechnung oder Aufnahme.

| Eingabe | Was du einträgst |
| --- | --- |
| **System** | Vorlauf, maximal möglichen Vorlauf, Wärmekapazität und Druckquelle mit festem Differenzdruck oder Pumpenkennlinie |
| **Räume** | Raumtemperaturen, Heizlasten und Herkunft der Werte |
| **Rohre** | Leitungsabschnitte, Längen, Innendurchmesser und Widerstände, bei Bedarf eigene Daten für den Rücklauf |
| **Kreise** | Zuordnung zu Räumen und Leitungen, Heizflächen, Lastanteile, Ventile und Betriebsgrenzen |

Du kannst Heizkörper mit Fußboden-, Wand- und Deckenheizungen kombinieren. Für Einrohrringe lassen sich Stationen, Teilströme und Bypässe abbilden. Ein RTL ist ein Rücklauftemperaturbegrenzer. Im Bad-Beispiel arbeitet er zusammen mit einem Heizkörper.

Mit **Zurück** und **Wiederholen** kannst du Änderungen durchgehen. Unter **Varianten → Stand merken** hältst du den aktuellen Zustand für einen Vorher-nachher-Vergleich fest. Speichere die Eingaben zusätzlich als Datei, bevor du das Fenster schließt.

## Ergebnisse und Prüfregeln

- **Abgeglichen** begrenzt regelbare Verbraucher auf die benötigte Leistung, soweit der verfügbare Druck ausreicht. Bei **Offen** öffnen die Abgleichventile. Rücklaufbegrenzer, Ringvorgaben und Durchflussgrenzen bleiben wirksam.
- **Räume** zeigt die gedeckte und fehlende Leistung. Unter **Leitungsweg** und **Heizflächen** kannst du Druckverluste, Massenströme und Temperaturen nachvollziehen. Prüfe bei einer Unterversorgung auch die Hinweise zu Heizfläche, Leitungsweg und Ventilen.
- **Varianten** berechnet für jeden Prüfwert das gesamte Netz neu. Je nach Anlage kannst du Vorlauf, Differenzdruck, Rohrinnendurchmesser oder Ringmassenstrom verändern.
- **Quellen** zeigt Rechengrundlagen und die hinterlegten Belege zur Anlage.

| Meldung | Bedeutung |
| --- | --- |
| **Rechnung offen** | Eine Eingabe fehlt oder ist unplausibel. Korrigiere zuerst das angezeigte Feld. |
| **Einsatzgrenze überschritten** | Mindestens eine Prüfung sperrt die Bewertung. Lies die Meldung am betroffenen Bauteil. |
| **… W fehlen** | Mindestens ein Raum erreicht seine Heizlast nicht. |
| **Last gedeckt, Prüfung offen** | Die Leistung reicht rechnerisch aus. Es bleiben Abweichungen oder offene Prüfpunkte. |
| **Last rechnerisch gedeckt** | Die eingegebene Last wird in diesem Betriebszustand gedeckt. |

### Rechengrundlagen und Grenzen

Die stationäre Rechnung verbindet die Energie- und Druckbilanz des Rohrnetzes mit der Wärmeabgabe der Verbraucher. Sie berücksichtigt unter anderem Rohrreibung nach Darcy-Weisbach und Colebrook-White, Einzelwiderstände sowie bei Einrohrringen Rückmischung und Teilströme.

Für Heizkörper nutzt die Rechnung die logarithmische Übertemperatur und Bezüge zu DIN EN 442-2 und VDI 3805 Blatt 6. Für Flächen nutzt sie eingegebene Leistungsdaten, Kennfelder oder die umgesetzten Sonderfälle nach DIN EN 1264-2 und -5. Die [Quellen und Rechenproben](QUELLEN.md) dokumentieren Vergleichswerte, Abweichungen und Grenzen der einzelnen Verfahren.

**Die Ergebnisse dienen der Gegenrechnung.** Eine vollständige Auslegung nach DIN EN 1264-3 ist nicht enthalten. Flächenleistung und zulässige Oberflächentemperatur müssen belegt werden. Eine mittlere Oberflächentemperatur sagt nichts Sicheres über örtliche Spitzen aus. Reales Regelverhalten und Vorlaufschutz sind gesondert zu prüfen. Das Ergebnis ist keine Freigabe für Montage oder Einstellung.

## Speichern, öffnen und drucken

Die Anwendung rechnet lokal. Projektdateien bleiben auf deinem Rechner. Über **Speichern** wählst du, was du behalten möchtest.

- **Eingabe als JSON** speichert eine Anlage zur Weiterarbeit. Bei unvollständigen Eingaben steht **Entwurf als JSON** zur Verfügung.
- **Prüfbericht als JSON** enthält zusätzlich Rechenwerte, Hinweise und berechnete Varianten. **Datei öffnen** übernimmt die Eingaben für eine neue Rechnung.
- **Tabellen als CSV** exportiert einzelne Tabellen für die Tabellenkalkulation. Über **Drucken** kannst du im Druckdialog auch „Als PDF speichern“ wählen, sofern dein Browser das anbietet.
- **Datei öffnen** liest auch unterstützte CAB-Dateien mit der Endung `.eafb`. Prüfe übernommene Daten auf Vollständigkeit. Es erfolgt keine automatische Rückübertragung an EAF oder CAB.

Herstellerkataloge, Projektdateien und ein DanBasic-Import gehören nicht zum Download.

---

## Für Entwickler

Browser und Kommandozeile verwenden denselben JavaScript-Rechenkern. Die folgenden Schritte brauchst du nur, wenn du den Quellcode selbst bauen oder testen möchtest.

### Selbst bauen

Node.js 24 oder neuer und npm verwenden. Python wird nicht benötigt. Unter Windows die Eingabeaufforderung (cmd) nutzen, die PowerShell kennt die Umleitung mit `<` nicht. Im Stammverzeichnis ausführen.

```sh
npm ci --ignore-scripts
npm run build
```

`Heizungspruefer.html` wird dabei neu erzeugt. `node bau_ui.cjs --check` prüft, ob die Datei zum Quellstand passt.

### Gegenrechnung

```sh
node netz.mjs --alle
node netz.mjs --beispiel rohre
node netz.mjs --eingabe < anlage.json
node netz.mjs --cab < gebaeude.eafb
```

Eigene Netze verwenden `eaf.dbr.rohrnetz/1`. Der CAB-Adapter liest `efd.gebaeude/3` mit Netzplan 1. Raumlasten aus dem Abgleich gelten als Eingaben. Fehlende Rohrwege und Druckquellen müssen separat ermittelt werden. Zur Auswertung Eingabestand, Einheiten, Vergleichsverfahren und Abweichungen protokollieren.

### Tests

- `npm test` baut die Oberfläche und führt die Modultests aus. Ohne lokale Prüfmittel werden zwei Integrationstests übersprungen.
- Für alle 93 Tests zusätzlich `DBR_BERICHT` auf das private Berichtsverzeichnis und `DBR_WASM` auf das geprüfte HYNET-Modul setzen.
- `UIUX_CHROMIUM=/pfad/zu/chrome npm run test:browser` prüft die Oberfläche einschließlich PDF. Dazu werden Chromium und `pdftotext` benötigt.
- [Quellen und Rechenproben](QUELLEN.md) erläutern die Vergleichsfälle. Ein bestandener Test belegt den jeweiligen Rechenschritt. Die fachliche Abnahme der Gesamtanlage steht aus.
