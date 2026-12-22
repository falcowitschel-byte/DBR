'use strict';
// Anlegen und Entfernen von Räumen, Leitungen, Stationen und Kreisen über die Dialoge.
const assert=require('node:assert/strict');
const {knopf,demo,anzeige,links,dialog,imFormular,imDialog,eingabe,oeffnen,daten,json,waehlen,meldung,
    dialogfehler,vorlagen}=require('./browserhilfe.cjs');

const druecken=(p,titel)=>knopf(dialog(p),titel).click();
const titelIst=async(p,text)=>assert.equal(await p.locator('#dialogtitel').innerText(),text);

async function raumEintragen(p,werte) {
    for (const [titel,wert] of Object.entries(werte)) await imDialog(p,titel).fill(wert);
    await druecken(p,'Weiter zur Heizfläche');
}

async function raumdialog(p) {
    await demo(p,'neu');
    assert.match(await anzeige(p),/Rechnung offen/);
    await links(p,'Räume');
    assert.match(await p.locator('#formular').innerText(),/Zuerst einen Raum und seine Heizlast anlegen/);
    await knopf(p,'Neuer Raum').click();
    await titelIst(p,'Raum anlegen');
    await druecken(p,'Schließen');
    await knopf(p.locator('#anzeige'),'Raum anlegen').click();
    assert.equal(await imDialog(p,'Raumname').inputValue(),'Raum');
    assert.equal(await imDialog(p,'Quelle der Heizlast').inputValue(),'');
    const gut={Raumname:'Bad','Raumheizlast W':'600,5','Raumtemperatur °C':'24','Quelle der Heizlast':'Berechnung'};
    for (const name of ['','  ','Quelle']) {
        await raumEintragen(p,{...gut,Raumname:name});
        await dialogfehler(p,/eindeutigen Namen/);
    }
    for (const falsch of [{'Raumheizlast W':''},{'Raumheizlast W':'-1'},{'Raumtemperatur °C':'4,9'},
        {'Raumtemperatur °C':'40,1'},{'Raumtemperatur °C':'warm'},{'Quelle der Heizlast':' '}]) {
        await raumEintragen(p,{...gut,...falsch});
        await dialogfehler(p,/5 bis 40 °C und Beleg/);
    }
    await raumEintragen(p,gut);
    await titelIst(p,'Heizkreis ergänzen');
    await druecken(p,'Schließen');
    let e=await daten(p);
    assert.deepEqual(e.raeume,[{id:'Bad',temperatur_c:24,last_w:600.5,beleg:'Berechnung'}]);
    // Bereits vergebene Namen werden abgelehnt, der Vorschlag zählt weiter.
    for (const erwartet of ['Raum','Raum 2','Raum 3']) {
        await links(p,'Räume');
        await knopf(p,'Neuer Raum').click();
        assert.equal(await imDialog(p,'Raumname').inputValue(),erwartet);
        await raumEintragen(p,{...gut,Raumname:'Bad'});
        await dialogfehler(p,/eindeutigen Namen/);
        await raumEintragen(p,{...gut,Raumname:erwartet});
        await druecken(p,'Schließen');
    }
    e=await daten(p);
    assert.deepEqual(e.raeume.map(r=>r.id),['Bad','Raum','Raum 2','Raum 3']);
    await demo(p,'bad');
    await links(p,'Räume');
    await knopf(p,'Neuer Raum').click();
    assert.equal(await imDialog(p,'Quelle der Heizlast').inputValue(),'Beispielannahme');
    await druecken(p,'Schließen');
    console.log('Raumdialog mit Pflichtangaben und Namensvorschlag geprüft');
}

async function kreisAnlegen(p,art,watt) {
    await knopf(p,'Kreis ergänzen').click();
    await p.locator('#neueart').selectOption(art);
    if (watt!==undefined) await imDialog(p,'Gewünschter Anteil W').fill(watt);
    await druecken(p,'Heizkreis einfügen');
}

