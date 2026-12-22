# Quellen und Rechenproben

## Einrohrheizung

Mattioli, Scheithauer, Haag, 1993

| Teil | Verwendet für | Probe | Ergebnis |
|---|---|---|---|
| 1 · Rohrnetzberechnung, S. 7 und 11 | örtlicher Teilstrom 35 %, Bypass, Rückmischung | 229 kg/h, Mischung 66 / 63 / 59 / 55 °C | getroffen |
| 1, Tabelle 3, vierte Zeile | Umrechnungsfaktor | Aufsatz 2.425 W, mit abgedrucktem Faktor 2.452 W | Widerspruch im Aufsatz, Formel gilt |
| 2 · Optimierung, S. 1–3, 5, 8 | Wechsel auf 50 %, geänderte Ringspreizung | 167, 192 und 157 kg/h, sieben Beschriftungen in Bild 5 | auf 1 W |
| 3 · Auftrieb und Wärmeverluste, S. 3, 4, 9, 10 | Auftrieb, Wärmeabgabe blanker Rohre | 4,21 mbar, 185 W, Restlast 815 W | getroffen |
| 3, S. 9 | Geschwindigkeiten in der Textzeile | zwei Werte vertauscht | Einzelrechnungen gelten |

Anschluss aus Rohrstücken (`hydraulik/anschluss.mjs`): Der Teilstrom folgt aus dem Druckausgleich beider Wege zwischen den T-Stücken, einschließlich Auftrieb und Abkühlung. Eigene Herleitung aus Teil 3. Gegenproben in `tests/anschluss.test.mjs`: Druckbilanz je Station neu aufgestellt, Grenzfall ohne Rohrwiderstand gleich dem Modell mit festem Bypassanteil, Wärmedurchgang von Hand. Kein veröffentlichtes Gesamtbeispiel vorhanden.

## Heizkörper, Rohr und Flächen

| Quelle | Verwendet für | Probe |
|---|---|---|
| Heße, Energieeffiziente Wärmeversorgung von Gebäuden, Abschn. 5.4.2 | halber und doppelter Massenstrom | 77,3 % und 116,2 % |
| Tabellenbuch SHK, 456.3 | Einzelwiderstände | 154 Pa |
| Glaesmann, 6.28 | Rohrreibung | 214,7 Pa/m, Tabelle 209 Pa/m |
| DIN EN 442-2, VDI 3805 Blatt 6 | logarithmische Übertemperatur, Mindeststrom | 97 Heizkörper gegen den EAF-Kern |
| DIN EN 1264-2:2021-08 | Typ A, Grenzkurve, Bedingung m/d > 4.000 kg/(h·m) | Stützstellen, Energiebilanz |
| DIN EN 1264-5:2021-08 | Wand und Decke aus zwei Bodenkennlinien | Umrechnung je Einbauart |
| Danfoss FJVR, AI088586403875de | RTL-Gehäuse und Fühler | kvs und Sollwertbereiche |
| Danfoss RA-KE, AI000086404235de | 35 %, kv 2,5, 60 kPa | drei Datensätze im Stamm |
| Variotherm VPLAN9 W0325, S. 2 und 8 | Kennfelder Boden, Wand, Decke bei 35 °C | Tabellenwerte |

DIN EN 1264-3 liegt nicht vor. Flächenleistung und Oberflächengrenze bleiben belegpflichtige Eingaben.
