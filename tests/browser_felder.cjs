'use strict';
// Eingabefelder für Anlage, Räume, Rohre und Heizflächen. Geprüft wird immer der entstandene Eingabestand.
const assert=require('node:assert/strict');
const {knopf,demo,feld,anzeige,links,imFormular,oeffnen,daten,waehlen,fuellen,meldung,befund,vorlagen}=require('./browserhilfe.cjs');

const ungueltig=(p,id)=>feld(p,id).first().getAttribute('aria-invalid');
async function umbenennen(p,alt,neu) {
    const name=p.locator('#formular input[data-feld=id]').first();
    assert.equal(await name.inputValue(),alt);
    await name.fill(neu);
    await name.press('Tab');
    return name;
}

async function anlagenfelder(p) {
    await demo(p,'bad');
    await p.locator('summary').filter({hasText:'Systemrücklauf'}).click();
    await fuellen(p,'system_rl_c','30');
    assert.equal((await daten(p)).system_rl_c,30);
    await fuellen(p,'system_rl_c','x');
    assert.equal(await ungueltig(p,'system_rl_c'),'true');
    assert.equal((await daten(p)).system_rl_c,null);
    await fuellen(p,'system_rl_c','');
    assert.equal(await ungueltig(p,'system_rl_c'),'false');
    assert.ok(!('system_rl_c' in await daten(p)));
    // Leeres Pflichtfeld bleibt eine Lücke, kein Wert 0.
    await fuellen(p,'dp_pa','');
    assert.equal((await daten(p)).pumpe.dp_pa,null);
    await fuellen(p,'dp_pa','16,5');
    assert.equal((await daten(p)).pumpe.dp_pa,16500);
    // Ein Durchgang im Feld ist ein Schritt für „Zurück“.
    await demo(p,'bad');
    await feld(p,'vorlauf_c').focus();
    await feld(p,'vorlauf_c').press('Control+A');
    await feld(p,'vorlauf_c').pressSequentially('43,5');
    assert.equal((await daten(p)).vorlauf_c,43.5);
    await knopf(p,'Zurück').click();
    assert.equal((await daten(p)).vorlauf_c,45);
    await knopf(p,'Wiederholen').click();
    assert.equal((await daten(p)).vorlauf_c,43.5);
    // Geöffnete Bereiche bleiben beim Neuzeichnen offen.
    const herkunft=p.locator('details').filter({hasText:'Anlagenname und Herkunft'});
    await herkunft.locator('summary').click();
    await waehlen(p,'Datenart','projekt');
    assert.equal((await daten(p)).art,'projekt');
    assert.equal(await herkunft.getAttribute('open'),'');
    await fuellen(p,'name','');
    assert.equal((await daten(p)).name,'');
    await knopf(p,'Raum bearbeiten').click();
    assert.equal(await p.locator('#beispiel option').first().innerText(),'In Bearbeitung');
    console.log('Anlagenfelder, optionale Werte und gemeinsamer Rückschritt geprüft');
}

async function pumpenkurve(p) {
    await demo(p,'dach');
    await waehlen(p,'Druckquelle','kurve');
    let d=await daten(p);
    assert.deepEqual(d.pumpe.kennlinie,[[0,null],[null,0]]);
    assert.ok(!('dp_pa' in d.pumpe));
    const kurve=p.locator('#formular textarea');
    assert.equal(await kurve.inputValue(),'0  \n  0');
    await kurve.fill('0 20\n500;12,5\n900 0');
    d=await daten(p);
    assert.deepEqual(d.pumpe.kennlinie,[[0,20000],[500,12500],[900,0]]);
    assert.equal(await kurve.getAttribute('aria-invalid'),'false');
    await p.locator('.kennzahlen').waitFor();
    const {gesamt}=(await befund(p)).ergebnis.betrieb;
    // Zwischen 0 und 500 l/h fällt der Druck je l/h um 15 Pa.
    assert.ok(gesamt.l_h<500 && Math.abs(gesamt.pumpe_pa-(20000-15*gesamt.l_h))<1e-6);
    for (const text of ['0 20\n500','0 20\n500 viel']) {
        await kurve.fill(text);
        assert.equal(await kurve.getAttribute('aria-invalid'),'true');
        assert.match(await anzeige(p),/Rechnung offen/);
    }
    assert.deepEqual((await daten(p)).pumpe.kennlinie,[[0,20000],[500,null]]);
    await waehlen(p,'Druckquelle','fest');
    assert.deepEqual((await daten(p)).pumpe,{beleg:d.pumpe.beleg,dp_pa:null});
    console.log('Pumpenkennlinie und konstante Druckquelle geprüft');
}

