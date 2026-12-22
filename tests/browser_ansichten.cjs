'use strict';
// Ergebnisansichten, Varianten und Druckfassung an Grenzfällen ohne private Daten.
const assert=require('node:assert/strict');
const {knopf,demo,feld,anzeige,tab,links,imFormular,beschriftet,oeffnen,daten,json,waehlen,fuellen,passt,befund,vorlagen}=require('./browserhilfe.cjs');

const imErgebnis=(p,titel)=>beschriftet(p,'#anzeige',titel);
const enthaelt=async(p,...muster)=>{const t=await anzeige(p);for (const m of muster) assert.match(t,m);};
const druckbild=p=>p.evaluate(()=>{window.dispatchEvent(new Event('beforeprint'));return document.querySelector('#druck').textContent;});
const ventil={gruppe:'RA-N',bezeichnung:'Musterventil',beleg:'Probe',id:'DAN11A000000000001',stufe:'4',xp_k:2,
    kv_m3_h:.3,kvs_m3_h:.4,geraeusch_pa:3000,max_pa:60000,max_c:120};

async function raumansicht(p) {
    await demo(p,'bad');
    await links(p,'Räume');
    await enthaelt(p,/Bei geschlossenem RTL/);
    await imErgebnis(p,'Raum prüfen').selectOption('Wohnen');
    assert.equal(await imFormular(p,'Raumbezeichnung').inputValue(),'Wohnen');
    assert.doesNotMatch(await anzeige(p),/Bei geschlossenem RTL/);
    await links(p,'System');
    await knopf(p.locator('#anzeige'),'Bad').click();
    await enthaelt(p,/Bei geschlossenem RTL/);
    assert.equal(await imErgebnis(p,'Raum prüfen').inputValue(),'Bad');
    // Zwei Heizkörper neben dem Bodenkreis.
    const e=await daten(p);
    e.kreise.push({...e.kreise[0],id:'Handtuchheizkörper',norm_w:900});
    await oeffnen(p,e);
    await enthaelt(p,/Die Heizkörper übernehmen/);
    const r=(await befund(p)).ergebnis.betrieb.raeume[0];
    assert.equal(r.rest_ids.length,2);
    await demo(p,'ring');
    await fuellen(p,'dp_pa','0,2');
    const text=await p.locator('.erlaeuterung').innerText();
    assert.match(text,/erreichen den Verbraucher\. Der größte Druckverlust/);
    console.log('Raumwahl in Ergebnis und Eingabe, Erläuterungen geprüft');
}

async function gegenprobeOffen(p) {
    const {bad,raum}=await vorlagen();
    const {produktfall}=await import('../hydraulik/produktfall.mjs');
    const e=bad(),w=produktfall().kreise[1];
    e.pumpe.dp_pa=17500;
    Object.assign(e.abschnitte[0].hin,{u_w_mk:0,di_mm:12.5});
    w.kennfeld={raum_c:20,vorlauf_c:45,punkte:[[25,53,25],[35,61,27],[40,67,29]]};
    Object.assign(w,{von:'Stamm',raum:'Büro',ziel_w:305,vl_max_c:50});
    e.raeume.push(raum('Büro',20,305));
    e.kreise.push(w);
    await oeffnen(p,e);
    assert.doesNotMatch(await anzeige(p),/Gegenprobe mit geschlossenen RTL-Kreisen offen/);
    await knopf(p,'Offen').click();
    await enthaelt(p,/Gegenprobe mit geschlossenen RTL-Kreisen offen\. Modulwand – Betriebspunkt außerhalb/);
    console.log('Nicht lösbare Gegenprobe wird begründet');
}

async function stillstand(p) {
    const {dach,einrohrBeispiel}=await vorlagen();
    const e=dach(16);
    e.raeume[0].last_w=0;
    await oeffnen(p,e);
    await enthaelt(p,/ohne Last/,/Stillstand/);
    const breiten=await p.locator('.balken span').count();
    assert.equal(breiten,0);
    await tab(p,'Heizflächen');
    assert.doesNotMatch(await anzeige(p),/Transportgrenze/);
    await imErgebnis(p,'Heizkreis oder Verbraucher').selectOption('1');
    await enthaelt(p,/Transportgrenze/,/Flachheizkörper EG/);
    const r=einrohrBeispiel();
    r.pumpe.dp_pa=0;
    for (const h of r.kreise[0].stationen) h.danach.hoehe_m=0;
    r.kreise[0].davor.hoehe_m=0;
    await oeffnen(p,r);
    await tab(p,'Heizflächen');
    await enthaelt(p,/Aufteilung im Ring/,/Stillstand/);
    assert.equal(await p.locator('figure svg').count(),0);
    await passt(p,'Stehender Ring');
    console.log('Räume ohne Last und stehender Ring ohne erfundene Temperaturen');
}

