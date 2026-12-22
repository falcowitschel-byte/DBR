// Kommandozeile, CAB-Prüfstand und Bau. Private Dateien nur über DBR_BERICHT und DBR_WASM.
import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {bad, dach, einrohrRohre} from '../hydraulik/beispiele.mjs';
import {pruefen} from '../hydraulik/befund.mjs';
import bau from '../bau_ui.cjs';

const projekt = fileURLToPath(new URL('..', import.meta.url));
const {DBR_BERICHT: bericht, DBR_WASM: wasm} = process.env;

function aufruf(args, input = '') {
    const r = spawnSync(process.execPath, args, {cwd: projekt, input, encoding: 'utf8', maxBuffer: 2 ** 26});
    return {code: r.status, aus: r.stdout, fehler: r.stderr};
}
const netz = (args, input) => aufruf(['netz.mjs', ...args], input);
const gleich = (r, erwartet) => {
    assert.equal(r.code, 0, r.fehler);
    assert.deepEqual(JSON.parse(r.aus), JSON.parse(JSON.stringify(erwartet)));
};

test('netz.mjs · Beispiele, Eingabe und offener Betrieb entsprechen dem Modul', () => {
    gleich(netz(['--beispiel', 'bad']), {eingabe: bad(), ergebnis: pruefen(bad())});
    gleich(netz(['--beispiel', 'eng', '--offen']), {eingabe: dach(6), ergebnis: pruefen(dach(6), true)});
    gleich(netz(['--beispiel', 'rohre']), {eingabe: einrohrRohre(), ergebnis: pruefen(einrohrRohre())});
    gleich(netz(['--eingabe'], JSON.stringify(dach())), {eingabe: dach(), ergebnis: pruefen(dach())});
    const alle = JSON.parse(netz(['--alle']).aus);
    assert.equal(alle.netze.length, 7);
    assert.ok(Math.abs(alle.referenzen.teil1.kg_h - 4000 / (1.163 * 15)) < 1e-9);
});

test('netz.mjs · falsche Aufrufe und Eingaben enden mit Code 2 und Meldung', () => {
    for (const args of [[], ['--beispiel', 'unbekannt'], ['--beispiel', 'bad', 'zuviel'], ['--cab', '--offen'],
        ['--eingabe', '--kataloge'], ['--alle', 'x']]) {
        const r = netz(args, '{}');
        assert.deepEqual([r.code, r.aus], [2, '']);
        assert.match(r.fehler, /^node netz\.mjs --alle/);
    }
    assert.match(netz(['--eingabe'], '{').fehler, /JSON/);
    assert.match(netz(['--eingabe', '--kataloge', '/gibt/es/nicht'], JSON.stringify(bad())).fehler, /ENOENT/);
});

function cabDatei(raumlast) {
    return JSON.stringify({schema: 'efd.gebaeude/3', modell: {raeume: [{id: 'r', name: 'Büro'}]},
        projektangaben: {netzplan: {version: 1, rooms: [{id: 'r', wege: [{kreis: 'K'}]}],
            fach: {version: 1, modus: 'optimus', nutzen: true, kreise: [{kreis: 'K', quelle: 'Q', vl: 55, weg: 20}],
                geraete: [{raum: 'r', stelle: 0, ti: 20, raumlast, qn: 1000, n: 1.3, quelle: 'Q'}]}}}});
}

test('netz.mjs --cab · Lastwerte lesen, Überlauf nicht als null ausgeben', () => {
    const r = netz(['--cab'], cabDatei(700));
    assert.equal(JSON.parse(r.aus).kontrollen[0].daten.kreise[0].heizkoerper[0].q_w, 700);
    const zuviel = netz(['--cab'], cabDatei(1e308));
    assert.deepEqual([zuviel.code, zuviel.aus, zuviel.fehler.trim()], [2, '', 'Nicht endlicher Wert in q_w']);
});

test('netz.mjs · Kataloge aus dem Prüfbericht', {skip: !bericht && 'DBR_BERICHT fehlt'}, () => {
    const r = netz(['--eingabe', '--kataloge', bericht], JSON.stringify(bad()));
    gleich(r, {eingabe: bad(), ergebnis: pruefen(bad())});
    const e = bad();
    e.kreise[0].katalog = {quelle: 'Fremd', schluessel: '1', hinweis: 'Bestand', norm_w: 3000, n: 1.3, min_prozent: null};
    assert.match(netz(['--eingabe', '--kataloge', bericht], JSON.stringify(e)).fehler, /Artikel und Katalog weichen ab/);
});

