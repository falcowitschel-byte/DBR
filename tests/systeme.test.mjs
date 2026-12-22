import test from 'node:test';
import assert from 'node:assert/strict';
import {pruefen} from '../hydraulik/befund.mjs';
import {bad, dach, einrohrBeispiel, estrich, flaechen, mischhaus} from '../hydraulik/beispiele.mjs';
import {produktfall} from '../hydraulik/produktfall.mjs';
import {logMittel, ventilPa, wasser} from '../hydraulik/physik.mjs';
import {effektiveStation} from '../hydraulik/ring.mjs';
import {fjvr} from '../hydraulik/rtl.mjs';
import {katalogAbgleich, zuordnen} from '../hydraulik/katalog.mjs';

const nah = (a, b, tol = .00001) => assert.ok(Number.isFinite(a) && Math.abs(a-b) < tol, a + ' und ' + b);
const hat = (z, code) => z.hinweise.some(h => h.code === code);
const sum = a => a.reduce((x, y) => x + y, 0);

test('Bad · RTL-Kreis liegt parallel zum Flachheizkörper. Raumlast bleibt einmal erhalten', () => {
    const e = bad();
    const z = pruefen(e);
    const [hk, boden] = z.betrieb.kreise;
    const r = z.betrieb.raeume[0];
    const strang = z.betrieb.abschnitte.find(a => a.id === 'Badabzweig');
    nah(strang.kg_h, hk.kg_h + boden.kg_h);
    nah(strang.zurueck.ein_c, (hk.kg_h * hk.aus_c + boden.kg_h * boden.aus_c)/strang.kg_h);
    nah(hk.ein_c,boden.ein_c);
    nah(boden.aus_c,32);
    nah(boden.nutz_w,334.42,.01);
    nah(boden.kg_h,24.81,.01);
    nah(boden.rtl_ziel_kg_h,400*1.1/(1.163*(boden.ein_c-32)));
    assert.ok(boden.rtl_ziel_kg_h > boden.kg_h);
    nah(hk.ziel_w,1007-boden.nutz_w);
    nah(boden.zusatz_w,.1*boden.nutz_w);
    nah(r.gedeckt_w,1007);
    assert.ok(hat(z,'RTL_LIMIT') && hat(z,'BODEN_STROM') && hat(z,'OBERFLAECHE_OFFEN'));
    assert.equal(boden.weg.drossel_ort, 'RTL');
    nah(ventilPa(boden.kg_h,wasser(boden.aus_c).rho,boden.weg.rtl_kv_aequivalent),boden.weg.rtl_gesamt_pa);
    nah(boden.weg.ventil_gesamt_pa, boden.ventil_offen_pa);
});

test('Zwei RTL-Schleifen, zwei Restheizkörper unterschiedlicher Größe und eine Raumlast', () => {
    const e = bad();
    const [hk, boden] = e.kreise;
    e.kreise.push({...structuredClone(hk),id:'Rest 2', norm_w:1500},
        {...structuredClone(boden),id:'Schleife 2',ziel_w:150});
    const z = pruefen(e);
    const [a,b,,c,d] = z.betrieb.kreise;
    nah(a.ziel_w, 2*c.ziel_w);
    nah(b.nutz_w + d.nutz_w + a.nutz_w + c.nutz_w, 1007);
    assert.equal(b.regelung,'RTL');
    assert.equal(d.regelung,'Last');
    assert.ok(d.aus_c < 32);
    nah(d.weg.rtl_gesamt_pa,d.rtl_offen_pa);
});

test('Vorlauf am oder unter dem RTL-Sollwert erzwingt keine negative Spreizung', () => {
    const e = bad();
    e.vorlauf_c = 31;
    const z = pruefen(e);
    const k = z.betrieb.kreise[1];
    assert.equal(k.rtl_kg_h, null);
    assert.equal(k.rtl_ziel_kg_h, null);
    assert.ok(k.aus_c < k.ein_c && k.aus_c < 32 && k.nutz_w > 0);
    assert.ok(z.fehlbetrag);
});