async function projektkreise(p) {
    await demo(p,'neu');
    await links(p,'System');
    // Ohne Raum führt der Kreisdialog zuerst zum Raum.
    await knopf(p,'Kreis ergänzen').click();
    await titelIst(p,'Raum anlegen');
    await raumEintragen(p,{Raumname:'Büro','Raumheizlast W':'900','Raumtemperatur °C':'20','Quelle der Heizlast':'Berechnung'});
    await druecken(p,'Heizkreis einfügen');
    for (const art of ['rtl','boden','wand','decke','einrohr']) await kreisAnlegen(p,art,'100');
    const {kreise}=await daten(p);
    assert.deepEqual(kreise.map(k=>k.id),['Heizkörper Büro','Boden RTL Büro','Fußboden Büro','Wand Büro','Decke Büro','Einrohr Büro']);
    const [hk,rtl,boden,,,ring]=kreise;
    assert.deepEqual([hk.von,hk.raum,hk.ziel_w,hk.norm_w,hk.n,hk.ventil_kv,hk.beleg],['Quelle','Büro','rest',null,null,null,'']);
    assert.deepEqual(rtl.rtl,{soll_c:null,umgebung_c:null,kv_m3_h:null,max_pa:null,beleg:''});
    assert.deepEqual([boden.ziel_w,boden.aktiv_m2,boden.q_ref_w_m2,boden.vl_max_c,boden.grenzbeleg,boden.rtl],[100,null,null,null,'',undefined]);
    assert.deepEqual(boden.kreisrohr,{di_mm:null,laenge_m:null,rauheit_mm:null,zeta:null});
    const h=ring.stationen[0];
    assert.deepEqual([h.id,h.ziel_w,h.norm_w,h.station_kv,h.anteil_max,h.beleg,h.bezug_c],['Station',100,null,null,null,'',[75,65,20]]);
    assert.ok(Object.values(h.danach).every(v=>v===null) && !('in_raum' in h.danach));
    assert.ok(!('station_kv' in ring) && ring.ventil_kv===null);
    console.log('Projektkreise aller Arten entstehen ohne erfundene Werte');
}

async function beispielkreise(p) {
    const {dach}=await vorlagen();
    const e=dach(16);
    e.kreise[0].ziel_w=1250;
    await oeffnen(p,e);
    await links(p,'Kreise');
    await knopf(p,'Kreis ergänzen').click();
    await p.locator('#neueart').selectOption('wand');
    assert.equal(await imDialog(p,'Angeschlossen an').inputValue(),'Steigleitung DG');
    for (const falsch of ['','-1','1251','viel']) {
        await imDialog(p,'Gewünschter Anteil W').fill(falsch);
        await druecken(p,'Heizkreis einfügen');
        await dialogfehler(p,/bis zur Raumheizlast/);
    }
    await imDialog(p,'Gewünschter Anteil W').fill('250');
    await druecken(p,'Heizkreis einfügen');
    // Der einzelne Heizkörper mit voller Raumlast übernimmt danach nur noch den Rest.
    await p.locator('.kennzahlen').waitFor();
    let d=await daten(p);
    assert.equal(d.kreise[0].ziel_w,'rest');
    assert.deepEqual([d.kreise[2].art,d.kreise[2].ziel_w,d.kreise[2].von],['wand',250,'Steigleitung DG']);
    // Anderer Raum, anderer Anschluss. Ohne Heizkörper im Raum steht die ganze Raumlast im Vorschlag.
    const ohne=dach(16);
    ohne.raeume.push({id:'Flur',temperatur_c:18,last_w:310,beleg:'Probe'});
    await oeffnen(p,ohne);
    await links(p,'Kreise');
    await knopf(p,'Kreis ergänzen').click();
    await p.locator('#neueart').selectOption('einrohr');
    await imDialog(p,'Raum').selectOption('Flur');
    assert.equal(await imDialog(p,'Gewünschter Anteil W').inputValue(),'310');
    assert.equal(await imDialog(p,'Angeschlossen an').inputValue(),'Quelle');
    await imDialog(p,'Angeschlossen an').selectOption('Abgang EG');
    await druecken(p,'Heizkreis einfügen');
    d=await daten(p);
    const ring=d.kreise[2];
    assert.deepEqual([ring.id,ring.von,ring.stationen[0].raum,ring.stationen[0].ziel_w,ring.stationen[0].danach.hoehe_m],
        ['Einrohr Flur','Abgang EG','Flur',310,0]);
    await p.locator('.kennzahlen').waitFor();
    await kreisAnlegen(p,'heizkoerper');
    d=await daten(p);
    assert.deepEqual([d.kreise[3].id,d.kreise[3].norm_w,d.kreise[3].ziel_w],['Heizkörper Flur',2000,'rest']);
    console.log('Beispielkreise mit Raumwahl, Anschluss und Restlast geprüft');
}