async function direktUndVentil(p) {
    const {dach}=await vorlagen();
    const e=dach(16);
    e.abschnitte=[];
    e.art='projekt';
    for (const k of e.kreise) k.von='Quelle';
    Object.assign(e.kreise[0],{thermostat:ventil,ventil_kv:.3,ventil_max_pa:60000,min_prozent:20});
    e.system_rl_c=36;
    await oeffnen(p,e);
    await tab(p,'Leitungsweg');
    await enthaelt(p,/direkt an die Druckquelle angeschlossen/);
    assert.doesNotMatch(await anzeige(p),/Strömung und Rohrwärme/);
    await tab(p,'Heizflächen');
    await enthaelt(p,/Musterventil · DAN11A000000000001/,/VDI-Mindeststrom/,/Geräuschgrenze\s*3 kPa/);
    // Normstrom 4400 W bei 10 K, davon 20 %.
    await enthaelt(p,new RegExp('VDI-Mindeststrom\\s*'+(4400/11.63*.2).toFixed(1).replace('.',',')+' kg/h'));
    await knopf(p,'Offen').click();
    const druck=await druckbild(p);
    assert.match(druck,/Projekteingabe · Geöffnet/);
    assert.match(druck,/Musterventil/);
    assert.doesNotMatch(druck,/Teilstücke im Betrieb/);
    await links(p,'Kreise');
    await p.locator('#formular').getByText('Voreinstellung 4 bei 2 K.').waitFor();
    await knopf(p.locator('#formular'),'Ventilkatalog laden').waitFor();
    await knopf(p,'Eigene Werte eingeben').click();
    const k=(await daten(p)).kreise[0];
    assert.deepEqual([k.thermostat,k.ventil_max_pa,k.ventil_kv],[undefined,undefined,null]);
    // Drucken einer unvollständigen Anlage nennt nur den Grund.
    assert.match(await druckbild(p),/^Rechnung offen\. Flachheizkörper DG · Ventil-kv/);
    await demo(p,'ring');
    assert.match(await druckbild(p),/Aufteilung im Ring.*Teilstücke|Teilstücke.*Aufteilung im Ring/s);
    console.log('Direkter Anschluss, Ventildaten, Mindeststrom und Druckfassung geprüft');
}

async function ringbilder(p) {
    const {einrohrBeispiel}=await vorlagen();
    // Heißer Vorlauf, kleiner Strom. Über 30 K Spanne bleiben nur die Zehnerlinien.
    const e=einrohrBeispiel();
    e.vorlauf_c=e.quellenmaximum_c=90;
    e.kreise[0].ring_kg_h=95;
    await oeffnen(p,e);
    await tab(p,'Heizflächen');
    const linien=await p.locator('figure svg text[x="4"]').allTextContents();
    assert.ok(linien.length>=3 && linien.every(t=>Number.parseInt(t,10)%10===0),linien.join());
    const lang=einrohrBeispiel();
    const k=lang.kreise[0],muster=k.stationen[0];
    lang.raeume=[];
    k.stationen=Array.from({length:28},(_,i)=>{
        lang.raeume.push({id:'R'+i,temperatur_c:20,last_w:100,beleg:'Probe'});
        return {...muster,id:'H'+i,raum:'R'+i,ziel_w:100,norm_w:400,danach:{...muster.danach,hoehe_m:0,in_raum:'R'+i}};
    });
    k.davor.hoehe_m=0;
    await oeffnen(p,lang);
    await tab(p,'Heizflächen');
    assert.equal(await p.locator('figure circle[r="2"]').count(),56);
    // Ab 17 Stationen trägt nur jede zweite eine Nummer, Temperaturen stehen dann nicht am Punkt.
    const texte=await p.locator('figure svg text[text-anchor=middle]').allTextContents();
    assert.deepEqual(texte,Array.from({length:14},(_,i)=>'HK '+(2*i+1)));
    await passt(p,'Ring mit 28 Stationen');
    console.log('Ringbild mit großer Spanne und vielen Stationen geprüft');
}

async function rohrkuehlung(p) {
    const {bad}=await vorlagen();
    const e=bad();
    // Der gemeinsame Rücklauf führt kälteres Wasser durch einen 40 °C warmen Raum.
    e.raeume.push({id:'Technik',temperatur_c:40,last_w:300,beleg:'Probe'});
    e.vorlauf_c=e.quellenmaximum_c=45;
    e.kreise.push({...structuredClone(e.kreise[0]),id:'HK Technik',raum:'Technik',von:'Quelle',norm_w:20000});
    e.abschnitte[0].zurueck={...e.abschnitte[0].hin,u_w_mk:2,umgebung_c:40,in_raum:'Technik'};
    await oeffnen(p,e);
    await imErgebnis(p,'Raum prüfen').selectOption('Technik');
    const r=(await befund(p)).ergebnis.betrieb.raeume[2];
    assert.ok(r.rohr_w< -1);
    await enthaelt(p,new RegExp('Abgabe an Rohr\\s*-'+Math.round(-r.rohr_w)+' W'));
    console.log('Wärmeabgabe des Raums an ein kaltes Rohr geprüft');
}