test('Ein versorgter Raum kann trotzdem wegen Übertemperatur, Druck oder Aufbau gesperrt sein', () => {
    const e = bad();
    e.quellenmaximum_c = 65;
    const k = e.kreise[1];
    k.oberflaeche = {max_c:33, spitzenzuschlag_k:3, beleg:'Muster'};
    k.q_grenz_w_m2 = 60;
    k.laenge_max_m = 48;
    k.rtl = {soll_c:32, umgebung_c:34, kv_m3_h:.68, max_pa:10000, beleg:'Muster'};
    const z = pruefen(e);
    assert.ok(z.sperre && !z.fehlbetrag);
    for (const code of ['VORLAUF','OBERFLAECHE','LAENGE','FUEHLER','FLAECHENGRENZE','RTL_DRUCK','SCHLIESSDRUCK']) {
        assert.ok(hat(z,code), code);
    }
    assert.ok(!hat(z,'OBERFLAECHE_OFFEN'));
});

test('FJVR · Fühler und Gehäuse sind zusammen zu prüfen', () => {
    nah(fjvr('003L1009','003L1070',60,21).kv_m3_h,.39);
    nah(fjvr('003L1014','003L1040',38,21).kv_m3_h,.9);
    assert.throws(() => fjvr('003L1014','003L1040',51,21),/Fühler/);
    const e = bad();
    e.kreise[1].rtl.kv_m3_h = .7;
    assert.throws(() => pruefen(e), /Kvs/);
    delete e.kreise[1].rtl.gehaeuse;
    assert.throws(() => pruefen(e), /Gehäuse/);
});

test('Eigene Flächenkennlinien für zwei Fußbodenkreise, Wand und Decke', () => {
    const e = flaechen();
    e.kreise[2].oberflaeche = {max_c:35,spitzenzuschlag_k:1,alpha_w_m2k:8,beleg:'Beispiel'};
    const z = pruefen(e).betrieb;
    assert.equal(z.kreise.length,4);
    const [a,b,c,d] = z.kreise.map(k => k.koerper[0]);
    nah(a.nutz_w+b.nutz_w,1170);
    nah(a.oberflaeche_mittel_c,20+(620/12/8.92)**(1/1.1));
    nah(c.oberflaeche_oben_c,21+460/9/8);
    assert.equal(d.oberflaeche_mittel_c,null);
    nah(z.gesamt.heizflaechen_w,2120);
    nah(z.gesamt.zusatz_w,212);
    assert.ok(z.gesamt.waerme_w>2332);
});

test('Typ A · Leistung, Grenzkurve und unterer Verlustweg auf getrennten Seiten der Energiebilanz', () => {
    const e = estrich();
    const z = pruefen(e);
    const k = z.betrieb.kreise[0];
    const a = k.koerper[0].aufbaurechnung;
    const kh = 6.7 * (1/10.8+.045) / (1/10.8+.0375+.05) / (1.188*1.034);
    nah(a.kh_w_m2k,kh);
    nah(a.dt_grenz_k * kh, 76.3 * a.dt_grenz_k**.076);
    nah(k.nutz_w,10 * kh * logMittel(k.ein_c-20,k.aus_c-20));
    nah(k.zusatz_w, (.1801*k.nutz_w + 50)/1.54);
    nah(z.betrieb.gesamt.waerme_w, k.nutz_w+k.zusatz_w);
    assert.ok(z.fehlbetrag && z.betrieb.raeume[0].last_w === 580);
    nah(z.auslegung.kreise[0].nutz_w,580);
    e.kreise[0].aufbau.unten_c=20;
    const gleich = pruefen(e).betrieb.kreise[0];
    nah(gleich.zusatz_w,gleich.nutz_w*.1801/1.54);
    assert.ok(gleich.nutz_w > k.nutz_w);
});

