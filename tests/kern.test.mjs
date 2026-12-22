import test from 'node:test';
import assert from 'node:assert/strict';
import {pruefen} from '../hydraulik/befund.mjs';
import {aufbereiten} from '../hydraulik/eingabe.mjs';
import {anschlussBerechnen} from '../hydraulik/anschluss.mjs';
import {abgabe, kennwert, reibung, ventilPa, wasser} from '../hydraulik/physik.mjs';
import {bad, beispiele, dach, einrohrBeispiel, einrohrRohre, estrich, leitung, panel, raum} from '../hydraulik/beispiele.mjs';
import {produktfall} from '../hydraulik/produktfall.mjs';
import {fjvr} from '../hydraulik/rtl.mjs';
import {variante, vergleich} from '../hydraulik/vergleich.mjs';
import {csv, tabellen} from '../hydraulik/export.mjs';
import {importieren} from '../hydraulik/import.mjs';
import {katalogAbgleich, zuordnen} from '../hydraulik/katalog.mjs';
import {pruefwerte} from './stichproben.mjs';

const nah = (a, b, tol = 1e-5) => assert.ok(Number.isFinite(a) && Math.abs(a - b) < tol, a + ' und ' + b);
const codes = z => z.hinweise.map(h => h.code);
const hat = (z, code, ort) => z.hinweise.some(h => h.code === code && (!ort || h.ort === ort));

test('Kennlinie · Tabellenwert, Fläche ohne Leistung und Eintritt unter Raumtemperatur', () => {
    const tabelle = {punkte: [[25, 100, 25], [30, 200, 27]]};
    nah(kennwert(tabelle, 35, 27), 140); // 100 + 100 · 2/5
    const ohne = {innen: 20, k: 0, n: 1.3, faktor: 1};
    assert.deepEqual(abgabe(ohne, 50, 10, 1.163), {w: 0, tr: 50, zusatz: 0});
    assert.deepEqual(abgabe({...ohne, k: 5}, 15, 10, 1.163), {w: 0, tr: 15, zusatz: 0});
});

test('Reibung · unendliche Reynolds-Zahl bei glattem Rohr ergibt eine Meldung statt eines Werts', () => {
    assert.throws(() => reibung(Infinity, 0), /konvergiert nicht/);
    // Voll raue Strömung hat dagegen den bekannten Grenzwert 1/(2·lg(3,7/k))².
    nah(reibung(Infinity, .01), 1 / (2 * Math.log10(3.7 / .01)) ** 2, 1e-12);
});

function anschlussstation() {
    return aufbereiten(einrohrRohre()).kreise[0].stationen[0];
}

test('Einrohranschluss · stehender Ring kühlt auf die Umgebung aus und bleibt ohne Teilstrom', () => {
    const {koerper: k, teile} = anschlussBerechnen(anschlussstation(), 70, 0, 1.163, false);
    assert.deepEqual([k.kg_h, k.bypass_kg_h, k.anteil, k.anteil_max, k.nutz_w], [0, 0, 0, 0, 0]);
    assert.equal(k.misch_c, 20);
    assert.equal(k.druckdifferenz_zweige_pa, null);
    assert.ok(teile.every(t => t.reibung_pa === 0));
});

test('Einrohranschluss · bei sehr kleinem Ringstrom zieht der Auftrieb alles durch den Heizkörper', () => {
    const {koerper: k, teile} = anschlussBerechnen(anschlussstation(), 70, 1, 1.163, true);
    const [hin, zurueck, bypass] = teile;
    assert.equal(k.kg_h, 1);
    assert.equal(k.bypass_kg_h, 0);
    assert.equal(k.anteil_max, 1);
    nah(k.misch_c, zurueck.aus_c, 1e-12);
    // Eigene Bilanz. Der gesperrte Bypass müsste rückwärts strömen, der Restdruck ist positiv.
    const imKoerper = 9.81 * (1000 - wasser((hin.aus_c + k.aus_c) / 2).rho) * -.5;
    const weg = hin.reibung_pa - hin.auftrieb_pa + zurueck.reibung_pa - zurueck.auftrieb_pa + k.zweigventil_pa - imKoerper;
    nah(k.druckdifferenz_zweige_pa, -bypass.auftrieb_pa - weg, 1e-9);
    assert.ok(k.druckdifferenz_zweige_pa > .02);
});

