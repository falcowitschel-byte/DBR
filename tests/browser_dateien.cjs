'use strict';
// Dateiimport, JSON-Editor, Speichern und Kataloge. Katalogwege nur mit den Dateien aus DBR_BERICHT.
const fs=require('node:fs');
const os=require('node:os');
const path=require('node:path');
const assert=require('node:assert/strict');
const {pathToFileURL}=require('node:url');
const {knopf,demo,anzeige,links,dialog,imDialog,eingabe,oeffnen,daten,json,waehlen,fuellen,meldung,dialogfehler,
    befund,vorlagen,seite,ende}=require('./browserhilfe.cjs');

const hinweis=p=>p.locator('#hinweis');
const titelIst=async(p,text)=>assert.equal(await p.locator('#dialogtitel').innerText(),text);

async function dateifehler(p) {
    await demo(p,'dach');
    const vorher=await daten(p);
    // Ohne Auswahl passiert nichts.
    await p.locator('#datei').setInputFiles([]);
    await p.locator('#datei').dispatchEvent('change');
    assert.equal(await hinweis(p).innerText(),'');
    const ordner=fs.mkdtempSync(path.join(os.tmpdir(),'dbr-datei-'));
    try {
        const gross=path.join(ordner,'gross.json');
        fs.writeFileSync(gross,'');
        fs.truncateSync(gross,32*1024*1024+1);
        await p.locator('#datei').setInputFiles(gross);
        await hinweis(p).filter({hasText:'Datei größer als 32 MiB'}).waitFor();
        const latin=path.join(ordner,'latin.json');
        fs.writeFileSync(latin,Buffer.from([0x22,0xe4,0x22]));
        await p.locator('#datei').setInputFiles(latin);
        await hinweis(p).filter({hasText:/nicht übernommen(?!.*32 MiB)/}).waitFor();
    } finally {fs.rmSync(ordner,{recursive:true});}
    for (const [id,name] of [['armaturen','Ventilkatalog'],['produkte','Katalog']]) {
        await p.locator('#'+id).setInputFiles({name:'x.json',mimeType:'application/json',buffer:Buffer.from('{}')});
        await hinweis(p).filter({hasText:'Dateigröße weicht vom geprüften '+name+' ab'}).waitFor();
    }
    assert.deepEqual(await daten(p),vorher);
    console.log('Leere, zu große, falsch kodierte und fremde Dateien abgewiesen');
}

async function auswahlImport(p) {
    const {bad,dach}=await vorlagen();
    await demo(p,'ring');
    // Während der Import eintrifft, ist schon ein anderer Dialog offen.
    await knopf(p,'Speichern').click();
    await eingabe(p,JSON.stringify({format:'eaf.dbr.pruefung/1',netz:{anlagen:[{eingabe:bad()},{eingabe:dach()}]}}));
    await p.locator('#importauswahl').waitFor();
    await titelIst(p,'Anlage übernehmen');
    await p.locator('#importauswahl').selectOption('1');
    await knopf(dialog(p),'Auswahl öffnen').click();
    assert.deepEqual(await daten(p),dach());
    // Die leere Zeile steht für die geöffnete Anlage und lädt nichts.
    await p.locator('#beispiel').selectOption('');
    assert.deepEqual(await daten(p),dach());
    console.log('Auswahl aus einem Prüfbericht übernommen');
}

async function jsoneditor(p) {
    const {dach}=await vorlagen();
    await demo(p,'bad');
    const vorher=await daten(p);
    await json(p,'{"format":');
    await dialogfehler(p,/JSON/);
    await json2(p,JSON.stringify({...vorher,raeume:null}));
    await dialogfehler(p,/Kein lesbarer Anlagenentwurf/);
    await knopf(dialog(p),'Abbrechen').click();
    assert.deepEqual(await daten(p),vorher);
    // Weniger Räume als zuvor gewählt. Die Ansicht springt auf den ersten vorhandenen.
    await demo(p,'mischhaus');
    await links(p,'Räume');
    await waehlen(p,'Raum','6');
    await json(p,dach());
    assert.equal(await p.locator('#formular input[data-feld=id]').inputValue(),'Wohnen DG');
    assert.match(await anzeige(p),/Raumbilanz/);
    await knopf(p,'Zurück').click();
    assert.equal((await daten(p)).raeume.length,vorher.raeume.length+7);
    console.log('JSON-Editor mit Fehlern, Übernahme und Rückweg geprüft');
}
// Der Editor ist nach einem Fehler noch offen.
async function json2(p,text) {
    await p.locator('#dialog textarea').fill(text);
    await knopf(dialog(p),'Übernehmen').click();
}

