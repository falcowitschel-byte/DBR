import test from 'node:test';
import assert from 'node:assert/strict';
import {pruefen} from '../hydraulik/befund.mjs';
import {bad, beispiele, dach, leitung, panel, raum} from '../hydraulik/beispiele.mjs';
import {pumpendruck} from '../hydraulik/druck.mjs';
import {ventilPa, teilstueck, reibung, wasser, auftriebPa} from '../hydraulik/physik.mjs';
import {produktfall} from '../hydraulik/produktfall.mjs';

const nah = (a, b, tol = 1e-5) => assert.ok(Number.isFinite(a) && Math.abs(a-b) < tol, a + ' und ' + b);
const hat = (z, code) => z.hinweise.some(h => h.code === code);
const sum = a => a.reduce((x, y) => x + y, 0);

function einzeln() {
    const e = dach();
    e.raeume = [raum('Raum',20,800)];
    e.abschnitte = [];
    e.kreise = [panel('HK', 'Quelle', 'Raum', 3200, 'rest')];
    return e;
}

function bilanzen(z, e) {
    const g = z.gesamt;
    nah(g.bilanzfehler_w, 0);
    nah(g.bilanzfehler_kg_h, 0);
    nah(g.kg_h, sum(z.kreise.map(k => k.kg_h)));
    nah(g.waerme_w, g.kg_h * e.cp_wh_kgk * (g.vorlauf_c - (g.ruecklauf_c ?? g.vorlauf_c)));
    nah(g.waerme_w, g.rohr_w + g.heizflaechen_w + g.zusatz_w);
    nah(g.heizflaechen_w, sum(z.raeume.map(r => r.gedeckt_w - r.rohr_w)));
    for (const a of z.abschnitte) {
        nah(a.kg_h, sum(z.kreise.filter(k => k.weg.pfad.includes(a.id)).map(k => k.kg_h)));
        nah(a.hin.kg_h, a.zurueck.kg_h);
        nah(a.reibung_pa, a.hin.reibung_pa + a.zurueck.reibung_pa);
        nah(a.auftrieb_pa, auftriebPa(a.zurueck.rho_kg_m3 - a.hin.rho_kg_m3, a.hin.hoehe_m));
    }
}

function druck(z) {
    assert.ok(z.restfehler_pa <= 0.02);
    for (const k of z.kreise.filter(k => k.kg_h > 0)) {
        const weg = k.weg;
        const pa = z.gesamt.pumpe_pa + weg.auftrieb_pa;
        nah(pa, weg.reibung_pa + weg.drossel_pa, 0.02);
        if (!weg.gedrosselt) nah(weg.reserve_pa, 0, 0.02);
        if (k.deckel_kg_h !== null) assert.ok(k.kg_h < k.deckel_kg_h + 1e-5);
        const anstieg = weg.ventil_gesamt_pa - k.ventil_offen_pa + (weg.rtl_gesamt_pa ?? 0) - (k.rtl_offen_pa ?? 0);
        nah(anstieg, weg.drossel_pa);
        nah(ventilPa(k.kg_h, wasser(k.ein_c).rho, weg.kv_aequivalent), weg.ventil_gesamt_pa);
    }
}

for (const [id, e] of Object.entries(beispiele())) {
    test(id + ' · Wärme, Masse, Druck und unveränderte Eingabe bei beiden Betriebsweisen', () => {
        const vorher = structuredClone(e);
        for (const offen of [false,true]) {
            const z = pruefen(e, offen);
            bilanzen(z.betrieb, e);
            if (z.auslegung) bilanzen(z.auslegung, e);
            druck(z.betrieb);
        }
        assert.deepEqual(e, vorher);
    });
}

test('Dach, enger Weg. Sollstrom, lokaler Bedarf und erreichbarer Strom sind drei Werte', () => {
    const z = pruefen(dach());
    const k = z.betrieb.kreise[0];
    assert.ok(hat(z, 'DRUCK') && hat(z, 'DRUCKBEDARF'));
    assert.equal(k.weg.groesster_verlust, 'Steigleitung DG');
    nah(z.auslegung.kreise[0].kg_h, 215.58, 0.01);
    nah(z.auslegung.gesamt.druckbedarf_pa, 149570.65, 0.1);
    nah(k.soll_kg_h, 352.42, 0.01);
    nah(k.kg_h, 62.21, 0.01);
    nah(k.ein_c, 40.49, 0.01);
    nah(k.nutz_w, 837.63, 0.01);
    nah(k.koerper[0].vl_noetig_c, 48.86, 0.01);
    nah(k.koerper[0].norm_noetig_w, 11036.39, 0.01);
    assert.ok(!hat(z, 'TRANSPORT'));
});

