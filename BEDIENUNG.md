# DBR für Windows · Bedienung

Entpacke das gesamte Windows-ZIP und starte **dbr.exe**. Klicke auf **Neues Projekt**. Für eigene Projekte kannst du die Meldung über fehlende Kataloge zunächst stehen lassen. Die Schaltfläche „Beispielprojekt“ setzt lokal vorhandene Beispieldaten voraus. Für die manuelle Planung kannst du Heizflächen selbst erfassen.

## Eigene Projekte mit dbr.exe

DBR neu starten. „Projekt öffnen“ lädt auch ältere .dbr-Dateien. Die neue Fassung speichert im Format `dbr.plan/5`. Für alte Dateien zuerst „Speichern unter“ wählen, damit die erste Fassung lesbar bleibt. Projekte enthalten Klartext und gehören in einen geschützten Ordner.

### Projekt anlegen

1. „Neues Projekt“ wählen, Gebäude benennen und die Auslegungsaußentemperatur für den Standort eintragen. Adresse und PLZ ändern die Temperatur nicht automatisch.
2. „Raum anlegen“ wählen. Geschoss, Nummer, Name, Innenmaße, Raumtemperatur und Luftwechsel prüfen. Dezimalstellen mit Komma eingeben. Eine vorhandene Heizlast lässt sich mit „Heizlast vorgeben“ übernehmen. Sie hat Vorrang vor den Berechnungen.
3. Unter „Verfahren“ das Raumverfahren wählen. Unter „Bauteile“ die Nettoflächen eintragen. Fenster und Türen von der Wand abziehen und separat anlegen. U-Werte und Wärmebrücken je Bauteil prüfen. Eingaben für die Berechnung aktivieren.
4. Unter „Heizflächen“ vorhandene Heizkörper, Boden-, Wand- oder Deckenheizungen mit der tatsächlichen Leistung je Stück erfassen. Manuelle Leistungen nach Temperaturänderungen selbst anpassen.
5. „Auswahl“ zeigt für die verbleibende Last den kleinsten ausreichenden Leistungswert im lokalen Katalog mit gelisteter Baulänge. Vorlauf, Rücklauf, maximale Maße, Anzahl, Zuschlag und optional Typ oder Kennung vorgeben. „Heizkörper übernehmen“ fügt die Auswahl hinzu. Zum Neuauslegen die alte Position unter „Heizflächen“ entfernen. Anschluss, Mindeststrom und Lieferbarkeit prüfen.
6. Unter „Hydraulik“ jeden Zweig ergänzen. Strg+S speichert das Projekt. Strg+E schreibt einen neuen HTML-Bericht. Im Browser öffnen und bei Bedarf als PDF drucken.

### Heizlast und Lüftungszonen

| Verfahren | Eingaben und Grenzen |
|---|---|
| Überschlag | Nettoflächen, U-Werte, Nachbartemperaturen und Luftwechsel. Ohne Zuschläge. |
| Vereinfacht | Raumverfahren für geeignete Bestandsfälle nach DIN EN 12831-1:2017-09, Abschnitt 7. Außenmaße und angrenzenden Bereich wählen. Bei vertikalen opaken Außenwänden mit Innenmaß das entsprechende Feld aktivieren. Zuschläge und Aufheizung prüfen. |
| Detailliert | Raumbilanz nach Abschnitt 6 mit vorgegebenen wirksamen Temperatur- und U-Korrekturfaktoren. Bei Erdreich die Bodenplattenmaße und Tiefe prüfen. Bauteile innerhalb des Gebäudes kennzeichnen. Raum- und Zonenluftströme sowie Wiederaufheizung prüfen. |

Für die Gebäuderechnung alle Räume auf „Detailliert“ stellen und die manuelle Vorgabe ausschalten. Unter „Verfahren“ je Raum die Nummer der Lüftungszone ab 1, Hüllfläche und gegebenenfalls Auslegungsvolumenstrom der Außenluftdurchlässe (ALD) eintragen. Aufheizleistung für die Gebäudespitze nur bei gleichzeitiger Aufheizung anhaken. Unter „Projekt und Gebäude“ je Zone die spezifische Luftdurchlässigkeit bei 50 Pa, den Volumenstromfaktor, den ALD-Volumenstrom bei 50 Pa und die Fassadenzahl prüfen. Zone 0 verwendet einen vorgegebenen Hüllstrom nur für den Raum.

