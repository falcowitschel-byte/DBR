import test from 'node:test';
import assert from 'node:assert/strict';
import {pruefen} from '../hydraulik/befund.mjs';
import {bad, dach, einrohrBeispiel, einrohrRohre} from '../hydraulik/beispiele.mjs';
import {rohrU, ventilPa, wasser} from '../hydraulik/physik.mjs';
import {pruefwerte} from './stichproben.mjs';

const nah = (a, b, tol = 1e-5) => assert.ok(Number.isFinite(a) && Math.abs(a - b) < tol, a + ' und ' + b);
const hat = (z, code) => z.hinweise.some(h => h.code === code);
const teil = (k, h, ort) => k.teile.find(t => t.name === h.id + ' · ' + ort);

test('Anschluss aus Rohrstücken · Masse, Mischung, Wärme und Druck beider Wege', () => {
    const e = einrohrRohre();
    for (const offen of [false, true]) {
        const z = pruefen(e, offen);
        pruefwerte(z);
        const k = z.betrieb.kreise[0];
        for (const [i, h] of k.koerper.entries()) {
            const [hin, rueck, by] = ['zum Heizkörper', 'vom Heizkörper', 'Bypass'].map(o => teil(k, h, o));
            nah(h.kg_h + h.bypass_kg_h, k.kg_h);
            nah(h.misch_c * k.kg_h, h.kg_h * rueck.aus_c + h.bypass_kg_h * by.aus_c);
            nah(hin.aus_c, h.ein_c);
            nah(rueck.ein_c, h.aus_c);
            // Eigene Druckbilanz zwischen den T-Stücken. Wasser fällt im Heizkörper 0,5 m.
            const sinkt = 9.81 * (1000 - wasser((h.ein_c + h.aus_c) / 2).rho) * -.5;
            const wegHk = hin.reibung_pa - hin.auftrieb_pa + h.zweigventil_pa - sinkt + rueck.reibung_pa - rueck.auftrieb_pa;
            nah(wegHk, by.reibung_pa - by.auftrieb_pa, .001);
            nah(h.station_pa - h.station_auftrieb_pa, wegHk, .001);
            nah(h.zweigventil_offen_pa, ventilPa(h.kg_h, wasser(h.ein_c).rho, .9));
            const r = z.betrieb.raeume[i];
            nah(r.rohr_w, [hin, rueck, by, k.teile.find(t => t.name === 'nach ' + h.id)].reduce((s, t) => s + t.abgabe_w, 0));
            if (!offen) nah(r.gedeckt_w, r.last_w, .001);
        }
        assert.ok(!hat(z, 'ZWEIGDRUCK'));
    }
});

test('Grenzfall · nur Armaturenwiderstände ergeben das bisherige Modell mit festem Bypassanteil', () => {
    const neu = einrohrBeispiel(), alt = einrohrBeispiel();
    for (const e of [neu, alt]) {
        delete e.kreise[0].ring_kg_h;
        for (const h of e.kreise[0].stationen) {
            h.anteil_max = .35;
            h.station_kv = 2.4;
        }
    }
    const leer = () => ({di_mm: 60, laenge_m: .001, rauheit_mm: 0, zeta: 0, u_w_mk: 0, hoehe_m: 0});
    for (const h of neu.kreise[0].stationen) {
        delete h.anteil_max;
        delete h.station_kv;
        h.anschluss = {hin: leer(), zurueck: leer(), bypass: {...leer(), kv_m3_h: 2.4 * .65},
            hk_hoehe_m: 0, ventil_kv: 2.4 * .35, beleg: 'Grenzfall'};
    }
    for (const offen of [false, true]) {
        const [a, b] = [neu, alt].map(e => pruefen(e, offen).betrieb.kreise[0]);
        nah(a.kg_h, b.kg_h, .01);
        for (const [i, h] of a.koerper.entries()) {
            const g = b.koerper[i];
            nah(h.anteil_max, .35, .0005);
            for (const f of ['kg_h', 'nutz_w', 'aus_c', 'misch_c']) nah(h[f], g[f], .15);
            nah(h.station_pa / g.station_pa, 1, .002);
        }
    }
});

test('Station ohne Last bleibt in beiden Modellen geschlossen, auch bei geöffneten Ventilen', () => {
    for (const e of [einrohrRohre(), einrohrBeispiel()]) {
        e.raeume[1].last_w = 0;
        e.kreise[0].stationen[1].ziel_w = 0;
        for (const offen of [false, true]) {
            const z = pruefen(e, offen);
            const h = z.betrieb.kreise[0].koerper[1];
            assert.equal(h.kg_h, 0);
            assert.equal(h.nutz_w, 0);
            nah(h.bypass_kg_h, z.betrieb.kreise[0].kg_h);
            assert.ok(!hat(z, 'ZWEIGDRUCK'));
        }
    }
});