test('Typ A · Stützstellen, Bodenbelag und hydr. Grenzfall', () => {
    const e = estrich();
    const k = e.kreise[0];
    for (const abstand of [100,150,200]) {
        k.aufbau.abstand_mm=abstand;
        let letzte = Infinity;
        for (const r of [0,.05,.1,.15]) {
            k.aufbau.belag_m2k_w = r;
            const h = pruefen(e).betrieb.kreise[0].koerper[0];
            assert.ok(h.aufbaurechnung.kh_w_m2k < letzte);
            letzte = h.aufbaurechnung.kh_w_m2k;
        }
    }
    k.aufbau.abstand_mm=125;
    assert.throws(() => pruefen(e),/Stützstellen/);
    k.aufbau.abstand_mm=100;
    k.max_l_h=.5;
    const z = pruefen(e);
    assert.ok(hat(z,'WAERME_UNTEN') && z.sperre);
    nah(z.betrieb.gesamt.heizflaechen_w,0);
});

test('Ring · Teilstrom und Bypass, Wiedervereinigung, Auskühlung und lokale Rohrgutschrift', () => {
    const e = einrohrBeispiel();
    const z = pruefen(e).betrieb;
    const k = z.kreise[0];
    nah(k.kg_h, 4000/(1.163*15));
    assert.ok(sum(k.koerper.map(h => h.anteil_max)) > 1);
    for (const [i,h] of k.koerper.entries()) {
        nah(h.kg_h + h.bypass_kg_h,k.kg_h);
        nah(h.misch_c, (h.kg_h*h.aus_c + h.bypass_kg_h*h.ein_c)/k.kg_h);
        nah(h.misch_c,k.teile[i+1].ein_c);
        nah(k.teile[i].aus_c,h.ein_c);
        nah(h.nutz_w + k.teile[i+1].abgabe_w,z.raeume[i].last_w);
        assert.ok(h.anteil>0 && h.anteil<=.35);
    }
    nah(k.nutz_w+k.rohrabgabe_w,z.gesamt.waerme_w);
    nah(k.nutz_w+z.gesamt.davon_im_raum_w,4000);
    assert.ok(z.gesamt.waerme_w>4000);
});

test('RA-KE · zusätzlicher Widerstand nur im Heizkörperzweig', () => {
    const e = einrohrBeispiel();
    const h = e.kreise[0].stationen[0];
    Object.assign(h,{armatur:'RA-KE',station_kv:2.5,station_max_pa:60000});
    const vorher = pruefen(e,true).betrieb.kreise[0].koerper;
    nah(vorher[0].anteil,0.35);
    h.kv_hk_m3_h=.875;
    const a = effektiveStation(h);
    const kv = .875 / Math.sqrt(2);
    nah(a.station_kv,1.625+kv);
    nah(a.anteil_max,kv/(kv+1.625));
    const nachher = pruefen(e,true).betrieb.kreise[0].koerper;
    nah(nachher[0].anteil,a.anteil_max);
    nah(nachher[0].station_pa,2*nachher[0].hk_pa);
    assert.ok(nachher[0].nutz_w < vorher[0].nutz_w);
    assert.ok(nachher[1].ein_c > vorher[1].ein_c);
    h.anteil_max=.5;
    assert.throws(() => pruefen(e), /RA-KE/);
});

test('Volldurchfluss im ersten Körper verändert alle Folgegeräte', () => {
    const e = einrohrBeispiel();
    const vor = pruefen(e).betrieb.kreise[0];
    e.kreise[0].stationen[0].anteil_max = 1;
    const k = pruefen(e).betrieb.kreise[0];
    assert.equal(k.koerper[0].bypass_kg_h, 0);
    nah(k.koerper[0].aus_c, k.koerper[0].misch_c);
    assert.ok(k.koerper[1].ein_c < vor.koerper[1].ein_c);
});

test('Ein gemeinsames System. Pumpenbetrieb koppelt alle fünf Arten', () => {
    const e = mischhaus();
    const z = pruefen(e).betrieb;
    assert.deepEqual(new Set(z.kreise.map(k=>k.art)), new Set(['boden','wand','decke','einrohr','heizkoerper']));
    assert.ok(z.kreise.some(k=>k.regelung === 'RTL'));
    const k = z.kreise.at(-1);
    assert.ok(k.kg_h < k.ringvorgabe_kg_h);
    nah(k.kg_h,302.1,.1);
    nah(z.abschnitte.find(a=>a.id==='Stamm').kg_h,z.gesamt.kg_h);
    assert.ok(pruefen(e,true).fehlbetrag);
});

