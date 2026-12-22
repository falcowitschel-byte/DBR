import test from 'node:test';
import assert from 'node:assert/strict';
import {bad,dach,flaechen,abschnitt,leitung,mischhaus} from '../hydraulik/beispiele.mjs';
import {csv,tabellen} from '../hydraulik/export.mjs';
import {importieren,lesen} from '../hydraulik/import.mjs';
import {pruefen} from '../hydraulik/befund.mjs';
import {variante,vergleich} from '../hydraulik/vergleich.mjs';
import {ventileLesen,einstellen,ventilAbgleich,stufe} from '../hydraulik/thermostat.mjs';
import {katalogLesen} from '../hydraulik/katalog.mjs';
import {dezimal} from '../ui/dom.mjs';

const synthetisch={id:'DAN11A001000015001',bezeichnung:'Testarmatur',gruppe:'Thermostat',beleg:'Probe',
    max_pa:60000,max_c:85,werte:[[1,'N',.43,.9,20000],[2,'N',.73,.9,20000],[2,'7',.52,.63,17000]]};

test('Eine Raumlast mit eigener RTL-Regelung. Ohne zusätzliche Armatur erfolgt keine Lastdrosselung',()=>{
    const e=bad();
    const k=e.kreise[1];
    k.ziel_w=150;
    const mit=pruefen(e).betrieb.kreise[1];
    assert.ok(Math.abs(mit.nutz_w-150)<1e-5);
    k.nur_rtl=true;
    assert.throws(()=>pruefen(e),/zweite Armatur/);
    delete k.ventil_kv;
    const z=pruefen(e);
    const b=z.betrieb.kreise[1];
    assert.equal(b.weg.ventil_gesamt_pa,null);
    assert.equal(b.weg.kv_aequivalent,null);
    assert.equal(b.ventil_offen_pa,0);
    assert.equal(b.weg.drossel_ort,'RTL');
    assert.ok(b.nutz_w>330 && b.nutz_w<335 && b.weg.rtl_gesamt_pa>14000);
    assert.ok(Math.abs(b.nutz_w+z.betrieb.kreise[0].nutz_w-1007)<.0001);
    assert.ok(z.hinweise.some(h=>h.code==='NUR_RTL'));
    delete k.rtl;
    assert.throws(()=>pruefen(e),/unbekannte Felder/);
});

test('Geschlossenes RTL mit eigenem Vorlaufzweig. Gemeinsame Abschnitte werden neu berechnet',()=>{
    const e=bad();
    e.kreise[1].von='Zum Boden';
    e.abschnitte.push(abschnitt('Zum Boden','Badabzweig',0,leitung(13,3,2)));
    const vorher=structuredClone(e);
    const z=pruefen(e);
    assert.deepEqual(e,vorher);
    const p=z.probe_ohne_rtl;
    assert.deepEqual(p.zu,['Fußboden Bad']);
    assert.equal(p.raeume.length,1);
    assert.equal(Math.round(p.raeume[0].fehlend_w),126);
    assert.ok(p.heizkoerper[0].kg_h>3*z.betrieb.kreise[0].kg_h);
    assert.ok(p.hinweise.some(h=>h.code==='HEIZFLAECHE'));
    assert.equal(tabellen(z).OhneRTL[1][2],p.raeume[0].gedeckt_w);
    assert.equal(pruefen(flaechen()).probe_ohne_rtl,null);
});

test('Fest vorgegebene Anteile werden bei der RTL-Gegenprobe nicht fremden Verbrauchern zugeschlagen',()=>{
    const e=bad();
    e.kreise[0].ziel_w=607;
    const z=pruefen(e);
    assert.equal(z.probe_ohne_rtl,null);
    assert.ok(z.fehlbetrag);
});

test('Bei Xp gilt kv, bei vollem Hub kvs. Geräuschgrenze und Druckgrenze bleiben getrennt',()=>{
    const e=dach(16);
    const k=e.kreise[0];
    const t=synthetisch;
    const ventile=new Map([[t.id,t]]);
    assert.throws(()=>stufe(t,1,'7'),/belegte Stufe/);
    assert.throws(()=>einstellen(flaechen().kreise[0],t,2,'N'),/Zweirohr/);
    einstellen(k,t,2,'7');
    assert.deepEqual(ventilAbgleich(e,ventile),[]);
    assert.equal(ventilAbgleich(e,new Map()).length,1);
    assert.ok(pruefen(e).hinweise.some(h=>h.code==='ARTIKEL_OFFEN'));
    e.pumpe.dp_pa=38000;
    const z=pruefen(e,false,{ventile});
    const o=pruefen(e,true,{ventile});
    assert.equal(z.betrieb.kreise[0].ventil_bezug_kv,.52);
    assert.equal(o.betrieb.kreise[0].ventil_bezug_kv,.63);
    assert.ok(z.hinweise.some(h=>h.code==='GERAEUSCH'));
    assert.ok(!z.sperre && !z.hinweise.some(h=>h.code==='ARTIKEL_OFFEN'));
    e.quellenmaximum_c=90;
    assert.ok(pruefen(e,false,{ventile}).hinweise.some(h=>h.code==='VENTIL_TEMPERATUR'));
    e.pumpe.dp_pa=110000;
    assert.ok(pruefen(e,false,{ventile}).hinweise.some(h=>h.code==='VENTILDRUCK'));
    k.thermostat.bezeichnung='Unbekannt';
    assert.throws(()=>pruefen(e,false,{ventile}),/weichen ab/);
    k.ventil_kv=1.5;
    assert.throws(()=>pruefen(e),/Widersprüchliche Ventildaten/);
});