test('cab.mjs · fremdes Modul und fehlende Datei werden abgewiesen', () => {
    const fremd = aufruf(['cab.mjs', 'cab.mjs'], '[]');
    assert.deepEqual([fremd.code, fremd.aus, fremd.fehler.trim()], [2, '', 'Unbekannter CAB-Stand']);
    assert.equal(aufruf(['cab.mjs', '/gibt/es/nicht'], '[]').code, 2);
});

test('cab.mjs · Zweirohrkörper gegen Heizkörpergleichung und Wärmebilanz', {skip: !wasm && 'DBR_WASM fehlt'}, () => {
    const hk = {id: 'h', ti_c: 20, q_w: 800, qn20_w: 2000, n: 1.3, klasse: 'mittel', ventil_typ: null, regelabweichung_k: null};
    const daten = {format: 'optimus-eingabe-1', name: 'Probe', kreise: [{name: 'K', vl_c: 55, laengster_strang_m: 30,
        h_ben_mbar: 100, h_pumpe_mbar: 110, heizkoerper: [hk]}]};
    const r = aufruf(['cab.mjs', wasm], JSON.stringify([{art: 'abgleich', daten, katalog: null, stufen: true}]));
    assert.equal(r.code, 0, r.fehler);
    const [{ok, ergebnis}] = JSON.parse(r.aus);
    assert.equal(ok, true);
    const {tr_c, v_lh} = ergebnis.heizkoerper[0];
    const lm = (a, b) => (a - b) / Math.log(a / b);
    assert.ok(Math.abs(2000 * (lm(35, tr_c - 20) / lm(55, 45)) ** 1.3 - 800) < 1e-3);
    assert.ok(Math.abs(v_lh - 800 / (1.163 * (55 - tr_c))) < 1e-6);
    assert.match(aufruf(['cab.mjs', wasm], '{}').fehler, /Ungültige Zahl der CAB-Fälle/);
});

test('bau_ui.cjs · Prüfmodus am Projekt, Tippfehler überschreibt nichts', () => {
    const vorher = readFileSync(join(projekt, 'Heizungspruefer.html'), 'utf8');
    const r = aufruf(['bau_ui.cjs', '--check']);
    assert.equal(r.code, 0, r.fehler);
    assert.match(r.aus, /^Heizungspruefer\.html \d+ [0-9a-f]{64}\n$/);
    const falsch = aufruf(['bau_ui.cjs', '--chek']);
    assert.deepEqual([falsch.code, falsch.aus, falsch.fehler], [1, '', 'node bau_ui.cjs [--check]\n']);
    assert.equal(readFileSync(join(projekt, 'Heizungspruefer.html'), 'utf8'), vorher);
});

test('bau_ui.cjs · Bau in einem eigenen Ordner, veralteter und kaputter Quellstand', async t => {
    const ordner = mkdtempSync(join(tmpdir(), 'dbr-bau-'));
    t.after(() => rmSync(ordner, {recursive: true}));
    for (const name of ['ui', 'hydraulik']) cpSync(join(projekt, name), join(ordner, name), {recursive: true});
    const ziel = join(ordner, 'Heizungspruefer.html');
    const aendern = (name, neu) => {
        const pfad = join(ordner, 'ui', name), alt = readFileSync(pfad, 'utf8');
        writeFileSync(pfad, neu(alt));
        return () => writeFileSync(pfad, alt);
    };
    await bau.aufruf([], ordner);
    assert.equal(readFileSync(ziel, 'utf8'), readFileSync(join(projekt, 'Heizungspruefer.html'), 'utf8'));
    await bau.aufruf(['--check'], ordner);
    let zurueck = aendern('stil.css', alt => alt + '\n.neu{color:red}');
    await assert.rejects(bau.aufruf(['--check'], ordner), /passt nicht zum Quellstand/);
    zurueck();
    zurueck = aendern('index.html', alt => alt.replace('</main>', '%%FEHLT%%</main>'));
    await assert.rejects(bau.bauen(ordner), /Unvollständige/);
    zurueck();
    for (const pfad of ['/home/test/x', '/root/Documents/x']) {
        zurueck = aendern('index.html', alt => alt.replace('</main>', pfad + '</main>'));
        await assert.rejects(bau.bauen(ordner), /pfadabhängige/);
        zurueck();
    }
    zurueck = aendern('app.mjs', alt => "import './fehlt.mjs';\n" + alt);
    await assert.rejects(bau.bauen(ordner), /fehlt\.mjs/);
    zurueck();
    assert.match(await bau.bauen(ordner, 'inline-source-map'), /sourceMappingURL=data:/);
});