test('Einrohranschluss · zusätzlicher Heizkörper-kv liegt nur im Zweig und wird mit dem Teilstrom gerechnet', () => {
    const e = einrohrRohre();
    e.kreise[0].stationen[0].kv_hk_m3_h = .6;
    const z = pruefen(e), ohne = pruefen(einrohrRohre());
    pruefwerte(z);
    const h = z.betrieb.kreise[0].koerper[0];
    nah(h.hk_pa, 100 * (h.kg_h / .6) ** 2 / wasser(h.ein_c).rho, 1e-9);
    assert.equal(ohne.betrieb.kreise[0].koerper[0].hk_pa, 0);
    assert.ok(h.anteil_max < ohne.betrieb.kreise[0].koerper[0].anteil_max);
});

test('Ring ohne Anfangsrohr und ganz ohne Last', () => {
    const e = einrohrBeispiel();
    const k = e.kreise[0];
    delete k.davor;
    for (const [i, h] of k.stationen.entries()) h.danach.hoehe_m = [-1, -1, 1, 1][i];
    const z = pruefen(e);
    pruefwerte(z);
    assert.equal(z.betrieb.kreise[0].koerper[0].ein_c, e.vorlauf_c);
    assert.equal(z.betrieb.kreise[0].teile.length, 4);
    for (const h of k.stationen) h.ziel_w = 0;
    for (const r of e.raeume) r.last_w = 0;
    delete k.ring_kg_h;
    const ruhe = pruefen(e);
    assert.equal(ruhe.auslegung.kreise[0].soll_kg_h, 0);
    assert.equal(ruhe.betrieb.kreise[0].kg_h, 0);
    assert.deepEqual(ruhe.betrieb.raeume.map(r => r.fehlend_w), [0, 0, 0, 0]);
});

test('Stationsarmatur · Grenzdruck an der Station sperrt', () => {
    const e = einrohrBeispiel();
    const pa = pruefen(e).betrieb.kreise[0].koerper.map(h => h.station_pa);
    for (const h of e.kreise[0].stationen) h.station_max_pa = pa[1] + 1;
    const z = pruefen(e);
    for (const [i, h] of e.kreise[0].stationen.entries()) {
        assert.equal(hat(z, 'STATION_DRUCK', h.id), pa[i] > pa[1] + 1);
    }
    e.kreise[0].stationen[1].station_max_pa = pa[1] / 2;
    assert.ok(pruefen(e).sperre);
});

test('Projekt ohne Zuleitungsweg wird gekennzeichnet, das Beispiel nicht', () => {
    const e = bad();
    e.kreise[0].von = 'Quelle';
    assert.ok(!hat(pruefen(e), 'DIREKT'));
    e.art = 'projekt';
    const orte = pruefen(e).hinweise.filter(h => h.code === 'DIREKT').map(h => h.ort);
    assert.deepEqual(orte, ['Flachheizkörper Bad']);
});

test('Produkttabelle · zu wenig Druck bleibt ein Druckbefund, die Fläche wird nicht beschuldigt', () => {
    const e = produktfall();
    e.pumpe.dp_pa = 2000;
    const z = pruefen(e);
    const k = z.betrieb.kreise[1];
    // Zwischen 25 °C mit 74 W/m² und 28 °C mit 84 W/m² auf 5 m² linear.
    nah(k.nutz_w, 5 * (74 + 10 * (k.aus_c - 25) / 3), .001);
    assert.ok(k.nutz_w < k.ziel_w);
    assert.ok(hat(z, 'DRUCK', 'Modulwand') && !hat(z, 'HEIZFLAECHE') && !hat(z, 'ABKUEHLUNG'));
    assert.equal(k.koerper[0].vl_noetig_c, undefined);
});