### Heizlastnachweis

Unter „Projekt und Gebäude“ den Abschnitt „Heizlastnachweis“ aufklappen. Die Gebäudedaten ausfüllen und die Temperaturberechnung aktivieren. DBR rechnet mit den eingegebenen Klimadaten. Die Postleitzahl allein liefert keine Klimareferenz. Höhenkorrektur ab 200 m Differenz, Zeitkonstante mit 0 h für die Rechnung ohne optionalen Zuschlag. Die Herkunft der Eingaben bei Klima, Bauteilen, Luftdichtheit und Aufheizung festhalten.

Jeden Raum einer Nutzungseinheit und einer Lüftungszone zuordnen. Bei „Bauteile“ die Art der angrenzenden Fläche wählen. Bei beheizten Nachbarräumen die andere Seite ebenfalls prüfen. DBR unterscheidet Wärmeverluste innerhalb einer Einheit, zwischen Einheiten und nach außen. DBR erkennt ausgelassene Bauteile, falsche Nutzungsannahmen oder doppelt erfasste Flächen nicht sicher.

Bei der Bodenplatte die maßgebende Grundfläche und den exponierten Umfang für B′ = 2 A/P eintragen. Das vereinfachte Erdreichverfahren setzt typische Bodeneigenschaften voraus. Anwendungsbereich nach DIN/TS 12831-1, Abschnitt 4.3 prüfen. Die Plattentiefe reicht bis 5 m, B′ von 2 bis 50 m. Konstruktiver U-Wert höchstens 4 W/(m²·K) für Bodenplatten und 3 W/(m²·K) für Kellerwände. Den Grundwassereinfluss bei höchstens 1 m Abstand auswählen.

„Bericht“ enthält V/G1, die Zuordnung und Ergebnisse der Einheiten N1/N2, G2, Z1–Z3 und die Raumblätter R in eigener Darstellung. DBR prüft Eingaben auf Vollständigkeit. Bei offenen Prüfpunkten bleibt der Nachweis ein Entwurf. Die Rechenblätter beziehen sich auf das Standardverfahren der DIN EN 12831-1:2017-09 und DIN/TS 12831-1:2020-04 für die abgebildeten Fälle. Maßgebliche Ausgabe, vereinbarte Randbedingungen und fachliche Richtigkeit objektbezogen prüfen. Keine automatische Fachfreigabe.

### Gegenprüfung der Heizlast

Unter „Heizlastnachweis“ das Aufmaß aus einem unabhängigen Plan eintragen. Raumanzahl, beheizte Fläche, Luftvolumen und Hüllfläche der Lüftungszonen werden mit den Eingaben verglichen. Die Rundungsgrenze ist eine Programmkontrolle. Zuordnungen, nicht modellierte Flächen und externe Nachbareinheiten am Plan nachprüfen. Eindeutige Bauteilnamen verwenden. Gegenflächen werden einmal nach Einheit, Temperatur, Fläche und U-Wert zugeordnet. Bei mehreren passenden Flächen ist die räumliche Zuordnung von Hand zu prüfen. Die Herkunft von Überströmluft in der Raumnotiz belegen.

Optional die Zeitkonstante aus dem Bruttovolumen, der volumenspezifischen Wärmespeicherkapazität sowie den dokumentierten Transmissions- und Lüftungskoeffizienten ermitteln. Die Koeffizienten sind für die Abschätzung nach DIN/TS 12831-1 Abschnitt 4.6 vorzugeben. Die Zeitkonstante wirkt nur bei aktivierter Klimaberechnung. Nach dem Ausschalten den manuellen Wert prüfen. Die Wärmespeicherung der Betriebsrechnung wird getrennt je Raum eingegeben.