const wuerdeWarnen=p=>p.evaluate(()=>{
    const e=new Event('beforeunload',{cancelable:true});
    window.dispatchEvent(e);
    return e.defaultPrevented;
});

async function sichern(p) {
    await demo(p,'dach');
    assert.equal(await wuerdeWarnen(p),false);
    await p.locator('summary').filter({hasText:'Anlagenname und Herkunft'}).click();
    await fuellen(p,'name','***');
    assert.equal(await wuerdeWarnen(p),true);
    await knopf(p,'Speichern').click();
    const bereit=p.waitForEvent('download');
    await knopf(dialog(p),'Eingabe als JSON').click();
    const f=await bereit;
    assert.equal(f.suggestedFilename(),'Heizung-Netz.json');
    await f.delete();
    assert.equal(await wuerdeWarnen(p),false);
    console.log('Dateiname und Warnung vor Datenverlust geprüft');
}

// Beschädigte eingebettete Kataloge. Die Rechnung läuft ohne sie weiter.
async function internDefekt(_p,browser) {
    const ordner=fs.mkdtempSync(path.join(os.tmpdir(),'dbr-intern-'));
    try {
        const html=fs.readFileSync(path.join(__dirname,'../Heizungspruefer.html'),'utf8');
        const datei=path.join(ordner,'intern.html');
        fs.writeFileSync(datei,html.replace('<!-- Interne Kataloge -->','<template id="intern">AAAA.AAAA</template>'));
        const s=await seite(browser,pathToFileURL(datei).href);
        await meldungWarten(s.p,/Interne Kataloge nicht übernommen/);
        assert.equal(await s.p.locator('#herkunft').innerText(),'Interne Gegenrechnung');
        assert.match(await anzeige(s.p),/334 W/);
        await links(s.p,'Kreise');
        await knopf(s.p,'Katalog laden').waitFor();
        await ende(s);
    } finally {fs.rmSync(ordner,{recursive:true});}
    console.log('Beschädigte interne Kataloge werden gemeldet');
}
const meldungWarten=(p,muster)=>hinweis(p).filter({hasText:muster}).waitFor();

const bericht=name=>path.join(process.env.DBR_BERICHT,name);
async function dateiwahl(p,titel,name,vorher=async()=>{}) {
    const [wahl]=await Promise.all([p.waitForEvent('filechooser'),knopf(p.locator('#formular'),titel).click()]);
    await vorher();
    await wahl.setFiles(bericht(name));
}

async function artikelwahl(_p,browser) {
    if (!process.env.DBR_BERICHT) return;
    const s=await seite(browser);
    const p=s.p;
    // Bis zur Dateiwahl wurde der Kreis zurückgenommen. Der Katalog bleibt geladen, zugeordnet wird nichts.
    await links(p,'System');
    await fuellen(p,'vorlauf_c','44');
    await links(p,'Kreise');
    await dateiwahl(p,'Katalog laden','Heizkoerper-Katalog.json',()=>knopf(p,'Zurück').click());
    await meldungWarten(p,/Heizkörperkatalog geladen/);
    assert.equal(await dialog(p).isVisible(),false);
    await demo(p,'ring');
    await links(p,'Kreise');
    await knopf(p,'Artikel auswählen').click();
    await dialog(p).locator('input').fill('korrekturprobe 046/0700');
    const erster=dialog(p).locator('.artikel button').first();
    assert.match(await erster.innerText(),/ · Korrekturprobe$/);
    await erster.click();
    const h=(await daten(p)).kreise[0].stationen[0];
    assert.equal(h.katalog.hinweis,'Korrekturprobe');
    assert.deepEqual([h.norm_w,h.n,h.bezug_c],[h.katalog.norm_w,h.katalog.n,[75,65,20]]);
    await knopf(p,'Katalogbezug lösen').click();
    const frei=(await daten(p)).kreise[0].stationen[0];
    assert.ok(!('katalog' in frei) && frei.norm_w===h.norm_w);
    await ende(s);
    const zweite=await seite(browser);
    await demo(zweite.p,'ring');
    await links(zweite.p,'Kreise');
    await dateiwahl(zweite.p,'Katalog laden','Heizkoerper-Katalog.json');
    await dialog(zweite.p).locator('.artikel button').first().waitFor();
    await titelIst(zweite.p,'Heizkörper übernehmen');
    await ende(zweite);
    console.log('Artikelwahl am Ring, Korrekturprobe und verfallenes Ziel geprüft');
}