async function bezeichnungen(p) {
    await demo(p,'bad');
    await links(p,'Räume');
    for (const falsch of ['','Quelle','constructor','Wohnen','x'.repeat(121)]) {
        const name=await umbenennen(p,'Bad',falsch);
        await meldung(p,/leer, reserviert oder bereits vergeben/);
        assert.equal(await name.inputValue(),'Bad');
    }
    // Bestätigen ohne Änderung legt keinen Rückschritt an.
    await demo(p,'bad');
    await links(p,'Räume');
    const vorher=await daten(p);
    await p.locator('#formular input[data-feld=id]').dispatchEvent('change');
    assert.deepEqual(await daten(p),vorher);
    await umbenennen(p,'Bad','Badezimmer');
    let d=await daten(p);
    assert.deepEqual(d.kreise.map(k=>k.raum),['Badezimmer','Badezimmer','Wohnen']);
    // Raum und Kreis dürfen gleich heißen, zwei Bauteile nicht. Im Bad heißen Raum und Leitung „Wohnen“.
    await links(p,'Rohre');
    await umbenennen(p,'Stamm','Badabzweig');
    await meldung(p,/bereits vergeben/);
    await umbenennen(p,'Stamm','Steigstrang');
    d=await daten(p);
    assert.deepEqual(d.abschnitte.map(a=>a.von),['Quelle','Steigstrang','Steigstrang']);
    await links(p,'Kreise');
    await umbenennen(p,'Flachheizkörper Bad','HK Bad');
    d=await daten(p);
    assert.equal(d.kreise[0].id,'HK Bad');
    assert.deepEqual(d.kreise.map(k=>k.von),['Badabzweig','Badabzweig','Wohnen']);
    await p.locator('.kennzahlen').waitFor();
    // Geräteverweis im Raum öffnet den Kreis.
    await links(p,'Räume');
    await knopf(p.locator('#formular'),'Fußboden Bad').click();
    assert.equal(await imFormular(p,'Heizkreis oder Heizkörper').inputValue(),'1');
    console.log('Bezeichnungen mit allen Verweisen geprüft');
}

async function rohrfelder(p) {
    await demo(p,'bad');
    await links(p,'Rohre');
    await waehlen(p,'Rücklauf','eigen');
    let d=await daten(p);
    assert.deepEqual(d.abschnitte[0].zurueck,d.abschnitte[0].hin);
    await feld(p,'di_mm').nth(1).fill('26');
    d=await daten(p);
    assert.deepEqual([d.abschnitte[0].hin.di_mm,d.abschnitte[0].zurueck.di_mm],[20,26]);
    await waehlen(p,'Rücklauf','gleich');
    assert.equal((await daten(p)).abschnitte[0].zurueck,'wie_hin');
    await waehlen(p,'Rohrwärme anrechnen','Wohnen');
    d=await daten(p);
    assert.deepEqual([d.abschnitte[0].hin.in_raum,d.abschnitte[0].hin.umgebung_c],['Wohnen',20]);
    await p.locator('.kennzahlen').waitFor();
    await waehlen(p,'Rohrwärme anrechnen','');
    assert.ok(!('in_raum' in (await daten(p)).abschnitte[0].hin));
    await waehlen(p,'Wärmedurchgang','berechnen');
    d=await daten(p);
    assert.ok(!('u_w_mk' in d.abschnitte[0].hin));
    assert.deepEqual(d.abschnitte[0].hin.rohrwand,{wand_mm:null,lambda_w_mk:null,alpha_i:null,alpha_a:null,beleg:''});
    for (const [k,v] of Object.entries({wand_mm:'2',lambda_w_mk:'0,4',alpha_i:'2000',alpha_a:'10',beleg:'Datenblatt'})) {
        await feld(p,k).first().fill(v);
    }
    const u=(await befund(p)).ergebnis.betrieb.abschnitte.find(a=>a.id==='Stamm').hin.u_w_mk;
    const soll=Math.PI/(1/(2000*.02)+Math.log(24/20)/(2*.4)+1/(10*.024));
    assert.ok(Math.abs(u-soll)<1e-9,u+' und '+soll);
    await waehlen(p,'Wärmedurchgang','wert');
    d=await daten(p);
    assert.equal(d.abschnitte[0].hin.u_w_mk,null);
    assert.ok(!('rohrwand' in d.abschnitte[0].hin));
    await waehlen(p,'Leitungsweg','2');
    await waehlen(p,'Beginn','Badabzweig');
    assert.equal((await daten(p)).abschnitte[2].von,'Badabzweig');
    console.log('Eigener Rücklauf, Raumzuordnung und Wärmedurchgang geprüft');
}