Die Gegenprüfung ergänzt die Rechenblätter. DBR kann auch bei offenen Nachweisen prüfbare Einzelblätter zeigen. Der Status steht auf V/G1. Für ein reales Gebäude sind der Geltungsbereich der [DIN EN 12831-1](https://www.dinmedia.de/de/norm/din-en-12831-1/261292587) und [DIN/TS 12831-1](https://www.dinmedia.de/de/vornorm/din-ts-12831-1/316645651), der Planstand, tatsächliche Standortwerte, Wärmebrücken, Luftdichtheit, Betriebsweise und alle Sonderfälle fachlich zu prüfen. Der Bericht erteilt keine Freigabe.

### Verbund mit frei verbundenen Einrohrleitungen

Unter „Projekt und Gebäude“ aktiviert „Verbund“ eine eigene Netzrechnung. Das freie Zweirohrnetz und die einfachen Heizkreise bleiben gespeichert und sind währenddessen inaktiv.

1. Jeden Raum mit eindeutiger Nummer, Auslegungslast, Fläche und einem Heizkörper anlegen. Leistung, Vor- und Rücklauf müssen denselben Referenzzustand beschreiben. Unter „Hydraulik“ Heizkörperexponent und wirksame Speicherkapazität je Quadratmeter einstellen.
2. Unter „Projekt und Gebäude“ alle Abschnitte mit Anfangs- und Endknoten eintragen. Rückwege schließen, Knoten 0 einbeziehen. Jede Leitung muss in mindestens einer Masche liegen. Bis zu 96 Leitungen, 64 Knoten (0–63) und 64 unabhängige Maschen. Querverbindungen, parallele Wege und Pumpen in Reihe sind möglich. Eine negative Flussrate bedeutet Strömung entgegen dem Pfeil.
3. Je Abschnitt Länge, Innendurchmesser, Rauheit, Einzelwiderstände und gegebenenfalls zusätzliche Armatur erfassen. Zusatz-kv 0 bedeutet keine Armatur. Das Wasservolumen der Leitung ergibt sich aus der Geometrie. Zusätzlichen Wasserinhalt für Erzeuger oder Pufferspeicher in Litern eingeben. Den Wärmeverlust des gesamten Abschnitts in W/K angeben.
4. Eine Station durch Eintragen der Raumnummer zuordnen. kv des gesamten Heizkörperpfades bei Vollöffnung und kv des Bypasses getrennt aus dem tatsächlichen Abgleich übernehmen. Das Ventil regelt den Heizkörperpfad linear oder über eine normierte gleichprozentige Kennlinie mit Stellverhältnis 50. Der Bypass bleibt durchgängig. Der Hub ändert sich höchstens um einen vollen Stellweg je eingestellter Stellzeit. Der Thermostat steht bei Solltemperatur auf halbem Hub. Das Wasseräquivalent berücksichtigt Wasser und wirksame Metallmasse.
5. Die Pumpe arbeitet in Pfeilrichtung. Druck bei Nullstrom und Durchfluss bei Nulldruck gelten bei 100 % Drehzahl. DBR nähert die Kennlinie quadratisch an. Bei Parallelbetrieb die Rückschlagventile gemäß Aufbau wählen. Start und Ende der Pause in Dezimalstunden angeben. Gleiche Werte bedeuten durchgehenden Betrieb. Ein abgeschalteter Zweig bleibt hydraulisch vorhanden. Die Widerstände bei Stillstand und Rückwärtsströmung sind Näherungen. Zur Einordnung siehe [KSB zum Parallelbetrieb](https://www.ksb.com/de-global/kreiselpumpenlexikon/artikel/parallelbetrieb-1075072).
6. Am Wärmeerzeuger Solltemperatur, Schaltband, Mindest- und Maximalleistung, Leistungsrampe, Mindestdurchfluss, Lauf- und Sperrzeit sowie Wasserinhalt prüfen. Der Regler beginnt bei Mindestleistung und moduliert. Fehlender Vorwärtsstrom, Unterschreitung des Mindeststroms oder die Modellgrenze von 98 °C sperren die Wärmezufuhr. Diese Modellgrenzen dienen der Berechnung. Die tatsächlichen Sicherheitsfunktionen des Geräts separat prüfen.
7. Optional zwei zusammengehörige Betriebspunkte bei −7 und +7 °C eingeben. Solltemperatur, Maximalleistung sowie COP oder Wirkungsgrad werden linear zwischen beiden Punkten interpoliert. Wirkungsgrad als Verhältnis eingeben, etwa 0,95. Außerhalb dieser Temperaturen liefert der Kennlinienmodus kein Ergebnis. Nur mit Kennlinie wird die eingesetzte Energie einschließlich der Bereitschaftsleistung in den Stillstandszeiten ausgewiesen.
8. Eine Einspritzleitung kann über einen Messknoten hinter der Mischung geregelt werden. Ein separates Rohr für die Rücklaufbeimischung vorsehen. Der Regler vergleicht den letzten Mischwert mit dem Sollwert. Unterhalb des Sollwerts öffnet der Zulauf. Die Restöffnung beschreibt den verbleibenden kv bei geschlossenem Stellantrieb. Einen ruhenden Messknoten behandelt DBR mit seinem letzten Messwert. Keine Heizkörperstation in derselben Einspritzleitung anlegen.
9. Strg+E erzeugt den Bericht. „Minutenwerte anzeigen“ unter jeder Stundentabelle öffnet die vollständige Zeitreihe im Browser. Die PDF-Ausgabe enthält die Stundentabellen. „Pumpe Wh“ ist hydraulische Arbeit mit Vorzeichen. Zur Stromaufnahme braucht es die elektrische Kennlinie.

**Rechenmodell.** 1.440 Minuten ab Mitternacht, Tag von 6 bis 22 Uhr. Start mit Raum-Solltemperaturen, halbem Ventilhub und eingegebener Wassertemperatur. Hydraulisches Gleichgewicht je Minute mit Rohrreibung, parallelen Widerständen und Rückschlagventilen. Temperaturen über implizite Energiebilanzen mit vollständig gemischten Speichern, einem Wärmeknoten je Raum und linearisiertem Heizkörperübergang je Schritt. Die Grundlast enthält bei manueller Eingabe die gesamte Vorgabe. Bei berechneter Last zieht DBR separat angesetzte Aufheizung ab. Massen-, Druck- oder Wärmebilanzfehler außerhalb der Toleranzen unterbrechen die Ausgabe.

**Grenzen.** Ein Tag mit zwei Außentemperaturen, keine Druckstoßrechnung, zeitliche Auflösung begrenzt auf eine Minute. Speicher sind ungeschichtet. Die Berechnung verwendet Wasserwerte um 40 °C. Sie bildet keine herstellerspezifische Firmware, Abtauung, Kältemittelkreise, Verbrennung oder elektrische Pumpenwirkungsgrade ab. Die Kennwerte des Beispiels sind fiktiv. Für ein reales Netz sind die tatsächlichen Kennlinien, Anschlüsse und Betriebsdaten sowie ein unabhängiger Vergleich erforderlich.

### Einrohr, Mischkreise und Teillast

1. Für ein eigenes Projekt unter „Projekt und Gebäude“ die „Kreisrechnung verwenden“. Das freie Zweirohrnetz mit seinen einzelnen Ventilvoreinstellungen bleibt gespeichert und ist in diesem Modus inaktiv.
2. Primärvorlauf, Außenlufttemperaturen und Absenkung einstellen. Bis zu 32 getrennte Kreise am Verteiler mit je einer eigenen Kreispumpe anlegen. Einrohr oder Parallel wählen. Bei Mischkreisen Sollvorlauf unter Primärvorlauf und kᵥ des Einspritzventils eintragen. Den Druckverlust gemeinsamer Strecken je Kreis einmal angeben.
3. Je Raum genau eine Heizflächenposition mit bekannter Leistung und den zugehörigen Referenztemperaturen erfassen. Unter „Hydraulik“ Kreisnummer, Exponent und wirksame Speicherkapazität pro Quadratmeter Raumfläche angeben. Die Kapazität bezieht sich auf den Raum. Die Heizfläche rechnet stationär. Bis zu 256 Räume sind möglich.
4. Im Einrohrring jede Position einmal in Fließrichtung vergeben. Pro Station einen Heizkörper ansetzen. Den Ringstrom am Kreis eingeben. Jede Rohrlänge einmal rechnen, den letzten Abschnitt zurück zur Pumpe einschließen. Den Anteil am Ringstrom bei Vollöffnung und den kᵥ der gesamten Anschlussarmatur prüfen. [Danfoss RA-KE/KEW](https://assets.danfoss.com/documents/latest/99923/AF179586475449de-DE0101.pdf#page=64) mit kᵥₛ 2,5 m³/h, maximal 35 % Heizkörperanteil und 60 kPa. Der eingetragene Anteil ist eine Modellannahme. Der Bypass übernimmt die Restmenge.
5. Bei parallelen Anschlüssen hängen gleiche Heizflächen eines Raumes an gleichartigen Einzelzweigen. Vor- und Rücklauf zusammen als Länge je Stück eintragen. Der maximale Volumenstrom folgt aus Referenzleistung und Spreizung. Die Rohrreibung wird mit dem jeweiligen Durchfluss neu berechnet.
6. Mit Strg+E exportieren. Die Stationstabelle zeigt die erreichbare Leistung bei Vollöffnung und die Reserve je Raum. Negative Reserve bedeutet Unterdeckung. Die Pumpenvorauswahl gilt für Vollöffnung. Rücklaufbeimischung, Primärstrom und Ventildruck separat prüfen.

**Tagesverlauf.** 24 Stunden ab Mitternacht in Schritten von 5 Minuten, Tag von 6 bis 22 Uhr. Start bei Raum-Solltemperatur und geschlossenen Heizkörperventilen. Die Raumverluste werden aus der Auslegung ohne separat erfasste Aufheizung linearisiert. Eine manuelle Last gilt vollständig als Grundlast. Der Regler setzt einen lastabhängigen Durchflussanteil mit Temperaturkorrektur an und nähert sich je Schritt zur Hälfte dem Sollwert. Die Rückläufe sind je Seite mit dem jeweiligen Strom gewichtet. Bei Stillstand steht ein Strich. Ein umlaufender Einrohrring kann auch bei geschlossenen Heizkörpern den vollen Ringstrom führen.

**Modellgrenzen.** Ideale Einspritzmischung, konstante Ringströme und geregelte Zweigströme. Keine Kopplung der Primärleitungen und Pumpen, keine frei vermaschten Einrohrringe, Rohrwärme, solaren Gewinne, Erzeugertaktung oder detaillierte Ventildynamik. Für Flächenheizungen bildet der eingegebene Exponent die Leistung nur näherungsweise ab. Der Tagesverlauf ist ein Prüfszenario.

### Netz und Pumpe

1. Unter „Projekt und Gebäude“ den Abschnitt „Netz und Pumpe“ öffnen. Gemeinsame Druckverluste bei Gesamtstrom einmal erfassen. Bereits als Rohr erfasste Strecken weglassen.
2. Knoten ab 1 nummerieren. Knoten 0 liegt an der Pumpe. Jeden Abschnitt mit Anfang, Ende, einfacher Länge, Innendurchmesser, Rauheit, Summe der Einzelwiderstände und gegebenenfalls kᵥ eintragen. 0 beim kᵥ bedeutet kein zusätzliches Gerät. Bei identischer Führung „VL und RL“ verwenden, bei unterschiedlichen Wegen Vorlauf und Rücklauf einzeln erfassen.
3. Im Raum unter „Hydraulik“ jeder Heizfläche je einen erreichbaren Knoten für Vorlauf und Rücklauf zuweisen. 0 bedeutet direkter Anschluss. Für die Anbindung beide Längen zusammen angeben. Bei Flächenheizungen kommt das Heizrohr hinzu. Je Stück wird ein gleichartiger Kreis angesetzt.
4. Ventil auswählen und Mindestdruck prüfen. DBR verteilt die Raumlast proportional zu den Leistungen. Den Differenzdruck für den Abgleich am gewählten Pumpendruck prüfen. Ein zusätzlicher Drosselbedarf muss im realen Zweig berücksichtigt werden.
5. Mit Strg+E den Bericht ausgeben. Negative Durchflüsse laufen entgegen der eingegebenen Richtung. Bei fehlender Verbindung oder ausbleibendem Druckausgleich die Knoten und Rohrwerte prüfen.

Die Rechnung gilt für den Auslegungspunkt von Zweirohrnetzen mit Wasser um 40 °C. Sie unterstützt Verzweigungen, Tichelmann und vermaschte Leitungen, bis zu 256 Abschnitte und 64 unabhängige Schleifen je Seite. Der Abgleich setzt die Sollströme voraus. Für Teillast, Mischkreise und Einrohrsysteme den separaten Kreismodus verwenden. Frostschutzgemische sind nicht abgebildet.

### Ventile und Pumpen

- [Danfoss RA-N mit RA 2000](https://assets.danfoss.com/documents/latest/99923/AF179586475449de-DE0101.pdf#page=30) in DN 10, 15 und 20. Passendes Proportionalband wählen. Eine Stufe mit zusätzlichem Druckabbau reicht allein nicht aus.
- [IMI Eclipse](https://cdn.tessa.imihy.eimed-project.de/609308/Eclipse_thermostatic_inserts_EN_lq.pdf#page=5) nach Einsatznummer wählen. 4381/82/84/85 bis 150 l/h, 4383/86 bis 170 l/h. Mindestdurchfluss 10 l/h. Einstellbarkeit und Differenzdruck prüfen.
- [Grundfos ALPHA2 GO](https://pumpen-kiste.de/wp-content/uploads/2026/01/Alpha-2-Go-Datenheft.pdf#page=21) für Deutschland, 180 mm. 25-40, 25-60, 25-75 und 25-90. Datenheft 93491781 vom September 2025, Seiten 21–27 und 31. Konservative manuelle Konstantdruckpunkte aus den Kennfeldern. Für die Vorauswahl begrenzt DBR die Temperatur auf 95 °C und fordert mindestens 0,50 bar Zulauf. Die alten Projekte behalten die bisherige Baureihe. Bei einem Wechsel den Schalter unter „Projekt und Gebäude“ setzen und die Anlage neu prüfen.
- [Grundfos ALPHA2](https://pumpen-kiste.de/wp-content/uploads/2023/08/Grundfosliterature-5605910-1.pdf#page=21) in 25-40, 25-60 und 25-80 mit 180 mm Baulänge. DBR prüft die Konstantdruckstufen CP1 bis CP3 anhand begrenzter Kennlinienbereiche aus Ausgabe 98297243 vom August 2017, Seiten 21, 23, 25 und 31–32. Den Zulaufdruck angeben. Vor Bestellung die genaue Ausführung, aktuelle Kennlinie, Druckgrenzen, Anschluss und Geräusch prüfen.

## DanBasic-Projekte importieren

„DanBasic importieren“ erzeugt einen bearbeitbaren Entwurf. Raumlasten, Maße, Temperaturen und Leistungen prüfen. Kataloge und Ventile werden nicht vollständig übernommen. Das Original bleibt unverändert. „Projekt öffnen“ mit `ddb8.db3` startet die bisherige Prüfung. „Als DBR übernehmen“ führt von dort in den Entwurf.

## DanBasic-Projekte prüfen

`dbr.exe` starten und die Projektdatei `ddb8.db3` öffnen oder ins Fenster ziehen. Rechts oben steht, ob die Auslegung verwendbar ist, links der Zustand je Raum.

Fehlen die Kataloge, erscheint „Katalogordner wählen“. Gebraucht werden `DB8vdi.db3` und `db8sta.db3` aus dem Ordner `Stamm` von DanBasic 8. DBR merkt sich den Ordner.

So startest du die Prüfung in der Eingabeaufforderung.

    dbr-cli.exe pruefen Projekt\ddb8.db3

| Meldung | Bedeutung |
|---|---|
| LAST_UNERREICHBAR | Heizkörper schafft die Last bei diesem Vorlauf nie |
| VENTIL_ZU_KLEIN | keine Stellung erreicht den erforderlichen Massenstrom |
| ABWEICHUNG | gespeicherte Werte passen nicht zu den Eingaben |
| UNTERDECKUNG | bei VL/RL im Projekt fehlt Leistung |
| HANDVORGABE | Last von Hand liegt unter der Raumheizlast |
| FLAECHENLEISTUNG | Fußbodenkreis ohne Leistung im Projekt, nicht beurteilt |

„Exakt“ bezeichnet die Übereinstimmung mit einem gespeicherten Wert. Ob die Auslegung fachlich passt, muss gesondert geprüft werden.

## Schrift und Nutzungsbedingungen der Schrift

Der folgende Originalhinweis gilt für die eingebettete Schrift Hanken Grotesk.

```text
Copyright 2021 The Hanken Grotesk Project Authors (https://github.com/marcologous/hanken-grotesk)


This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.

```
