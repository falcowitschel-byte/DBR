# DBR · Heizungsplanung und Projektprüfung

## [⬇ DBR für Windows herunterladen (ZIP, 64 Bit)](https://github.com/falcowitschel-byte/DBR/releases/latest/download/DBR-Windows-x64.zip)

Mit DBR legst du Gebäude und Räume an, berechnest Heizlasten, planst Heizflächen und Rohrnetze und prüfst vorhandene Projekte. Das Windows-Paket enthält den Projekteditor, den Validator, die Kommandozeile, eine Anleitung und den eigenständigen Heizungsprüfer für den Browser.

### Start in drei Schritten

1. Lade **DBR-Windows-x64.zip** über den Link oben herunter. Du brauchst weder ein GitHub-Konto noch KI oder eine Entwicklungsumgebung.
2. Öffne den Ordner **Downloads**. Klicke mit der rechten Maustaste auf die ZIP-Datei und wähle **Alle extrahieren… → Extrahieren**.
3. Doppelklicke im entpackten Ordner auf **dbr.exe** und wähle **Neues Projekt**. Wenn Windows die Dateiendungen ausblendet, heißt die Anwendung **dbr**.

**Was ist eine .dbr-Datei?** Das ist dein gespeichertes Projekt. Du erstellst es in DBR mit **Speichern unter** und öffnest es später mit **Projekt öffnen**. Du brauchst keine Beispieldatei für den Start.

![Startfenster von DBR mit den Schaltflächen Neues Projekt, Projekt öffnen und DanBasic importieren](bilder/start.png)

**„Die Kataloge fehlen“** kann beim ersten Start erscheinen. Du kannst trotzdem eigene Projekte anlegen und Leistungen von Hand erfassen. Für die kataloggestützte Auswahl und die vollständige Prüfung von DanBasic-Projekten brauchst du eigene lokale Daten. Über **Katalogordner wählen** gibst du den Ordner mit `DB8vdi.db3` und `db8sta.db3` an. Das Paket enthält keine Katalogdatenbanken, DanBasic-Originalprogramme oder Projektdateien. **Beispielprojekt** sucht ein vorhandenes Beispiel auf deinem Rechner.

## Mein erstes Projekt

1. Unter **Projekt und Gebäude** den Projektnamen, das Gebäude und die Auslegungsaußentemperatur eintragen. Prüfe die Temperatur für den Standort selbst.
2. **Raum anlegen** wählen, Maße und Raumtemperatur eingeben. Eine vorhandene Heizlast kannst du vorgeben. Für die Berechnung in DBR wählst du das Verfahren und erfasst die Bauteile.
3. Unter **Heizflächen** die Heizkörper oder Flächenheizungen hinzufügen. Dann unter **Hydraulik** die Anschlüsse und Leitungen prüfen.
4. Mit **Strg+S** als `.dbr` speichern. Mit **Strg+E** einen HTML-Bericht erstellen und bei Bedarf über den Browser als PDF ausgeben.

![Projekteditor mit Gebäudedaten, Heizlastnachweis, Verbund, Kreisen und Netzplanung](bilder/neu.png)

## Funktionen und Prüfregeln

| Aufgabe | Möglichkeiten |
| --- | --- |
| Projekte erstellen | Gebäude, Nutzungseinheiten, Lüftungszonen, Räume, Bauteile und Heizflächen erfassen. Ältere DBR-Projekte als Kopie im Format `dbr.plan/5` speichern. |
| Heizlast berechnen | Überschlag, vereinfachtes und detailliertes Raumverfahren, Heizlastnachweis und Gegenprüfung. Eine manuelle Lastvorgabe hat Vorrang. |
| Heizflächen auslegen | Heizkörper sowie Boden-, Wand- und Deckenheizungen erfassen, Restlast ermitteln und mit lokalen Katalogen passende Heizkörper suchen. |
| Hydraulik planen | Zweirohrnetze, Tichelmann, Maschen, Einrohrringe, Mischkreise, Ventile und Pumpen untersuchen. |
| Betriebsfälle vergleichen | Teillast und Tagesverlauf sowie Verbünde mit mehreren Pumpen, Wärmeerzeugern und Rückschlagklappen berechnen. |
| Projekte prüfen | Eine eigene `ddb8.db3` über **Projekt öffnen** prüfen. Hinweise zu Unterdeckung, Ventilgröße, unerreichbarer Last und Abweichungen je Raum auswerten. |
| Projekte übernehmen | **DanBasic importieren** erstellt einen bearbeitbaren Entwurf. Raumlasten, Maße, Temperaturen, Ventile und Katalogzuordnungen anschließend prüfen. |
| Automatisieren | `dbr-cli.exe --help` listet die Befehle auf. `dbr-cli.exe pruefen "Projekt\ddb8.db3"` startet die fachliche Prüfung. `dbr-cli.exe mcp` startet die optionale MCP-Schnittstelle über die Standardein- und -ausgabe. |