test('VDI 3805 Blatt 6 Seite 25 · Systemrücklauf und Ist-Rücklauf getrennt prüfen', () => {
    const e = dach(6,55);
    e.system_rl_c=45;
    const h = e.kreise[0];
    h.norm_w=1200;
    h.min_prozent=40;
    const z = pruefen(e);
    const m = z.betrieb.kreise[0].koerper[0].mindeststrom;
    nah(m.system_prozent,51.073,.001);
    assert.equal(Math.round(m.system_w),613);
    assert.equal(m.vergleich,'erreicht');
    assert.ok(hat(z,'MINIMUM_BETRIEB') && !hat(z,'MINIMUM_SYSTEM'));
    e.system_rl_c=35;
    assert.ok(hat(pruefen(e),'MINIMUM_SYSTEM'));
    delete e.system_rl_c;
    assert.ok(hat(pruefen(e),'MINIMUM_OFFEN'));
});

test('Katalogzuordnung schützt Bezugsdaten und ändert keinen Leitungswiderstand', () => {
    const p = {quelle:'Test',schluessel:'001',hinweis:'Korrekturprobe',norm_w:1550,n:1.28,min_prozent:20};
    const e = dach(), h = e.kreise[0];
    zuordnen(h,p);
    nah(h.ventil_kv,.8);
    assert.equal(h.katalog.norm_w,1550);
    assert.deepEqual(katalogAbgleich(e,[p]),[]);
    assert.equal(katalogAbgleich(e,[]).length,1);
    assert.ok(hat(pruefen(e),'KATALOG'));
    h.norm_w = 1600;
    assert.throws(() => pruefen(e),/Katalogbezug/);
});

test('Unklare oder falsche Eingaben dürfen keine Rechnung ergeben', () => {
    for (const [muster,fehler] of [
        [e => {e.kreise[1].ziel_w=1008;}, /Lastanteil/],
        [e => {e.kreise[1].rtl.soll_c = '';}, /RTL-Sollwert/],
        [e => {delete e.kreise[1].grenzbeleg;}, /Nachweis/],
        [e => {delete e.kreise[1].zusatz_prozent;}, /zusätzliche/],
        [e => {e.kreise[1].art='wand';}, /RTL/],
        [e => {e.kreise[0].bezug_c=[65,75,20];}, /Vorlauf/],
        [e => {e.kreise[0].ziel_w=1007;}, /Summe/],
        [e => {e.kreise[0].von='fehlend';}, /unbekannt/],
        [e => {e.abschnitte[1].von='Badabzweig';}, /zyklisch/],
        [e => {e.abschnitte[0].hin.in_raum='Bad';}, /Wärmezuordnung/],
        [e => {e.abschnitte[0].hin.di_mm=null;}, /Innendurchmesser/],
        [e => {e.abschnitte[0].hin.rauheit_mm=-1;}, /Rauheit/],
        [e => {e.kreise[1].id=e.kreise[0].id;}, /doppelt/],
        [e => {e.kreise[0].id='__proto__';}, /ungültig/],
        [e => {e.raeume[0].last_w=Infinity;}, /Heizlast/],
        [e => {e.pumpe.dp_kpa=7;}, /unbekannte/],
        [e => {e.pumpe.kennlinie=[[0,5000],[100,0]];}, /Kennlinie|kennlinie/],
        [e => {e.pumpe={kennlinie:[[0,1000],[100,2000],[300,0]],beleg:'x'};}, /steigen/],
        [e => {e.quellenmaximum_c=36;}, /möglicher/],
    ]) {
        const e = bad();
        muster(e);
        assert.throws(() => pruefen(e),fehler);
    }
    const a = einrohrBeispiel();
    a.kreise[0].davor.hoehe_m=2;
    assert.throws(() => pruefen(a),/Höhen/);
    const b = produktfall();
    b.vorlauf_c=34;
    assert.throws(() => pruefen(b),/Produkttabelle/);
});