test('Auftrieb gegen die Fließrichtung · Rückströmung wird gesperrt statt gerechnet', () => {
    const e = einrohrRohre();
    const h = e.kreise[0].stationen[0];
    // Heißer Bypass steigt 2 m, daneben steht die ausgekühlte Säule im Heizkörperweg.
    Object.assign(h.anschluss.hin, {laenge_m: 3, hoehe_m: 1});
    h.anschluss.hk_hoehe_m = .5;
    h.anschluss.zurueck.hoehe_m = .5;
    Object.assign(h.anschluss.bypass, {laenge_m: 2, hoehe_m: 2, di_mm: 40});
    Object.assign(h.danach, {laenge_m: 5, hoehe_m: h.danach.hoehe_m - 2.5});
    const z = pruefen(e, true);
    assert.ok(z.sperre && hat(z, 'ZWEIGDRUCK'));
    assert.equal(z.betrieb.kreise[0].koerper[0].kg_h, 0);
});

test('Größerer Heizkörperwiderstand senkt den Teilstrom, engerer Bypass hebt ihn', () => {
    const anteil = aendern => {
        const e = einrohrRohre();
        aendern(e.kreise[0].stationen[0].anschluss);
        return pruefen(e, true).betrieb.kreise[0].koerper[0].anteil;
    };
    const basis = anteil(() => {});
    assert.ok(anteil(a => {a.ventil_kv = .3;}) < basis);
    assert.ok(anteil(a => {a.bypass.di_mm = 9; a.bypass.rohrwand.wand_mm = 4.1;}) > basis);
});

test('Wärmedurchgang aus Rohrwand und Dämmung', () => {
    // Von Hand: Ri = 1/(1000*0,016*π), Rw = ln(18/16)/(2π*380), Rd = ln(58/18)/(2π*0,035), Ra = 1/(10*0,058*π)
    const hand = 1 / (1 / (1000 * .016 * Math.PI) + Math.log(18 / 16) / (2 * Math.PI * 380) +
        Math.log(58 / 18) / (2 * Math.PI * .035) + 1 / (10 * .058 * Math.PI));
    nah(rohrU(.016, .018, 380, 1000, 10, .02, .035), hand, 1e-12);
    const e = dach();
    const r = e.abschnitte[1].hin;
    delete r.u_w_mk;
    r.di_mm = 16;
    r.rohrwand = {wand_mm: 1, lambda_w_mk: 380, alpha_i: 1000, alpha_a: 10, daemm_mm: 20, daemm_lambda_w_mk: .035, beleg: 'Test'};
    const vorher = structuredClone(e);
    const z = pruefen(e).betrieb.abschnitte.find(a => a.id === 'Steigleitung DG');
    nah(z.hin.u_w_mk, hand, 1e-12);
    nah(z.zurueck.u_w_mk, hand, 1e-12);
    assert.deepEqual(e, vorher);
    delete r.rohrwand.daemm_mm;
    delete r.rohrwand.daemm_lambda_w_mk;
    assert.ok(pruefen(e).betrieb.abschnitte.find(a => a.id === 'Steigleitung DG').hin.u_w_mk > 2 * hand);
});

test('Unvollständige Rohr- und Anschlussdaten ergeben keine Rechnung', () => {
    const st = e => e.kreise[0].stationen[0];
    for (const [stoeren, grund] of [
        [e => {st(e).anschluss.bypass.hoehe_m = 0;}, /übereinstimmen/],
        [e => {st(e).anschluss.ventil_kv = null;}, /Heizkörperventil/],
        [e => {st(e).anteil_max = .35;}, /unbekannte Felder anteil_max/],
        [e => {st(e).anschluss.hin.u_w_mk = 1;}, /direkt oder aus der Rohrwand/],
        [e => {st(e).anschluss.hin.rohrwand.daemm_mm = 20;}, /Dämmung/],
        [e => {st(e).anschluss.hin.rohrwand.beleg = '';}, /Quelle/],
        [e => {st(e).danach.hoehe_m -= .1;}, /Höhen im Ring/],
    ]) {
        const e = einrohrRohre();
        stoeren(e);
        assert.throws(() => pruefen(e), grund);
    }
    const b = bad();
    delete b.abschnitte[0].hin.u_w_mk;
    assert.throws(() => pruefen(b), /Wärmedurchgang/);
});