test('Dach · Wassertransport, Druck und Heizflächengrenze unterscheiden', () => {
    const eng = pruefen(dach(6));
    assert.ok(hat(eng,'TRANSPORT'));
    nah(eng.betrieb.kreise[0].koerper[0].transportgrenze_w,769.83,.01);
    assert.equal(eng.betrieb.kreise[0].koerper[0].norm_noetig_w, null);
    let vorher = 0;
    for (let d=6; d<=16; d++) {
        const z = pruefen(dach(d));
        assert.ok(z.betrieb.kreise[0].nutz_w > vorher);
        vorher = z.betrieb.kreise[0].nutz_w;
    }
    const weit = pruefen(dach(16));
    assert.ok(!weit.fehlbetrag);
    nah(weit.auslegung.gesamt.druckbedarf_pa, 13472.49, .1);
    const kalt = pruefen(dach(16, 38));
    assert.equal(kalt.auslegung, null);
    assert.ok(hat(kalt,'HEIZFLAECHE') && kalt.fehlbetrag);
    assert.equal(kalt.betrieb.kreise[0].soll_kg_h, null);
});

test('Hydraulische Wechselwirkung mit dem unteren Zweig und eigener Rücklauf', () => {
    const e = dach();
    const normal = pruefen(e);
    const offen = pruefen(e, true);
    assert.ok(offen.betrieb.kreise[1].kg_h > normal.betrieb.kreise[1].kg_h);
    assert.ok(offen.betrieb.kreise[0].kg_h < normal.betrieb.kreise[0].kg_h);
    const a = e.abschnitte[1];
    a.zurueck = {...a.hin, di_mm: 6, kv_m3_h: 0.5};
    const klein = pruefen(e);
    assert.ok(klein.betrieb.kreise[0].kg_h < normal.betrieb.kreise[0].kg_h);
    const rohr = klein.betrieb.abschnitte.find(b => b.id === a.id);
    assert.ok(rohr.zurueck.armatur_pa > 0);
    assert.ok(rohr.zurueck.reibung_pa > rohr.hin.reibung_pa);
});

test('Keller, ebenerdiger und abwärts geführter Vorlauf unterscheiden sich nur im Auftrieb', () => {
    const z = [10,0,-10].map(hoehe_m => {
        const e = dach();
        e.abschnitte[0].hoehe_m = 0;
        e.abschnitte[1].hoehe_m = hoehe_m;
        return pruefen(e);
    });
    const m = z.map(a => a.betrieb.kreise[0].kg_h);
    assert.ok(m[0]>m[1] && m[1]>m[2]);
    const d = z.map(a => a.auslegung.kreise[0].weg.bedarf_pa);
    nah(d[0] + d[2], 2*d[1]);
    assert.ok(d[2]-d[0] < 2000, 'Keine statische Förderhöhe von zweimal zehn Metern');
});

test('Auftrieb kann bei Pumpendruck null zirkulieren. Ebene Einzelstrecke steht', () => {
    const e = einzeln();
    e.pumpe.dp_pa = 0;
    const z = pruefen(e);
    assert.ok(hat(z,'STILLSTAND'));
    assert.equal(z.betrieb.gesamt.ruecklauf_c, null);
    assert.equal(z.betrieb.kreise[0].kg_h, 0);
    assert.equal(z.betrieb.gesamt.waerme_w, 0);
    const auftrieb = dach(16);
    auftrieb.pumpe.dp_pa = 0;
    const a = pruefen(auftrieb);
    assert.ok(a.betrieb.kreise[0].kg_h > 0);
    druck(a.betrieb);
});