test('Produkttabelle mit RTL · Grenzstrom aus dem Tabellenwert beim Sollwert', () => {
    const e = produktfall();
    e.kreise[0].rtl = fjvr('003L1013', '003L1040', 26.5, 20);
    const z = pruefen(e), k = z.betrieb.kreise[0];
    const w = 5 * (53 + 8 * 1.5 / 3) * 1.1; // 57 W/m² Nutzwärme, 10 % Zusatz
    nah(k.rtl_kg_h, w / (1.163 * (35 - 26.5)), 1e-9);
    assert.equal(k.regelung, 'RTL');
    nah(k.aus_c, 26.5, .001);
    // Über dem letzten Tabellenpunkt gibt es keinen belegten Grenzstrom.
    e.kreise[0].rtl = fjvr('003L1013', '003L1040', 32, 20);
    assert.equal(pruefen(e).betrieb.kreise[0].rtl_kg_h, null);
    e.kreise[0].rtl = fjvr('003L1013', '003L1040', 24, 20);
    assert.throws(() => pruefen(e), /RTL-Sollwert/);
});

test('RTL-Gegenprobe · verlässt ein anderer Kreis dabei seine Tabelle, bleibt der Befund mit Grund offen', () => {
    const e = bad(), w = produktfall().kreise[1];
    e.pumpe.dp_pa = 17500;
    e.abschnitte[0].hin.u_w_mk = 0;
    e.abschnitte[0].hin.di_mm = 12.5;
    w.kennfeld = {raum_c: 20, vorlauf_c: 45, punkte: [[25, 53, 25], [35, 61, 27], [40, 67, 29]]};
    Object.assign(w, {von: 'Stamm', raum: 'Büro', ziel_w: 305, vl_max_c: 50});
    e.raeume.push(raum('Büro', 20, 305));
    e.kreise.push(w);
    const z = pruefen(e, true);
    assert.ok(z.betrieb.kreise[3].aus_c < 40);
    assert.deepEqual(z.probe_ohne_rtl, {zu: ['Fußboden Bad'],
        fehler: 'Modulwand – Betriebspunkt außerhalb der Produkttabelle. Weitere Messpunkte für den erreichbaren Durchfluss nötig.'});
    assert.equal(tabellen(z).OhneRTL, undefined);
});

test('Typ A · Temperaturspitze und Aufbau dürfen sich nicht widersprechen', () => {
    const e = estrich();
    e.kreise[0].oberflaeche = {max_c: 29, spitzenzuschlag_k: 1, beleg: 'Probe'};
    const z = pruefen(e), h = z.betrieb.kreise[0].koerper[0];
    nah(h.oberflaeche_oben_c, h.oberflaeche_mittel_c + 1);
    e.kreise[0].oberflaeche.max_c = 28;
    assert.throws(() => pruefen(e), /widersprüchliche Oberflächengrenzen/);
});

test('Starke Auskühlung · Sollpunkt mit kleinen Schritten, sonst ausdrücklich ohne Sollpunkt', () => {
    const e = einrohrRohre();
    const faktor = f => {
        const v = structuredClone(e);
        for (const h of v.kreise[0].stationen) h.danach.u_w_mk *= f;
        return pruefen(v, true);
    };
    const z = faktor(30);
    assert.ok(z.auslegung.schritte > 50);
    // Im Sollpunkt decken Heizkörper und angerechnete Rohrwärme den Raum mindestens.
    for (const r of z.auslegung.raeume) assert.ok(r.gedeckt_w > r.last_w - .001);
    const offen = faktor(50);
    assert.equal(offen.auslegung, null);
    assert.ok(hat(offen, 'KEIN_SOLL'));
    pruefwerte(offen);
});

