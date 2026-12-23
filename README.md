# EFD · DBR-Validator

Eigenständiger Heizungsprüfer für Vergleichsrechnungen bei der Entwicklung von EAF und CAB. Die Anwendung läuft nach dem Bau als lokale HTML-Datei. Oberfläche und Kommandozeile verwenden denselben JavaScript-Rechenkern.

## Start

Ohne Installation: Auf GitHub „Code“ und „Download ZIP“ wählen, das ZIP entpacken und `Heizungspruefer.html` im Browser öffnen. Die Anwendung rechnet lokal und braucht kein Internet. Für den Einstieg das Beispiel „Bad mit RTL und Heizkörper“ auswählen.

## Selbst bauen

Node.js 24 oder neuer und npm verwenden. Python wird nicht benötigt. Unter Windows die Eingabeaufforderung (cmd) nutzen, die PowerShell kennt die Umleitung mit `<` nicht. Im Stammverzeichnis ausführen:

```sh
npm ci --ignore-scripts
npm run build
```

`Heizungspruefer.html` wird dabei neu erzeugt. `node bau_ui.cjs --check` prüft, ob die Datei zum Quellstand passt.

## Gegenrechnung

```sh
node netz.mjs --alle
node netz.mjs --beispiel rohre
node netz.mjs --eingabe < anlage.json
node netz.mjs --cab < gebaeude.eafb
```

Eigene Netze verwenden `eaf.dbr.rohrnetz/1`. Der CAB-Adapter liest `efd.gebaeude/3` mit Netzplan 1. Raumlasten aus dem Abgleich gelten als Eingaben. Fehlende Rohrwege und Druckquellen müssen separat ermittelt werden. Zur Auswertung Eingabestand, Einheiten, Vergleichsverfahren und Abweichungen protokollieren.

## Tests

- `npm test` baut die Oberfläche und führt die Modultests aus. Ohne lokale Prüfmittel werden zwei Integrationstests übersprungen.
- Für alle 93 Tests zusätzlich `DBR_BERICHT` auf das private Berichtsverzeichnis und `DBR_WASM` auf das geprüfte HYNET-Modul setzen.
- `UIUX_CHROMIUM=/pfad/zu/chrome npm run test:browser` prüft die Oberfläche einschließlich PDF. Dazu werden Chromium und `pdftotext` benötigt.
- [Quellen und Rechenproben](QUELLEN.md) erläutern die Vergleichsfälle. Ein bestandener Test belegt den jeweiligen Rechenschritt. Die fachliche Abnahme der Gesamtanlage steht aus.

## Umfang

Diese Ausgabe enthält den Heizungsprüfer, eigene Rechenbeispiele und Tests. Rust-Desktopprogramm, DanBasic-Import, Herstellerkataloge, Projektdateien und interne Prüfläufe bleiben beim lokalen Prüfplatz. Für den Browserbau dienen Systemschriften und ein eigenes Heizkörpersymbol. Keine automatische Übernahme von Ergebnissen in EAF oder CAB.