async function stationen(p) {
    await demo(p,'ring');
    await links(p,'Kreise');
    await knopf(p.locator('#formular'),'Station').click();
    await imDialog(p,'Raum').selectOption('Zimmer 3');
    await druecken(p,'Station hinzufügen');
    let d=await daten(p);
    const neu=d.kreise[0].stationen;
    assert.deepEqual([neu.length,neu[4].id,neu[4].raum,neu[4].ziel_w],[5,'Station','Zimmer 3',1200]);
    assert.equal(await imFormular(p,'Station in Fließrichtung').inputValue(),'4');
    // Doppelte Last im Zimmer 3 wird gemeldet, nicht verrechnet.
    assert.match(await anzeige(p),/Zimmer 3 – Summe der Lastanteile/);
    await knopf(p,'Station entfernen').click();
    d=await daten(p);
    assert.equal(d.kreise[0].stationen.length,4);
    // Entwurf mit Ring, aber ohne Räume.
    d.raeume=[];
    await oeffnen(p,d);
    await links(p,'Kreise');
    await knopf(p.locator('#formular'),'Station').click();
    await meldung(p,/Zuerst einen Raum anlegen/);
    assert.equal((await daten(p)).kreise[0].stationen.length,4);
    // Verweis auf einen fehlenden Raum. Der Dialog bietet einen vorhandenen an.
    d.raeume=[{id:'Zimmer 9',temperatur_c:20,last_w:100,beleg:'Probe'}];
    await oeffnen(p,d);
    await links(p,'Kreise');
    await knopf(p.locator('#formular'),'Station').click();
    assert.equal(await imDialog(p,'Raum').inputValue(),'Zimmer 9');
    await druecken(p,'Schließen');
    console.log('Ringstationen, auch im Entwurf ohne passenden Raum, geprüft');
}

async function leitungen(p) {
    await demo(p,'neu');
    await links(p,'Rohre');
    await knopf(p,'Abschnitt ergänzen').click();
    await meldung(p,/Zuerst einen Verbraucher anlegen/);
    await demo(p,'bad');
    await links(p,'Rohre');
    await knopf(p,'Abschnitt ergänzen').click();
    for (const name of ['','Quelle','Stamm','Fußboden Bad']) {
        await imDialog(p,'Bezeichnung').fill(name);
        await druecken(p,'Abschnitt einfügen');
        await dialogfehler(p,/Eindeutigen Namen wählen/);
    }
    await imDialog(p,'Bezeichnung').fill('Vor RTL');
    await imDialog(p,'Abschnitt einfügen vor').selectOption({label:'Fußboden Bad'});
    await druecken(p,'Abschnitt einfügen');
    let d=await daten(p);
    assert.deepEqual([d.abschnitte[3].id,d.abschnitte[3].von,d.kreise[1].von],['Vor RTL','Badabzweig','Vor RTL']);
    assert.deepEqual([d.abschnitte[3].hin.di_mm,d.abschnitte[3].hin.laenge_m,d.abschnitte[3].hoehe_m],[15,5,0]);
    await p.locator('.kennzahlen').waitFor();
    // Entfernen hängt den Verbraucher an den vorherigen Knoten zurück.
    await knopf(p.locator('#formular'),'Entfernen').click();
    d=await daten(p);
    assert.equal(d.abschnitte.length,3);
    assert.equal(d.kreise[1].von,'Badabzweig');
    d.art='projekt';
    await oeffnen(p,d);
    await links(p,'Rohre');
    await knopf(p,'Abschnitt ergänzen').click();
    assert.equal(await imDialog(p,'Bezeichnung').inputValue(),'Zuleitung');
    await druecken(p,'Abschnitt einfügen');
    d=await daten(p);
    const a=d.abschnitte[3];
    assert.deepEqual([a.hoehe_m,a.beleg,...Object.values(a.hin)],[null,'',...new Array(6).fill(null)]);
    assert.match(await anzeige(p),/Rechnung offen/);
    console.log('Leitungsabschnitte einfügen und entfernen geprüft');
}