async function lastUndArmatur(p) {
    await demo(p,'bad');
    await links(p,'Kreise');
    await waehlen(p,'Lastaufteilung','fest');
    let d=await daten(p);
    assert.equal(d.kreise[0].ziel_w,null);
    assert.equal(await ungueltig(p,'ziel_w'),'true');
    await fuellen(p,'ziel_w','607');
    await p.locator('.kennzahlen').waitFor();
    await waehlen(p,'Lastaufteilung','rest');
    assert.equal((await daten(p)).kreise[0].ziel_w,'rest');
    await waehlen(p,'Versorgter Raum','Wohnen');
    assert.equal((await daten(p)).kreise[0].raum,'Wohnen');
    // Nur RTL, dann wieder mit Abgleichventil.
    await demo(p,'bad');
    await links(p,'Kreise');
    await waehlen(p,'Heizkreis oder Heizkörper','1');
    await waehlen(p,'Armaturen im Bodenkreis','rtl');
    d=await daten(p);
    assert.ok(d.kreise[1].nur_rtl && !('ventil_kv' in d.kreise[1]));
    await waehlen(p,'Armaturen im Bodenkreis','beide');
    d=await daten(p);
    assert.ok(!('nur_rtl' in d.kreise[1]) && d.kreise[1].ventil_kv===null);
    await waehlen(p,'Armaturen im Bodenkreis','rtl');
    // Ohne RTL braucht der Kreis wieder ein Ventil. Der alte kv kommt nicht still zurück.
    await waehlen(p,'Rücklauftemperaturbegrenzer','aus');
    d=await daten(p);
    assert.ok(!('rtl' in d.kreise[1]) && !('nur_rtl' in d.kreise[1]) && d.kreise[1].ventil_kv===null);
    await fuellen(p,'ventil_kv','0,48');
    await waehlen(p,'Rücklauftemperaturbegrenzer','003L1014');
    d=await daten(p);
    assert.deepEqual([d.kreise[1].rtl.kv_m3_h,d.kreise[1].rtl.fuehler,d.kreise[1].rtl.soll_c,d.kreise[1].rtl.max_pa],[.9,'',null,100000]);
    await waehlen(p,'Fühler','003L1040');
    await fuellen(p,'soll_c','32');
    await fuellen(p,'umgebung_c','24');
    await p.locator('.kennzahlen').waitFor();
    // Sollwert und Fühler bleiben beim Gehäusewechsel, bei eigener Armatur fehlen kv und Grenzdruck.
    await waehlen(p,'Rücklauftemperaturbegrenzer','003L1013');
    d=await daten(p);
    assert.deepEqual([d.kreise[1].rtl.kv_m3_h,d.kreise[1].rtl.fuehler,d.kreise[1].rtl.soll_c,d.kreise[1].rtl.umgebung_c],[.68,'003L1040',32,24]);
    await waehlen(p,'Fühler','');
    assert.ok(!('fuehler' in (await daten(p)).kreise[1].rtl));
    await waehlen(p,'Rücklauftemperaturbegrenzer','eigen');
    d=await daten(p);
    assert.deepEqual(d.kreise[1].rtl,{soll_c:32,umgebung_c:24,kv_m3_h:null,max_pa:null,beleg:''});
    assert.equal(await imFormular(p,'Rücklauftemperaturbegrenzer').inputValue(),'eigen');
    await fuellen(p,'max_pa','60');
    assert.equal((await daten(p)).kreise[1].rtl.max_pa,60000);
    await waehlen(p,'Rücklauftemperaturbegrenzer','aus');
    d=await daten(p);
    assert.ok(!('rtl' in d.kreise[1]) && d.kreise[1].ventil_kv===.48);
    console.log('Lastaufteilung, RTL und Armaturen geprüft');
}