test('Direkte Zweirohrarmatur und zusätzliche Heizkörperdrossel in Reihe', () => {
    const e = einzeln();
    e.kreise[0].kv_hk_m3_h = .4;
    const z = pruefen(e, true);
    const k = z.betrieb.kreise[0];
    nah(k.koerper[0].hk_pa, 12000);
    nah(k.ventil_offen_pa, 3000);
    nah(k.weg.reserve_pa, 0);
    nah(k.l_h, 1000 * 0.8 * Math.sqrt(0.03 * 1000 / wasser(e.vorlauf_c).rho));
});

test('Pumpenkennlinie mit Endpunkt, Leistungsgrenze, Durchflussregler und Drossel', () => {
    const e = einzeln();
    e.pumpe = {beleg:'Versuch',kennlinie:[[0,10000],[60,4000],[80,0]]};
    nah(pumpendruck(e.pumpe,30),7000);
    assert.equal(pumpendruck(e.pumpe,81),null);
    assert.ok(hat(pruefen(e),'DRUCKBEDARF'));
    e.pumpe.kennlinie.at(-1)[0] = 70;
    const z = pruefen(e);
    assert.ok(hat(z,'PUMPENBEREICH'));
    const g = z.betrieb.gesamt;
    assert.ok(g.l_h < 70);
    nah(g.pumpe_pa, pumpendruck(e.pumpe,g.l_h));
    e.kreise[0].max_l_h = 10;
    e.kreise[0].ventil_max_pa = 5000;
    const t = pruefen(e);
    nah(t.betrieb.gesamt.l_h, 10);
    assert.ok(hat(t,'MENGENGRENZE') && hat(t,'VENTILDRUCK') && t.sperre);
});

test('Nullbedarf sperrt den geregelten Zweig vollständig', () => {
    const e = einzeln();
    e.raeume[0].last_w = 0;
    const z = pruefen(e);
    assert.equal(z.betrieb.gesamt.kg_h, 0);
    assert.equal(z.betrieb.gesamt.ruecklauf_c, null);
    assert.equal(z.betrieb.kreise[0].weg.kv_aequivalent, null);
    assert.ok(!z.fehlbetrag);
});

test('Wärmeübertragung der Leitung mit exponentieller Abkühlung und getrennten Raumzuordnungen', () => {
    const t = teilstueck(leitung(14, 12, 8, .26, 19),80,55,1.16,0);
    nah(t.aus_c, 19 + 36 * Math.exp(-.26*12/(80*1.16)));
    nah(t.abgabe_w,80*1.16*(55-t.aus_c));
    const e = bad();
    Object.assign(e.abschnitte[1].hin,{in_raum:'Bad', umgebung_c:24});
    const z = pruefen(e).betrieb;
    const r = z.raeume[0];
    nah(r.rohr_w, z.abschnitte.find(a => a.id === 'Badabzweig').rohrabgabe_w);
    nah(r.rohr_w + r.heizflaechen_w, 1007);
    assert.ok(r.rohr_w > 0 && r.rohr_w < z.gesamt.rohr_w);
});

test('Darcy-Weisbach laminar, Übergang stetig, Colebrook-White implizit', () => {
    assert.equal(reibung(0,0), 0);
    nah(reibung(1000,.01),.064);
    for (const grenze of [2300,4000]) nah(reibung(grenze-.0001,.02),reibung(grenze+.0001,.02),1e-7);
    for (const re of [4000, 10000, 1e6, 1e8]) {
        for (const rau of [0,.001,.04]) {
            const x = 1/Math.sqrt(reibung(re,rau));
            nah(x + 2 * Math.log10(rau/3.7 + 2.51*x/re), 0, 1e-9);
        }
    }
});

test('Kennfeldpunkte der Produkttabelle, kein Extrapolieren', () => {
    const e = produktfall();
    const k = pruefen(e).betrieb.kreise;
    assert.deepEqual(k.map(z => Math.round(z.nutz_w)), [305,420,310]);
    for (const z of k) {
        nah(z.ein_c,35);
        nah(z.aus_c,28);
        assert.equal(z.koerper[0].grenze_w, null);
    }
    assert.throws(() => pruefen(e,true),/außerhalb/);
    e.kreise[0].ziel_w = e.raeume[0].last_w = 290;
    nah(pruefen(e).betrieb.kreise[0].aus_c, 26.875);
    e.kreise[0].ziel_w = e.raeume[0].last_w = 200;
    assert.throws(() => pruefen(e), /Lastanteil/);
});
