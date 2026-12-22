'use strict';
// Gemeinsame Griffe der Browserprüfungen. Mit DBR_MESSUNG legt jede Seite ihre Rohabdeckung ab.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {pathToFileURL}=require('node:url');
const {chromium}=require(process.env.UIUX_PLAYWRIGHT??'playwright-core');
const executablePath=process.env.UIUX_CHROMIUM??chromium.executablePath();
const einzeldatei=pathToFileURL(path.resolve(__dirname,'../Heizungspruefer.html')).href;
const erwarte=(t,msg)=>assert.ok(t,msg);
const knapp=t=>t.slice(0,200);
const knopf=(p,name)=>p.getByRole('button',{name,exact:true});
const demo=(p,id)=>p.locator('#beispiel').selectOption(id);
const feld=(p,id)=>p.locator('[data-feld="'+id+'"]');
const anzeige=p=>p.locator('#anzeige').innerText();
const tab=(p,name)=>knopf(p.locator('#ansichten'),name).click();
const links=(p,name)=>knopf(p.locator('#eingabetabs'),name).click();
const dialog=p=>p.locator('#dialog');
// Beschriftung im ersten Textfeld des Labels. Bei Auswahllisten zählt sonst jede Option zum Namen.
const genau=text=>new RegExp('^'+text.replaceAll(/[.*+?^${}()|[\]\\]/g,String.raw`\$&`)+'$','u');
const beschriftet=(p,bereich,titel)=>p.locator(bereich+' label.feld')
    .filter({has:p.locator('span',{hasText:genau(titel)})}).locator('input,select,textarea');
const imFormular=(p,titel)=>beschriftet(p,'#formular',titel);
const imDialog=(p,titel)=>beschriftet(p,'#dialog',titel);

async function passt(p,ort) {
    const d=await p.evaluate(()=>({
        breite:document.documentElement.clientWidth,gesamt:document.documentElement.scrollWidth,
        code:document.body.innerText.match(/(\[object \w+\]|undefined|\bNaN\b|Infinity)/u)?.[0],
    }));
    assert.equal(d.gesamt,d.breite,ort+' · horizontales Rollen');
    assert.equal(d.code,undefined,ort+' · Platzhalter');
}
async function speichern(p,titel) {
    await knopf(p,'Speichern').click();
    const bereit=p.waitForEvent('download');
    await knopf(dialog(p),titel).click();
    const f=await bereit;
    const bytes=fs.readFileSync(await f.path());
    await f.delete();
    if (await dialog(p).isVisible()) await knopf(p,'Schließen').click();
    return bytes;
}
// Der Prüfbericht enthält Eingabe und Ergebnis, der Entwurf nur die Eingabe.
const befund=async p=>JSON.parse(await speichern(p,'Prüfbericht als JSON'));
const entwurf=async p=>JSON.parse(await speichern(p,'Entwurf als JSON')).eingabe;
async function eingabe(p,text) {
    await p.locator('#datei').setInputFiles({name:'Anlage.json',mimeType:'application/json',buffer:Buffer.from(text)});
}

// Entwürfe zeigen vor der Übernahme einen Hinweis, vollständige Anlagen öffnen direkt.
async function oeffnen(p,e) {
    await eingabe(p,JSON.stringify({format:'eaf.dbr.entwurf/1',eingabe:e}));
    await knopf(dialog(p),'Auswahl öffnen').click();
}
// Aktueller Eingabestand aus dem JSON-Editor, ohne ihn zu verändern.
async function daten(p) {
    await knopf(p,'JSON').click();
    const text=await p.locator('#dialog textarea').inputValue();
    await knopf(dialog(p),'Abbrechen').click();
    return JSON.parse(text);
}
async function json(p,e) {
    await knopf(p,'JSON').click();
    await p.locator('#dialog textarea').fill(typeof e==='string'?e:JSON.stringify(e));
    await knopf(dialog(p),'Übernehmen').click();
}
const waehlen=(p,titel,wert)=>imFormular(p,titel).selectOption(wert);
const fuellen=(p,id,wert)=>feld(p,id).fill(wert);
const meldung=async(p,muster)=>assert.match(await p.locator('#hinweis').innerText(),muster);
const dialogfehler=async(p,muster)=>assert.match(await p.locator('#dialogfehler').innerText(),muster);
const vorlagen=()=>import('../hydraulik/beispiele.mjs');

let nummer=0;
async function seite(browser,url=einzeldatei,optionen={}) {
    const p=await browser.newPage({viewport:{width:1280,height:840},colorScheme:'light',offline:true,...optionen});
    const fehler=[];
    p.setDefaultTimeout(4500);
    p.on('pageerror',err=>fehler.push(err.message));
    p.on('console',m=>{if(m.type()==='error') fehler.push(knapp(m.text()));});
    p.on('request',r=>{if (!/^(file|data|blob):/.test(r.url()))fehler.push('Externer Abruf');});
    if (process.env.DBR_MESSUNG) await p.coverage.startJSCoverage({resetOnNavigation:false,reportAnonymousScripts:true});
    await p.goto(url);
    await p.locator('.kennzahlen').waitFor();
    return {p,fehler};
}
async function ende({p,fehler}) {
    if (process.env.DBR_MESSUNG) {
        const daten=await p.coverage.stopJSCoverage();
        const name='seite-'+process.pid+'-'+(++nummer)+'.json';
        fs.writeFileSync(path.join(process.env.DBR_MESSUNG,name),JSON.stringify(daten));
    }
    await p.close();
    assert.deepEqual(fehler,[]);
}

module.exports={chromium,executablePath,erwarte,knapp,knopf,demo,feld,anzeige,tab,links,dialog,imFormular,imDialog,beschriftet,
    passt,speichern,befund,entwurf,eingabe,oeffnen,daten,json,waehlen,fuellen,meldung,dialogfehler,vorlagen,seite,ende};