test('Keine fremden Datenstände oder ungeprüften Bezeichner in der Auswahl',async()=>{
    await assert.rejects(ventileLesen(new Blob(['x'])),/Dateigröße/);
    await assert.rejects(katalogLesen(new Blob(['x'])),/Dateigröße/);
    await assert.rejects(ventileLesen(new Blob([new Uint8Array(58901)])),/anderen Prüfstand/);
    await assert.rejects(katalogLesen(new Blob([new Uint8Array(4782732)])),/Prüfsumme/);
});

test('Leitungsvarianten rechnen samt Rückweg. Fehler der Einzelvariante bleiben lokal',()=>{
    const e=dach();
    const anfang=structuredClone(e);
    const z=vergleich(e,false,'rohr/Steigleitung DG',[6,8,16,0],'Wohnen DG');
    assert.deepEqual(z.slice(0,3).map(v=>Math.round(v.fehlend_w)),[671,412,0]);
    assert.match(z[3].fehler,/Innendurchmesser/);
    assert.deepEqual(e,anfang);
    assert.ok(vergleich(e,true,'druck',[0],'Fremd')[0].fehler);
    assert.throws(()=>variante(mischhaus(),'druck',10),/Pumpenkennlinie/);
    assert.throws(()=>variante(e,'temperatur',NaN),/Zahlenwert/);
    assert.throws(()=>vergleich(e,false,'temperatur',[],''),/16/);
    const heiss=variante(bad(),'temperatur',55);
    assert.equal(heiss.quellenmaximum_c,55);
    assert.ok(pruefen(heiss).sperre);
    assert.equal(variante(heiss,'temperatur',35).quellenmaximum_c,55);
    const so=variante(e,'druck',10);
    assert.equal(so.pumpe.dp_pa,10000);
});

test('Eingaben, Texte, Dezimaltrennzeichen und doppelte Schlüssel',()=>{
    assert.equal(dezimal('12,3'),12.3);
    assert.equal(dezimal('1.234,5'),null);
    assert.equal(dezimal(''),null);
    assert.equal(dezimal('1e400'),null);
    assert.equal(dezimal('-.2'),-.2);
    assert.equal(dezimal('0'),0);
    const roh='\uFEFF{"x":"Zitat \\"{}\\": x", "y":[{"x":0},{"x":1}]}';
    assert.deepEqual(lesen(roh),{x:'Zitat "{}": x',y:[{x:0},{x:1}]});
    assert.throws(()=>lesen('{"x":1,"\\u0078":2}'),/Doppelter/);
    assert.throws(()=>lesen('{"x":9e999}'),/außerhalb/);
    assert.throws(()=>importieren({format:'eaf.dbr.entwurf/1',eingabe:{}}),/Anlagenentwurf/);
    const e=bad();
    assert.deepEqual(importieren(e).auswahl,[e]);
    assert.deepEqual(importieren({eingabe:e,ergebnis:{gefälscht:true}}).auswahl,[e]);
    assert.deepEqual(importieren({format:'eaf.dbr.entwurf/1',eingabe:e}).auswahl,[e]);
    assert.throws(()=>importieren({format:'eaf.dbr.pruefung/1'}),/Prüfbericht/);
});

test('DBR-Entwurf übernimmt Raum und Heizflächen ohne fiktiven Betriebspunkt',()=>{
    const p={raeume:{r1:{innen_c:24,hk_last_w:1007,name:'Bad',lastwahl:2}},
        heizkoerper:{hk:{raum:'r1',vl_c:55,norm_w:3000,n:1.3,quelle:'Test',typ:'22',laenge_mm:1200}},
        fussboden:{f:{raum:'r1',flaeche_m2:5,liter_h:80,laenge_m:50}}};
    const bericht={format:'eaf.dbr.pruefung/1',projekte:{Test:p},netz:{anlagen:[{eingabe:bad()}]}};
    const {auswahl}=importieren(bericht);
    assert.equal(auswahl.length,2);
    const e=auswahl[0];
    assert.equal(e.vorlauf_c,null);
    assert.equal(e.pumpe.dp_pa,null);
    assert.equal(e.kreise[1].rtl,undefined);
    assert.equal(e.kreise[1].ziel_w,null);
    assert.equal(e.kreise[0].ziel_w,'rest');
    assert.equal(e.raeume.length,1);
    assert.throws(()=>pruefen(e),/Vorlauf/);
});

test('CSV schützt Formeln in Namen, belässt echte negative Zahlen und Messwerte als Zahlen',()=>{
    const text=csv([['+1','\t-2','\u200B=1','x"\ny','@t',-1.25,18.75,null]]);
    assert.ok(text.includes('"\'+1"') && text.includes('"\u0027 -2"') && text.includes("'\u200B=1"));
    assert.ok(text.includes('"x"" y"') && text.includes('"\'@t"') && text.endsWith(';-1,25;18,75;\r\n'));
    assert.throws(()=>csv([[Infinity]]),/Ungültiger/);
    const v=vergleich(dach(),false,'temperatur',[38,42],'Wohnen DG');
    const t=tabellen(pruefen(bad()),{weg:'temperatur',daten:v});
    for (const werte of Object.values(t)) assert.ok(werte.every(r=>r.length===werte[0].length));
});