const werte=p=>imErgebnis(p,'Prüfwerte');
async function rechnenMit(p,text) {
    await werte(p).fill(text);
    await knopf(p,'Vergleichen').click();
}

async function variantenwege(p) {
    await demo(p,'dach');
    await tab(p,'Varianten');
    for (const falsch of ['','42 warm',Array.from({length:17},()=>42).join(' ')]) {
        await rechnenMit(p,falsch);
        await enthaelt(p,/Eine bis 16 Zahlen eingeben/);
        assert.equal((await befund(p)).varianten,null);
    }
    // Nur unlösbare Werte ergeben keine leere Tabelle.
    await rechnenMit(p,'4 200');
    await enthaelt(p,/4 · Vorlauf/,/200 · Vorlauf/);
    assert.doesNotMatch(await anzeige(p),/Last 1\.250 W/);
    await werte(p).fill('42;55');
    await werte(p).press('End');
    assert.doesNotMatch(await anzeige(p),/Last 1\.250 W/);
    await werte(p).press('Enter');
    await enthaelt(p,/Last 1\.250 W/);
    assert.deepEqual((await befund(p)).varianten.daten.map(v=>v.wert),[42,55]);
    await imErgebnis(p,'Raum').selectOption('Küche EG');
    await enthaelt(p,/Raum Küche EG · Last 820 W/);
    // Wird die variierte Leitung umbenannt, beginnt der Vergleich wieder beim Vorlauf.
    await p.locator('#variation').selectOption('rohr/Stamm');
    await links(p,'Rohre');
    await p.locator('#formular input[data-feld=id]').fill('Strang');
    await p.locator('#formular input[data-feld=id]').press('Tab');
    assert.equal(await p.locator('#variation').inputValue(),'temperatur');
    console.log('Variantenwerte, Fehlerwege und Raumwahl geprüft');
}

async function ringvarianten(p) {
    await demo(p,'ring');
    await tab(p,'Varianten');
    await p.locator('#variation').selectOption('ring/Ring');
    const m=4000/(1.163*15);
    const felder=f=>[.6,.8,1,1.2,1.4,1.6].map(x=>(x*f).toFixed(2).replace('.',',')).join(' ');
    assert.equal(await werte(p).inputValue(),felder(m));
    await enthaelt(p,/Ringstrom/,/Ringrücklauf/);
    const v=(await befund(p)).varianten.daten[2];
    assert.ok(Math.abs(v.ring_kg_h-m)<.01);
    const e=await daten(p);
    delete e.kreise[0].ring_kg_h;
    const pruefe=async(aendern,strom)=>{
        const d=structuredClone(e);
        aendern(d);
        await oeffnen(p,d);
        await tab(p,'Varianten');
        await p.locator('#variation').selectOption('ring/Ring');
        const b=(await befund(p)).ergebnis;
        assert.equal(await werte(p).inputValue(),strom(b));
        return b;
    };
    // Ohne Vorgabe zählt der Sollstrom, ohne Sollstrom der Betriebsstrom.
    await pruefe(()=>{},b=>felder(b.betrieb.kreise[0].soll_kg_h));
    const klein=await pruefe(d=>{d.kreise[0].stationen[0].norm_w=300;},b=>felder(b.betrieb.kreise[0].kg_h));
    assert.equal(klein.betrieb.kreise[0].soll_kg_h,null);
    await pruefe(d=>{
        for (const r of d.raeume) r.last_w=0;
        for (const h of d.kreise[0].stationen) h.ziel_w=0;
    },()=>'');
    await enthaelt(p,/Eine bis 16 Zahlen/);
    console.log('Ringvarianten mit Vorgabe, Sollstrom und ohne Strom geprüft');
}

async function vorherNachher(p) {
    const {dach}=await vorlagen();
    await demo(p,'bad');
    await knopf(p,'Offen').click();
    await tab(p,'Varianten');
    await knopf(p,'Stand merken').click();
    await enthaelt(p,/Gemerkt · Zweirohr · Bad mit Rücklauftemperaturbegrenzer · offen/);
    const e=dach(16);
    e.raeume[0].id=e.kreise[0].raum='Wohnen';
    await json(p,e);
    const zeilen=await p.locator('#anzeige table').last().locator('tbody tr').allInnerTexts();
    assert.equal(zeilen.length,3);
    assert.match(zeilen[0],/^Bad\s.*entfallen\s+–/);
    assert.match(zeilen[2],/^Küche EG\s+neu\s/);
    assert.match(zeilen[1],/^Wohnen/);
    console.log('Vorher-nachher-Vergleich mit entfallenem und neuem Raum geprüft');
}

module.exports=[raumansicht,gegenprobeOffen,stillstand,direktUndVentil,ringbilder,rohrkuehlung,variantenwege,ringvarianten,vorherNachher];