[Ausführliche Anleitung mit Rechenverfahren, Eingabegrenzen und Fehlermeldungen](BEDIENUNG.md)

DBR ist ein unabhängiges Fachprogramm. Die Ergebnisse hängen vom gewählten Modell und den Eingaben ab. Die Summe der Raumlasten entspricht nicht automatisch der Gebäudeheizlast. Ein übereinstimmender Vergleichswert allein belegt keine vollständige Normprüfung. Die fachliche Abnahme der Gesamtanlage steht aus. Projektdateien enthalten Klartext und sollten geschützt gespeichert werden.

## Heizungsprüfer im Browser

[Heizungsprüfer separat herunterladen (ZIP)](https://github.com/falcowitschel-byte/DBR/releases/latest/download/Heizungspruefer.zip) · [Anleitung und zwölf Beispiele](HEIZUNGSPRUEFER.md)

Für eine schnelle Gegenrechnung mit bekannten Raumheizlasten entpackst du das ZIP und öffnest **Heizungspruefer.html**. Die Anwendung läuft offline. Für das Erstellen und Bearbeiten von `.dbr`-Projekten verwendest du die Windows-Anwendung.

## Quellcode und Tests

Die [Windows-Anwendung in Rust](desktop/) und der [Browser-Rechenkern in JavaScript](hydraulik/) sind eigenständige Programme. Die [Release-Seite](https://github.com/falcowitschel-byte/DBR/releases) enthält fertige Downloads. GitHubs automatisch erzeugte Quellcode-Archive enthalten keine EXE-Dateien.

### DBR für Windows bauen

Unter Windows mit Rust (Edition 2024, getestet mit Rust 1.99.1 beim Cross-Build) und passender C/C++-Toolchain im Verzeichnis `desktop` ausführen.

```cmd
cargo build --locked --release
target\release\danbasic8.exe gui
target\release\danbasic8.exe --help
```

Der Cargo-Build erzeugt ein gemeinsames Programm. Die ausgelieferten Varianten verwenden unterschiedliche Windows-Subsysteme für Fenster und Konsole. Für den Kern ohne Oberfläche genügt `cargo build --locked --no-default-features`. Der vollständige Testlauf mit `cargo test --locked --no-default-features` benötigt zusätzliche lokale Vergleichsprojekte, Referenzdaten und Kataloge. Ohne diese Dateien schlagen datenabhängige Tests fehl.

### Heizungsprüfer für den Browser

Browser und Kommandozeile verwenden denselben JavaScript-Rechenkern. Die folgenden Schritte brauchst du nur, wenn du den Quellcode selbst bauen oder testen möchtest.

#### Selbst bauen

Node.js 24 oder neuer und npm verwenden. Python wird nicht benötigt. Unter Windows die Eingabeaufforderung (cmd) nutzen, die PowerShell kennt die Umleitung mit `<` nicht. Im Stammverzeichnis ausführen.

```sh
npm ci --ignore-scripts
npm run build
```

`Heizungspruefer.html` wird dabei neu erzeugt. `node bau_ui.cjs --check` prüft, ob die Datei zum Quellstand passt.

#### Gegenrechnung

```sh
node netz.mjs --alle
node netz.mjs --beispiel rohre
node netz.mjs --eingabe < anlage.json
node netz.mjs --cab < gebaeude.eafb
```

Eigene Netze verwenden `eaf.dbr.rohrnetz/1`. Der CAB-Adapter liest `efd.gebaeude/3` mit Netzplan 1. Raumlasten aus dem Abgleich gelten als Eingaben. Fehlende Rohrwege und Druckquellen müssen separat ermittelt werden. Zur Auswertung Eingabestand, Einheiten, Vergleichsverfahren und Abweichungen protokollieren.

#### Tests

- `npm test` baut die Oberfläche und führt die Modultests aus. Ohne lokale Prüfmittel werden zwei Integrationstests übersprungen.
- Für alle 93 Tests zusätzlich `DBR_BERICHT` auf das private Berichtsverzeichnis und `DBR_WASM` auf das geprüfte HYNET-Modul setzen.
- `UIUX_CHROMIUM=/pfad/zu/chrome npm run test:browser` prüft die Oberfläche einschließlich PDF. Dazu werden Chromium und `pdftotext` benötigt.
- [Quellen und Rechenproben](QUELLEN.md) erläutern die Vergleichsfälle. Ein bestandener Test belegt den jeweiligen Rechenschritt. Die fachliche Abnahme der Gesamtanlage steht aus.
