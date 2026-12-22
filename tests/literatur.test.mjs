import test from 'node:test';
import assert from 'node:assert/strict';
import {referenzen} from '../hydraulik/referenzen.mjs';
import {abgabe, bedarf, grenze, logMittel, teilstueck, ventilPa, wasser} from '../hydraulik/physik.mjs';
import {leitung} from '../hydraulik/beispiele.mjs';

const {teil1, teil2, teil3, praxis} = referenzen();

test('Teil 1, PDF 7. Örtlich 35 % und 65 % mit vollständiger Rückmischung', () => {
    assert.equal(Math.round(teil1.kg_h), 229);
    assert.equal(Math.round(teil1.hk_kg_h), 80);
    assert.equal(Math.round(teil1.bypass_kg_h), 149);
    assert.deepEqual(teil1.werte.map(z => Math.round(z.misch_c)), [66, 63, 59, 55]);
    assert.equal(Math.round(teil1.werte[0].aus_c), 59);
    assert.equal(Math.round(teil1.werte[0].norm_mit_tabellenfaktor_w), 1686);
    // Die vierte Tabellenzeile ist mit dem dort angegebenen Faktor nicht reproduzierbar.
    assert.equal(teil1.werte[3].tabelle_w, 2425);
    assert.equal(Math.round(teil1.werte[3].norm_mit_tabellenfaktor_w), 2452);
});

test('Teil 2, PDF 1–3 und 5/8. Wechsel auf 50 % und geänderte Ringspreizungen', () => {
    assert.equal(Math.round(teil2.ursprung_kg_h), 167);
    assert.equal(teil2.hk_gerundet_kg_h, 83.5);
    assert.equal(teil2.rl_hk_c.toFixed(1), '100.5');
    assert.equal(teil2.faktor.toFixed(3), '1.596');
    assert.equal(Math.round(teil2.soll_norm_w), 579);
    assert.equal(Math.round(teil2.angehoben_kg_h), 192);
    assert.equal(Math.round(teil2.abgesenkt_kg_h), 157);
    assert.ok(teil2.vorher_w < teil2.nachher_w && teil2.nachher_w < teil2.ziel_w);
});

test('Teil 3, PDF 3/4 und 10. Auftrieb und ungedämmte Leitungen', () => {
    assert.equal((teil3.auftrieb_pa / 100).toFixed(2), '4.21');
    assert.equal((teil3.keller_pa / 100).toFixed(2), '164.69');
    assert.equal((teil3.dach_pa / 100).toFixed(2), '173.11');
    assert.deepEqual(teil3.abgabe_w.map(q => Math.round(q * 10)), [604, 389, 381, 297, 179]);
    assert.equal(Math.round(teil3.gesamt_w), 185);
    assert.equal(Math.round(teil3.restlast_w), 815);
});

test('Heße, Abschn. 5.4.2, SHK 456.3 und Glaesmann 6.28', () => {
    assert.equal(praxis.hesse_halb_prozent.toFixed(1), '77.3');
    assert.equal(praxis.hesse_doppelt_prozent.toFixed(1), '116.2');
    assert.equal(Math.round(praxis.shk_zeta_pa), 154);
    assert.equal(praxis.glaesmann.v_m_s.toFixed(2), '0.65');
    assert.equal(praxis.glaesmann.pa_m.toFixed(1), '214.7');
    assert.equal(praxis.glaesmann.tabelle_pa_m, 209);
});

test('Dichte, Massen- und Volumenstrom bleiben getrennt. kv-Druck in Pa', () => {
    assert.ok(Math.abs(wasser(20).rho - 998.2) < 0.1);
    assert.ok(Math.abs(wasser(70).rho - 977.8) < 0.2);
    assert.equal(ventilPa(100, 1000, 0.5), 4000);
    const t = teilstueck(leitung(12, 4, 2), 100, 70, 1.163, 0);
    assert.ok(t.l_h > 102 && t.l_h < 103);
    assert.ok(Math.abs(t.zeta_pa - t.rho_kg_m3 * t.v_m_s ** 2) < 1e-8);
});

test('Kennlinie bei 75/65/20 und 90/70/20. Endliche Grenzleistungen', () => {
    assert.equal(logMittel(55, 45).toFixed(3), '49.833');
    assert.equal(logMittel(70, 50).toFixed(2), '59.44');
    assert.equal(logMittel(15, 15), 15);
    assert.equal(logMittel(15, 0), 0);
    const k = {innen: 20, k: 784 / logMittel(55, 45) ** 1.26, n: 1.26, faktor: 1};
    assert.equal(grenze(k, 55).toFixed(2), '502.31');
    assert.equal(bedarf(k, 55, 1290.705, 1.164), null);
    assert.equal(bedarf(k, 55, grenze(k, 55), 1.164), null);
    assert.ok(abgabe(k, 55, 528, 1.164).w < 503);
});

test('Wärmebilanz und Rückrechnung über mehrere Größenordnungen', () => {
    for (const n of [1, 1.01, 1.3, 1.8, 2]) {
        for (const m of [0.02, 0.1, 1, 10, 50, 100, 300, 1000, 5000]) {
            const k = {innen: 21, k: 500 / 10 ** n, n, faktor: 1.15};
            const z = abgabe(k, 50, m, 1.16);
            assert.ok(z.tr >= 21 && z.tr < 50);
            assert.ok(Math.abs(z.w * 1.15 - m * 1.16 * (50 - z.tr)) < 1e-7);
            assert.ok(Math.abs(bedarf(k, 50, z.w, 1.16) / m - 1) < 1e-8);
        }
    }
});

test('Teil 2 · Alle elf Lastvorgaben in Strömungsrichtung und sieben Beschriftungen im Bild 5',()=>{
    for (const {stationen,ruecklauf_c,kg_h} of teil2.kettensoll) {
        assert.equal(stationen.length,11);
        assert.equal(stationen.reduce((q,h)=>q+h.last_w,0),8146);
        assert.ok(Math.abs(stationen.at(-1).misch_c-ruecklauf_c)<1e-10);
        assert.ok(Math.abs(kg_h*1.163*(110-ruecklauf_c)-8146)<1e-9);
        for (const h of stationen) assert.ok(Math.abs((h.ein_c-h.aus_c)*kg_h*.5*1.163-h.last_w)<1e-8);
    }
    const werte=teil2.kettensoll[0].stationen.filter(h=>h.bild5_w);
    assert.equal(werte.length,7);
    for(const z of werte) assert.ok(Math.abs(z.norm_noetig_w-z.bild5_w)<1);
});
