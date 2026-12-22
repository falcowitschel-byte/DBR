import test from 'node:test';
import assert from 'node:assert/strict';
import {cabEntwuerfe, cabLesen} from '../hydraulik/cabdaten.mjs';
import {importieren} from '../hydraulik/import.mjs';

const nah = (a, b, tol = 1e-9) => assert.ok(Number.isFinite(a) && Math.abs(a - b) < tol, a + ' und ' + b);
const dtlog = (a, b) => (a - b) / Math.log(a / b);

const geraet = (raum, stelle, qn, raumlast = 900) =>
    ({raum, stelle, ti: 20, raumlast, qn, n: 1.3, quelle: 'Aufnahme', klasse: 'mittel'});
const feld = (raum, kreise, system = 'boden') => ({art: 'flaeche', raum, system, raum_c: 20, last_w: 600,
    vorlauf_c: 35, ruecklauf_c: 28, kreise});
const koerper = (id, raum) => ({id, raum, temperatur: 20, last: 500, normleistung: 1000, uebertemperatur: 50,
    exponent: 1.3, anteil: .35});
const ring = (id, koerper) => ({id, druck: 9000, koerper});
const ringe = (...liste) => ({art: 'ring', anteilsart: 'ventil', vorlauf: 70, spreizung: 15, ringe: liste});

// Kleines Arbeitsformat ohne Projektdaten. Zwei Räume am Zweirohrkreis, einer ohne Namen.
function datei({fach, mix} = {}) {
    const anschluss = id => ({id, wege: [{kreis: 'K1'}, {kreis: 'K1'}]});
    return {schema: 'efd.gebaeude/3',
        modell: {raeume: [{id: 'r1', name: 'Büro'}, {id: 'r2'}, {id: 'r3', name: 'Flur'}]},
        projektangaben: {netzplan: {version: 1, rooms: ['r1', 'r2', 'r3'].map(anschluss), fach, mix}}};
}
const zweirohr = (weitere = {}) => ({version: 1, modus: 'stufen', nutzen: true,
    kreise: [{kreis: 'K1', quelle: 'Aufnahme', vl: 55, weg: 30, bedarf: 120, pumpe: 150},
        {kreis: 'K2', quelle: 'Aufnahme', vl: 60, weg: 12}],
    geraete: [geraet('r1', 0, 1000), geraet('r1', 1, 2000), geraet('r2', 0, 800)], ...weitere});

test('CAB-Zweirohr · Raumlast nach Normleistung geteilt, Kreis ohne Heizkörper entfällt', () => {
    const d = datei({fach: zweirohr()});
    const x = cabLesen(d);
    const [k1, k2] = x.kontrollen[0].daten.kreise;
    assert.equal(x.kontrollen[0].stufen, true);
    assert.deepEqual(k1.heizkoerper.map(h => h.q_w), [300, 600, 900]);
    assert.deepEqual([k1.h_ben_mbar, k1.h_pumpe_mbar, k2.h_ben_mbar, k2.h_pumpe_mbar], [120, 150, null, null]);
    assert.deepEqual(x.raeume, [{id: 'r1', name: 'Büro'}, {id: 'r2', name: 'r2'}]);
    assert.ok(!x.hinweise.some(h => h.includes('nicht zur Übernahme')));
    const {auswahl} = cabEntwuerfe(d);
    assert.deepEqual(auswahl.map(e => e.name), ['CAB · Zweirohr K1']);
    assert.deepEqual(auswahl[0].raeume.map(r => r.last_w), [900, 900]);
    assert.equal(importieren(d).auswahl.length, 1);
});

test('CAB-Zweirohr · nicht aktivierte oder leere Daten', () => {
    const x = cabLesen(datei({fach: zweirohr({nutzen: false, modus: 'optimus'})}));
    assert.ok(x.hinweise.some(h => h.includes('nicht zur Übernahme')));
    assert.equal(x.kontrollen[0].stufen, false);
    assert.throws(() => cabLesen(datei({fach: zweirohr({geraete: []})})), /Keine unterstützten/);
    assert.throws(() => cabLesen(datei()), /Keine unterstützten/);
    const fehler = zweirohr({geraete: [geraet('r1', 0, 1000), geraet('r1', 1, 1000, 800)]});
    assert.throws(() => cabLesen(datei({fach: fehler})), /widersprüchliche/);
});

test('CAB-Mischanlage · wiederholte Räume werden gemeldet, offene Werte bleiben offen', () => {
    const voll = {id: 'f1', verteiler: 'V', flaeche: 10, quelle: 'Plan', leistung: 50, zusatz: 40, laenge: 80,
        durchmesser: 12, rauheit: .007, widerstand: 10};
    const mix = {stand: 1, felder: [feld('r1', [voll, {id: 'f2', verteiler: 'V', flaeche: 5}])],
        ringe: [ringe(ring('R1', [koerper('h1', 'r1'), koerper('h2', 'r3')]))]};
    const d = datei({fach: zweirohr({geraete: [geraet('r3', 0, 1000)]}), mix});
    const {hinweise} = cabLesen(d);
    assert.ok(hinweise.includes('r1 – wiederholte Raumzuordnung. Lastanteile prüfen.'));
    assert.ok(hinweise.some(h => h.startsWith('r3 – mehrere Systeme')));
    const [flaeche, einrohr, hk] = cabEntwuerfe(d).auswahl;
    assert.deepEqual([flaeche, einrohr, hk].map(e => e.name),
        ['CAB · boden · Büro', 'CAB · Einrohr R1', 'CAB · Zweirohr K1']);
    // Beide Kreise am selben Verteiler teilen sich eine Leitung. 600 W im Verhältnis 10 zu 5 m².
    assert.equal(flaeche.abschnitte.length, 1);
    assert.deepEqual(flaeche.kreise.map(k => k.von), ['Leitung V', 'Leitung V']);
    assert.deepEqual(flaeche.kreise.map(k => k.ziel_w), [400, 200]);
    assert.deepEqual(flaeche.kreise.map(k => k.zusatz_prozent), [10, null]);
    nah(flaeche.kreise[0].dt_ref_k, dtlog(15, 8));
    const [a, b] = flaeche.kreise;
    assert.deepEqual(a.kreisrohr, {di_mm: 12, laenge_m: 80, rauheit_mm: .007, zeta: 10});
    assert.deepEqual(b.kreisrohr, {di_mm: null, laenge_m: null, rauheit_mm: null, zeta: null});
    assert.deepEqual([b.q_ref_w_m2, b.beleg], [null, '']);
    assert.ok(a.beleg.includes('Plan'));
    nah(einrohr.kreise[0].stationen[0].norm_w, 1000 * (dtlog(55, 45) / 50) ** 1.3);
    assert.equal(einrohr.system_rl_c, 55);
});