test('Schwerkraftbetrieb mit 1 Pa · verworfene Hochrechnung führt zum gleichen Ergebnis wie die Druckbilanz', () => {
    const e = bad();
    e.pumpe.dp_pa = 1;
    for (const a of e.abschnitte) a.hin.laenge_m *= 3.6;
    e.abschnitte[0].hin.u_w_mk = .46;
    e.abschnitte[1].hin.di_mm = 6;
    const z = pruefen(e);
    pruefwerte(z);
    assert.ok(z.betrieb.schritte > 60);
    const k = z.betrieb.kreise[2];
    nah(1 + k.weg.auftrieb_pa, k.weg.reibung_pa + k.weg.drossel_pa, .021);
});

test('Senkrechtes Ende der Pumpenkennlinie · kein Betriebspunkt, sondern eine Meldung', () => {
    const e = dach(16);
    e.pumpe = {kennlinie: [[0, 1000], [100, 1000], [100.00000000000001, 0]], beleg: 'Probe'};
    assert.throws(() => pruefen(e), /nicht konvergiert/);
    // Mit auslaufender Kennlinie ist dieselbe Anlage lösbar.
    e.pumpe.kennlinie = [[0, 1000], [100, 900], [400, 0]];
    pruefwerte(pruefen(e));
});

test('Ringvarianten · Vorgabe wird durchfahren, Rücklauf folgt aus der Wärmebilanz', () => {
    const e = einrohrBeispiel();
    const daten = vergleich(e, false, 'ring/Ring', [200, 260, -5], 'Zimmer 1');
    for (const v of daten.slice(0, 2)) {
        nah(v.ring_kg_h, v.wert, .001);
        const k = pruefen(variante(e, 'ring/Ring', v.wert)).betrieb;
        nah(v.ring_rl_c, 70 - (k.gesamt.waerme_w) / (1.163 * v.ring_kg_h), 1e-4);
    }
    assert.ok(daten[0].ring_rl_c < daten[1].ring_rl_c);
    assert.match(daten[2].fehler, /positive Stromvorgabe/);
    assert.throws(() => variante(e, 'ring/Heizkörper 1', 100), /Einrohrring/);
    assert.throws(() => variante(bad(), 'ring/Flachheizkörper Bad', 100), /Einrohrring/);
    assert.equal(vergleich(e, false, 'temperatur', [70], 'Zimmer 1')[0].ring_kg_h, null);
});

test('Rohrvariante ändert eigene Rücklaufmaße mit', () => {
    const e = dach();
    e.abschnitte[1].zurueck = leitung(10, 24, 8, .18);
    const v = variante(e, 'rohr/Steigleitung DG', 16);
    assert.deepEqual([v.abschnitte[1].hin.di_mm, v.abschnitte[1].zurueck.di_mm], [16, 16]);
    assert.equal(e.abschnitte[1].zurueck.di_mm, 10);
});

test('Tabellen · stehende Wege haben keine Temperatur, Varianten ihren Prüfstatus', () => {
    const e = dach();
    e.raeume[0].last_w = 0;
    const z = pruefen(e);
    const basis = {raum: 'x', last_w: 1, nutz_w: 1, fehlend_w: 0, hinweise: []};
    const t = tabellen(z, {weg: 'temperatur', daten: [{...basis, wert: 1, fehler: 'Grund'},
        {...basis, wert: 2, sperre: true}, {...basis, wert: 3, offen: true}, {...basis, wert: 4}]});
    const spalte = (tab, name) => tab[0].indexOf(name);
    const hk = t.Heizflaechen.find(r => r[0] === 'Flachheizkörper DG');
    assert.deepEqual(['Eintritt °C', 'Rücklauf °C', 'Massenstrom kg/h'].map(n => hk[spalte(t.Heizflaechen, n)]), [null, null, 0]);
    const steig = t.Rohre.filter(r => r[0] === 'Steigleitung DG');
    assert.equal(steig.length, 2);
    for (const r of steig) assert.deepEqual([r[spalte(t.Rohre, 'Eintritt °C')], r[spalte(t.Rohre, 'Austritt °C')]], [null, null]);
    assert.deepEqual(t.Varianten.slice(1).map(r => r[spalte(t.Varianten, 'Prüfstatus')]),
        ['Unberechenbar', 'Grenze', 'Prüfen', 'Gedeckt']);
    assert.equal(t.Varianten[1].at(-1), 'Grund');
    assert.ok(csv(t.Heizflaechen).includes('"Flachheizkörper DG";"Flachheizkörper DG";"Wohnen DG";"heizkoerper";0;0;;;0'));
});