const kreisIst=async p=>(await daten(p)).kreise[0];

async function leistungsansaetze(p) {
    await demo(p,'estrich');
    await links(p,'Kreise');
    await waehlen(p,'Abstand mm','');
    assert.equal((await kreisIst(p)).aufbau.abstand_mm,null);
    await waehlen(p,'Abstand mm','200');
    await waehlen(p,'Belag m²K/W','0.1');
    let k=await kreisIst(p);
    assert.deepEqual([k.aufbau.abstand_mm,k.aufbau.belag_m2k_w],[200,.1]);
    await waehlen(p,'Örtliche Temperaturspitze','beleg');
    k=await kreisIst(p);
    assert.deepEqual(k.oberflaeche,{max_c:29,spitzenzuschlag_k:null,beleg:''});
    assert.equal(await feld(p,'alpha_w_m2k').count(),0);
    await waehlen(p,'Örtliche Temperaturspitze','offen');
    assert.ok(!('oberflaeche' in await kreisIst(p)));
    await waehlen(p,'Leistungsansatz','kurve');
    k=await kreisIst(p);
    assert.deepEqual([k.aufbau,k.q_ref_w_m2,k.dt_ref_k,k.n,k.zusatz_prozent,k.q_grenz_w_m2],[undefined,null,null,null,null,null]);
    for (const [f,v] of Object.entries({q_ref_w_m2:'58',dt_ref_k:'10',n:'1',zusatz_prozent:'10',q_grenz_w_m2:'90'})) await fuellen(p,f,v);
    await p.locator('.kennzahlen').waitFor();
    await waehlen(p,'Leistungsansatz','tabelle');
    k=await kreisIst(p);
    assert.deepEqual([k.kennfeld,k.q_ref_w_m2,k.q_grenz_w_m2],[{raum_c:null,vorlauf_c:null,punkte:[]},undefined,90]);
    await fuellen(p,'raum_c','20');
    await fuellen(p,'vorlauf_c','35');
    await p.locator('#formular textarea').fill('25 50 25\n28;58;26\n31 66 27');
    await fuellen(p,'zusatz_prozent','10');
    const h=(await befund(p)).ergebnis.betrieb.kreise[0];
    assert.ok(Math.abs(h.aus_c-28)<1e-3 && Math.abs(h.nutz_w-580)<1e-3);
    await waehlen(p,'Leistungsansatz','aufbau');
    k=await kreisIst(p);
    assert.deepEqual([k.aufbau.abstand_mm,k.kennfeld,k.q_grenz_w_m2,k.zusatz_prozent],[null,undefined,undefined,undefined]);
    await waehlen(p,'Örtliche Temperaturspitze','beleg');
    assert.equal((await kreisIst(p)).oberflaeche.max_c,null);
    console.log('Leistungsansätze am Fußboden geprüft');
}