const netzspalte=p=>dialog(p).locator('tbody tr td:last-child').allInnerTexts();
async function stufen(p,e) {
    await oeffnen(p,e);
    await links(p,'Kreise');
    await knopf(p.locator('#formular'),e.kreise[0].thermostat?'Stufen vergleichen':'Ventil auswählen').click();
    await knopf(dialog(p),'Alle Stufen rechnen').click();
}

async function ventilwahl(_p,browser) {
    if (!process.env.DBR_BERICHT) return;
    const {dach}=await vorlagen();
    const s=await seite(browser);
    const p=s.p;
    await p.locator('#armaturen').setInputFiles(bericht('Ventil-Katalog.json'));
    await meldungWarten(p,/Ventilkatalog geladen/);
    // Großzügiges Netz mit kleinem Druck. Alle Hinweise außer der Stufe entfallen.
    const e=dach(16,50);
    e.pumpe.dp_pa=9000;
    delete e.v_warn_m_s;
    delete e.r_warn_pa_m;
    await stufen(p,e);
    // Mit weiterer Stufe kommt mehr Wasser an. Erst fehlt Last, ab einer Stufe ist sie gedeckt.
    const ruhig=await netzspalte(p);
    assert.equal(ruhig.length,8);
    const ab=ruhig.indexOf('Gedeckt');
    assert.ok(ab>0 && ruhig.every((t,i)=>t===(i<ab?'Last fehlt':'Gedeckt')),ruhig.join());
    await knopf(p,'Schließen').click();
    e.pumpe.dp_pa=45000;
    await stufen(p,e);
    assert.ok((await netzspalte(p)).includes('Geräusch prüfen'));
    await knopf(p,'Schließen').click();
    // Eine Einsatzgrenze an anderer Stelle sperrt das ganze Netz.
    const grenze=dach(16);
    grenze.kreise[1].ventil_max_pa=1;
    await stufen(p,grenze);
    assert.ok((await netzspalte(p)).every(t=>t==='Grenze'));
    await knopf(p,'Schließen').click();
    e.vorlauf_c=null;
    await stufen(p,e);
    assert.match(await dialog(p).innerText(),/Vorlauf \[°C\] – Zahl zwischen/);
    assert.equal(await dialog(p).locator('table').count(),0);
    await knopf(p,'Schließen').click();
    // Xp 0,5 K gibt es nur bei zwei Armaturen. Beim Wechsel gilt wieder ein belegter Wert.
    await demo(p,'dach');
    await links(p,'Kreise');
    await knopf(p.locator('#formular'),'Ventil auswählen').click();
    await p.locator('#armaturtyp').selectOption('DAN11A012000015003');
    await imDialog(p,'Regeldifferenz Xp').selectOption('0.5');
    await p.locator('#stufe').selectOption('3');
    await p.locator('#armaturtyp').selectOption('DAN11A001000010001');
    assert.equal(await imDialog(p,'Regeldifferenz Xp').inputValue(),'1');
    assert.equal(await p.locator('#stufe').inputValue(),'3');
    await knopf(dialog(p),'Stufe übernehmen').click();
    const k=(await daten(p)).kreise[0];
    assert.deepEqual([k.thermostat.id,k.thermostat.xp_k,k.thermostat.stufe,k.ventil_max_pa],['DAN11A001000010001',1,'3',60000]);
    // Das Geräusch am anderen Heizkörper gehört nicht zu diesen Stufen.
    const zwei=dach(16);
    zwei.pumpe.dp_pa=22000;
    Object.assign(zwei.kreise[1],{thermostat:k.thermostat,ventil_kv:k.ventil_kv,ventil_max_pa:60000});
    await stufen(p,zwei);
    const spalte=await netzspalte(p);
    assert.equal(spalte[0],'Geräusch prüfen');
    assert.notEqual(spalte[7],'Geräusch prüfen');
    await knopf(p,'Schließen').click();
    const geraeusch=(await befund(p)).ergebnis.hinweise.filter(h=>h.code==='GERAEUSCH').map(h=>h.ort);
    assert.ok(geraeusch.includes('Flachheizkörper EG'));
    await ende(s);
    console.log('Ventilstufen mit Grenze, Geräusch, Fehlbetrag und Deckung geprüft');
}

module.exports=[dateifehler,auswahlImport,jsoneditor,sichern,internDefekt,artikelwahl,ventilwahl];