test('Stehender Ring im Export · ohne Mischtemperatur', () => {
    const e = einrohrBeispiel();
    e.pumpe.dp_pa = 0;
    for (const h of e.kreise[0].stationen) h.danach.hoehe_m = 0;
    e.kreise[0].davor.hoehe_m = 0;
    const z = pruefen(e);
    assert.ok(hat(z, 'STILLSTAND', 'Ring'));
    const t = tabellen(z).Heizflaechen;
    assert.ok(t.slice(1).every(r => r[t[0].indexOf('Mischtemperatur °C')] === null));
});

test('DBR-Import · unbekannte Lastwahl bleibt offen, Fußboden und mehrere Vorläufe ergeben keinen Vorlauf', () => {
    const hk = vl_c => ({raum: 'r', vl_c, norm_w: 900, n: 1.3, quelle: 'Q', typ: '22', laenge_mm: 800});
    const projekt = {raeume: {r: {innen_c: 20, hk_last_w: 500, name: 'Büro', lastwahl: 7}},
        heizkoerper: {a: hk(55), b: hk(55)}, fussboden: {}};
    const lesen = () => importieren({format: 'eaf.dbr.pruefung/1', projekte: {P: projekt}}).auswahl[0];
    assert.equal(lesen().raeume[0].beleg, 'DBR · r · Offen');
    assert.equal(lesen().vorlauf_c, 55);
    projekt.heizkoerper.b = hk(50);
    assert.equal(lesen().vorlauf_c, null);
});

test('Zusätzlicher Heizkörperwiderstand wirkt auch am Zweirohrheizkörper genau einmal', () => {
    const e = dach();
    e.raeume = [raum('Raum', 20, 800)];
    e.abschnitte = [];
    e.kreise = [{...panel('HK', 'Quelle', 'Raum', 3200, 'rest'), kv_hk_m3_h: .5}];
    const k = pruefen(e).betrieb.kreise[0], rho = wasser(42).rho;
    nah(k.reibung_pa, ventilPa(k.kg_h, rho, .8) + ventilPa(k.kg_h, rho, .5), 1e-9);
    assert.ok(Object.keys(beispiele()).length === 7 && codes(pruefen(e)).length === 0);
});

test('Artikel ohne Mindestanteil · alter Wert entfällt, der Befund bleibt ein Hinweis', () => {
    const artikel = {quelle: 'Q', schluessel: '1', hinweis: 'Bestand', norm_w: 4400, n: 1.3, min_prozent: null};
    const e = dach(16);
    e.kreise[0].min_prozent = 20;
    zuordnen(e.kreise[0], artikel);
    assert.ok(!('min_prozent' in e.kreise[0]));
    assert.deepEqual(katalogAbgleich(e, [artikel]), []);
    const befund = pruefen(e, false, {katalog: [artikel]}).hinweise.find(h => h.code === 'KATALOG');
    assert.deepEqual([befund.stufe, befund.text],
        ['hinweis', 'Q · Ausführung und Jahr mit dem eingebauten Heizkörper abgleichen.']);
});

test('Prüfbericht · offene Vergleichsläufe entfallen, ein einzelner offener Lauf bleibt', () => {
    const offen = {eingabe: bad(), ergebnis: {offen: true}}, zu = {eingabe: dach(), ergebnis: {offen: false}};
    const namen = anlagen => importieren({format: 'eaf.dbr.pruefung/1', netz: {anlagen}}).auswahl.map(a => a.name);
    assert.deepEqual(namen([offen, zu]), [dach().name]);
    assert.deepEqual(namen([offen]), [bad().name]);
});