async function wandkennlinie(p) {
    await demo(p,'flaechen');
    await links(p,'Kreise');
    await waehlen(p,'Heizkreis oder Heizkörper','2');
    await waehlen(p,'Örtliche Temperaturspitze','beleg');
    for (const [f,v] of Object.entries({spitzenzuschlag_k:'1',alpha_w_m2k:'8'})) await fuellen(p,f,v);
    await feld(p,'max_c').fill('40');
    await feld(p,'beleg').nth(0).fill('Datenblatt');
    const h=(await befund(p)).ergebnis.betrieb.kreise[2].koerper[0];
    // 460 W auf 9 m² bei 8 W/(m²·K) über 20 °C Raumtemperatur.
    assert.ok(Math.abs(h.oberflaeche_mittel_c-(20+h.nutz_w/9/8))<1e-9);
    assert.ok(Math.abs(h.oberflaeche_oben_c-h.oberflaeche_mittel_c-1)<1e-9);
    await waehlen(p,'Leistungsansatz','umrechnung');
    let k=(await daten(p)).kreise[2];
    assert.deepEqual([k.umrechnung,k.oberflaeche,k.n],[{kh_null:null,kh_015:null,belag_m2k_w:null,einbau:'',beleg:''},undefined,undefined]);
    await waehlen(p,'Einbausituation','eingebettet');
    k=(await daten(p)).kreise[2];
    assert.equal(k.umrechnung.einbau,'eingebettet');
    await waehlen(p,'Einbausituation','');
    assert.ok(!('einbau' in (await daten(p)).kreise[2].umrechnung));
    assert.match(await anzeige(p),/Rechnung offen/);
    console.log('Wandkennlinie, Umrechnung und Temperaturspitze geprüft');
}

async function ringfelder(p) {
    await demo(p,'ring');
    await links(p,'Kreise');
    await p.locator('summary').filter({hasText:'Rohr vor der ersten Station'}).click();
    await knopf(p,'Anfangsrohr entfernen').click();
    assert.ok(!('davor' in (await daten(p)).kreise[0]));
    assert.match(await anzeige(p),/Höhen im Ring/);
    await knopf(p,'Anfangsrohr ergänzen').click();
    const leer={di_mm:null,laenge_m:null,hoehe_m:null,rauheit_mm:null,zeta:null,u_w_mk:null,umgebung_c:null};
    assert.deepEqual((await daten(p)).kreise[0].davor,leer);
    // Tauschen lässt die Rohre vor Ort.
    await demo(p,'ring');
    await links(p,'Kreise');
    const alt=(await daten(p)).kreise[0].stationen;
    await waehlen(p,'Station in Fließrichtung','3');
    assert.equal(await knopf(p.locator('#formular'),'Später').count(),0);
    await knopf(p.locator('#formular'),'Früher').click();
    const neu=(await daten(p)).kreise[0].stationen;
    assert.deepEqual(neu.map(h=>h.id),['Heizkörper 1','Heizkörper 2','Heizkörper 4','Heizkörper 3']);
    assert.deepEqual(neu.map(h=>h.danach),alt.map(h=>h.danach));
    await waehlen(p,'Station in Fließrichtung','0');
    assert.equal(await knopf(p.locator('#formular'),'Früher').count(),0);
    await waehlen(p,'Anschlussarmatur','RA-KEW');
    assert.equal(await feld(p,'station_kv').count(),0);
    await waehlen(p,'Anschlussarmatur','frei');
    const h=(await daten(p)).kreise[0].stationen[0];
    assert.deepEqual([h.armatur,h.anteil_max,h.station_kv,h.station_max_pa],[undefined,.35,2.5,60000]);
    console.log('Anfangsrohr, Reihenfolge und Stationsarmatur geprüft');
}

async function kaputteStruktur(p) {
    const {bad}=await vorlagen();
    const e=bad();
    e.abschnitte[0].hin=null;
    delete e.kreise[0].raum;
    await oeffnen(p,e);
    await links(p,'Rohre');
    assert.match(await p.locator('#formular').innerText(),/Eingabestruktur prüfen/);
    await knopf(p,'Netzdaten öffnen').click();
    assert.equal(await p.locator('#dialogtitel').innerText(),'Netzdaten bearbeiten');
    await knopf(p,'Abbrechen').click();
    await links(p,'Kreise');
    assert.equal(await imFormular(p,'Versorgter Raum').inputValue(),'');
    await waehlen(p,'Versorgter Raum','Bad');
    assert.equal((await daten(p)).kreise[0].raum,'Bad');
    assert.match(await anzeige(p),/Stamm · Vorlauf fehlt/);
    console.log('Unvollständige Struktur bleibt bedienbar');
}

module.exports=[anlagenfelder,pumpenkurve,bezeichnungen,rohrfelder,lastUndArmatur,leistungsansaetze,wandkennlinie,ringfelder,kaputteStruktur];