// Der JSON-Editor kann Kreise entfernen, während noch ein späterer Kreis gewählt ist.
async function auswahlNachJson(p) {
    const {dach}=await vorlagen();
    await demo(p,'mischhaus');
    await links(p,'Kreise');
    await imFormular(p,'Heizkreis oder Heizkörper').selectOption('6');
    await links(p,'Rohre');
    const e=dach(16);
    e.abschnitte=[];
    for (const k of e.kreise) k.von='Quelle';
    await json(p,e);
    await knopf(p,'Abschnitt ergänzen').click();
    assert.equal(await imDialog(p,'Abschnitt einfügen vor').inputValue(),'1');
    await druecken(p,'Abschnitt einfügen');
    assert.deepEqual((await daten(p)).kreise.map(k=>k.von),['Quelle','Zuleitung']);
    console.log('Leitung nach gekürztem Netz geprüft');
}

async function entfernen(p) {
    await demo(p,'ring');
    await links(p,'Räume');
    await knopf(p,'Raum entfernen').click();
    await meldung(p,/Heizflächen und Rohrwärme dieses Raums umhängen/);
    let e=await daten(p);
    assert.equal(e.raeume.length,4);
    // Nur noch das Rohr nach Station 1 verweist auf den zusätzlichen Raum.
    e.raeume.push({id:'Flur',temperatur_c:20,last_w:0,beleg:'Probe'});
    e.kreise[0].stationen[0].danach.in_raum='Flur';
    await oeffnen(p,e);
    await links(p,'Räume');
    await waehlen(p,'Raum','4');
    await knopf(p,'Raum entfernen').click();
    await meldung(p,/umhängen/);
    delete e.kreise[0].stationen[0].danach.in_raum;
    await oeffnen(p,e);
    await links(p,'Räume');
    await waehlen(p,'Raum','4');
    await knopf(p,'Raum entfernen').click();
    e=await daten(p);
    assert.deepEqual(e.raeume.map(r=>r.id),['Zimmer 1','Zimmer 2','Zimmer 3','Zimmer 4']);
    await links(p,'Kreise');
    await knopf(p,'Kreis entfernen').click();
    assert.match(await p.locator('#formular').innerText(),/Noch keine Heizflächen vorhanden/);
    assert.match(await anzeige(p),/Heizkreise – 1 bis 1000 Einträge/);
    await links(p,'Rohre');
    assert.match(await p.locator('#formular').innerText(),/direkt an der Quelle/);
    await links(p,'Kreise');
    await knopf(p,'Zurück').click();
    assert.equal((await daten(p)).kreise.length,1);
    await eingabe(p,JSON.stringify(await daten(p)));
    await p.locator('.kennzahlen').waitFor();
    console.log('Entfernen mit Zuordnungsschutz geprüft');
}

module.exports=[raumdialog,projektkreise,beispielkreise,stationen,leitungen,auswahlNachJson,entfernen];
