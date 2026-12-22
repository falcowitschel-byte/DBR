'use strict';
// In Chromium ausschließlich die gebaute Einzeldatei prüfen. Fachliche Vergleiche laufen separat.
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {pathToFileURL}=require('node:url');
const {execFileSync}=require('node:child_process');
const {chromium,executablePath,erwarte,knapp,knopf,demo,feld,anzeige,tab,links,
    passt,speichern,eingabe,seite,ende}=require('./browserhilfe.cjs');

async function start(p) {
    await demo(p,'bad');
    assert.match(await anzeige(p),/334 W/);
    const text=await p.locator('#ergebniskopf').innerText();
    assert.match(text,/Prüfung offen/);
    await knopf(p,'Dunkel').click();
    assert.equal(await p.locator('html').getAttribute('data-theme'),'dark');
    await knopf(p,'Hell').click();
    await feld(p,'vorlauf_c').fill('x');
    erwarte(!(await p.locator('.kennzahlen').count()),'Veraltete Werte nach Eingabefehler');
    assert.match(await anzeige(p),/Rechnung offen/);
    erwarte(await knopf(p,'Drucken').isDisabled(),'Drucken bei Fehler');
    const entwurf=JSON.parse(await speichern(p,'Entwurf als JSON'));
    assert.equal(entwurf.eingabe.vorlauf_c,null);
    await knopf(p,'Zurück').click();
    assert.equal(await feld(p,'vorlauf_c').inputValue(),'45');
    await knopf(p,'Wiederholen').click();
    await feld(p,'vorlauf_c').fill('44,8');
    assert.match(await p.locator('.kennzahlen').innerText(),/44,8/);
    await feld(p,'quellenmaximum_c').fill('60');
    assert.match(await p.locator('#ergebniskopf').innerText(),/Einsatzgrenze/);
    await demo(p,'bad');
    await knopf(p,'Fußboden Bad').click();
    assert.match(await anzeige(p),/RTL-Sollwert/);
    await knopf(p,'Kreis bearbeiten').click();
    assert.equal(await feld(p,'soll_c').inputValue(),'32');
    await feld(p,'soll_c').fill('30');
    const json=JSON.parse(await speichern(p,'Prüfbericht als JSON'));
    assert.equal(json.eingabe.kreise[1].rtl.soll_c,30);
    erwarte(json.ergebnis.betrieb.kreise[1].aus_c<=30.00001);
    const csv=await speichern(p,'Rohre');
    assert.match(csv.toString(),/Badabzweig/);
    await demo(p,'dach');
    assert.match(await anzeige(p),/412 W/);
    await tab(p,'Leitungsweg');
    assert.match(await anzeige(p),/Steigleitung DG/);
    await tab(p,'Varianten');
    await p.locator('#variation').selectOption('rohr/Steigleitung DG');
    const v=JSON.parse(await speichern(p,'Prüfbericht als JSON')).varianten;
    assert.equal(v.daten.length,8);
    erwarte(v.daten[0].fehlend_w>650 && v.daten[5].fehlend_w<.01);
    await knopf(p,'Stand merken').click();
    await links(p,'Rohre');
    await p.locator('#formular select').first().selectOption('1');
    await feld(p,'di_mm').fill('16');
    assert.match(await anzeige(p),/Gemerkt/);
    assert.doesNotMatch(await p.locator('#ergebniskopf').innerText(),/fehlen/);
    await tab(p,'Räume');
    await knopf(p,'Offen').click();
    const ergebnis=JSON.parse(await speichern(p,'Prüfbericht als JSON'));
    erwarte(ergebnis.ergebnis.offen);
    await demo(p,'bad');
    await eingabe(p,JSON.stringify(ergebnis));
    await p.locator('#ergebniskopf [aria-pressed=true]').filter({hasText:'Offen'}).waitFor();
    assert.equal((await speichern(p,'Eingabe als JSON')).toString().trim(),JSON.stringify(ergebnis.eingabe,null,2));
    console.log('Eingaben, Grenzen, CSV, Rückgängig, Varianten und JSON geprüft');
}

async function mischen(p) {
    await demo(p,'weiter');
    await knopf(p,'Kreis ergänzen').click();
    await p.locator('#neueart').selectOption('rtl');
    await p.getByLabel('Gewünschter Anteil W').fill('400');
    await knopf(p,'Heizkreis einfügen').click();
    const d=JSON.parse(await speichern(p,'Prüfbericht als JSON'));
    const k=d.eingabe.kreise;
    assert.equal(k.at(-1).von,k[0].von);
    assert.equal(k.at(-1).raum,k[0].raum);
    assert.equal(k[0].ziel_w,'rest');
    assert.ok(k.at(-1).rtl);
    assert.equal(d.ergebnis.betrieb.kreise.length,3);
    erwarte(d.ergebnis.betrieb.raeume[0].fehlend_w<.01);
    await p.getByLabel('Armaturen im Bodenkreis').selectOption('rtl');
    await feld(p,'ziel_w').fill('125');
    const nur=JSON.parse(await speichern(p,'Prüfbericht als JSON'));
    const heiz=nur.ergebnis.betrieb.kreise.at(-1);
    assert.ok(heiz.nutz_w>125 && heiz.weg.ventil_gesamt_pa===null && heiz.weg.rtl_gesamt_pa>0);
    await demo(p,'ring');
    await tab(p,'Heizflächen');
    await p.locator('figure svg').waitFor();
    await knopf(p,'Kreis bearbeiten').click();
    await knopf(p,'Später').click();
    assert.equal(await p.locator('#formular').getByLabel('Station in Fließrichtung').inputValue(),'1');
    await knopf(p,'Zurück').click();
    await p.getByLabel('Anschlussarmatur').selectOption('RA-KE');
    const ring=JSON.parse(await speichern(p,'Eingabe als JSON'));
    assert.equal(ring.kreise[0].stationen[0].station_kv,2.5);
    await p.getByLabel('Anschlussarmatur').selectOption('rohre');
    assert.match(await anzeige(p),/Rechnung offen/);
    const teil=JSON.parse(await speichern(p,'Entwurf als JSON')).eingabe.kreise[0].stationen[0];
    assert.ok(teil.anschluss.bypass && !('station_kv' in teil) && !('armatur' in teil));
    await p.getByLabel('Anschlussarmatur').selectOption('frei');
    await feld(p,'anteil_max').fill('0,35');
    await feld(p,'station_kv').fill('2,4');
    await p.locator('.kennzahlen').waitFor();
    await demo(p,'rohre');
    await links(p,'Räume');
    await feld(p,'id').fill('Stube');
    await feld(p,'id').press('Tab');
    const stube=JSON.parse(await speichern(p,'Eingabe als JSON')).kreise[0].stationen[0];
    assert.deepEqual([stube.raum,stube.anschluss.hin.in_raum,stube.anschluss.bypass.in_raum],['Stube','Stube','Stube']);
    console.log('RTL neben Flachheizkörper, Einrohrstationen und Armatur geprüft');
}

let maximum=0;
function vergleich(a,b,pfad) {
    if (typeof b==='number') {
        const d=Math.abs(a-b);
        assert.ok(Number.isFinite(a) && d<1e-8+1e-9*Math.abs(b),pfad+' · '+a+' und '+b);
        maximum=Math.max(maximum,d);
    } else if (b && typeof b==='object') {
        assert.equal(Array.isArray(a),Array.isArray(b),pfad);
        assert.deepEqual(Object.keys(a),Object.keys(b),pfad);
        for (const k of Object.keys(b)) vergleich(a[k],b[k],pfad+'.'+k);
    } else assert.equal(a,b,pfad);
}
async function oberflaeche(p) {
    const namen=['bad','dach','weiter','kalt','eng','ring','flaechen','mischhaus','produkt','estrich','eingebettet','rohre'];
    for (const id of namen) {
        await demo(p,id);
        await p.locator('.kennzahlen').waitFor();
        const d=JSON.parse(await speichern(p,'Prüfbericht als JSON'));
        const {pruefen}=await import('../hydraulik/befund.mjs');
        vergleich(d.ergebnis,JSON.parse(JSON.stringify(pruefen(d.eingabe))),id);
        for (const t of ['Räume','Leitungsweg','Heizflächen','Varianten','Quellen']) {
            await tab(p,t);
            await passt(p,id+' '+t);
        }
        for (const t of ['System','Räume','Rohre','Kreise']) {
            await links(p,t);
            await passt(p,id+' '+t);
        }
        await tab(p,'Heizflächen');
        for (let i=0;i<d.eingabe.kreise.length;i++) {
            await p.locator('#formular select').first().selectOption(String(i));
            await passt(p,id+' '+i);
        }
    }
    await demo(p,'bad');
    const bytes=await p.pdf({format:'A4',printBackground:true});
    const text=execFileSync('pdftotext',['-','-'],{input:bytes}).toString();
    assert.match(text,/334 W/);
    assert.match(text,/Prüf|Nachweise/);
    assert.match(text,/Badabzweig/);
    assert.doesNotMatch(text,/Datei öffnen|NaN|undefined/);
    console.log('Zwölf Netze mit Browser und Modul, Eingabe- und Ausgabeseiten, PDF geprüft. Größte absolute Differenz',maximum);
}

async function groessen(p) {
    await demo(p,'mischhaus');
    for (const width of [320,375,390,620,621,768,910,1024,1040,1150,1440,1920]) {
        await p.setViewportSize({width,height:840});
        for (const k of ['Räume','Leitungsweg','Heizflächen','Varianten','Quellen']) {
            await tab(p,k);
            await passt(p,width+' '+k);
        }
    }
    console.log('60 Ansichten des gemischten Netzes geprüft');
}

async function importprobe(p) {
    await demo(p,'bad');
    await eingabe(p,'{"a":1,"\\u0061":2}');
    await p.locator('#hinweis').filter({hasText:'Doppelter'}).waitFor();
    assert.match(await anzeige(p),/334 W/);
    const e=JSON.parse(await speichern(p,'Eingabe als JSON'));
    e.raeume[0].beleg='<img src=x onerror=alert(1)>';
    await eingabe(p,JSON.stringify(e));
    await p.locator('#auswahl select option[value=""]').waitFor({state:'attached'});
    await tab(p,'Quellen');
    assert.match(await anzeige(p),/onerror=alert/);
    assert.equal(await p.locator('#anzeige img').count(),0);
    console.log('Mehrdeutige Datei verworfen, Text bleibt Text');
    if (!process.env.DBR_BERICHT) return;
    const pruefung=path.join(process.env.DBR_BERICHT,'Pruefung.json');
    const katalog=path.join(process.env.DBR_BERICHT,'Heizkoerper-Katalog.json');
    await p.locator('#datei').setInputFiles(pruefung);
    await p.locator('#importauswahl').waitFor();
    const wahl=await p.locator('#importauswahl option').allInnerTexts();
    assert.equal(wahl.filter(t=>t.startsWith('DBR ·')).length,8);
    await knopf(p,'Auswahl öffnen').click();
    assert.match(await anzeige(p),/Rechnung offen/);
    const erster=JSON.parse(await speichern(p,'Entwurf als JSON'));
    assert.equal(erster.eingabe.pumpe.dp_pa,null);
    await demo(p,'bad');
    await links(p,'Kreise');
    const [chooser]=await Promise.all([p.waitForEvent('filechooser'),knopf(p,'Katalog laden').click()]);
    await chooser.setFiles(katalog);
    await p.locator('.artikel button').first().waitFor();
    const n=await p.locator('.artikel .info').innerText();
    assert.match(n,/38.771/);
    await p.locator('#dialog input').fill('Buderus');
    await p.locator('.artikel button').first().click();
    await knopf(p,'Katalogbezug lösen').waitFor();
    const art=JSON.parse(await speichern(p,'Eingabe als JSON'));
    erwarte(art.kreise[0].katalog.quelle.includes('Buderus'));
    console.log('8 DBR-Entwürfe und Heizkörperkatalog mit 38.771 Varianten geprüft');
    await demo(p,'bad');
    await links(p,'Kreise');
    const [datei]=await Promise.all([p.waitForEvent('filechooser'),knopf(p,'Ventilkatalog laden').click()]);
    await datei.setFiles(path.join(process.env.DBR_BERICHT,'Ventil-Katalog.json'));
    await p.locator('#armaturtyp').waitFor();
    assert.equal(await p.locator('#armaturtyp option').count(),90);
    await knopf(p,'Alle Stufen rechnen').click();
    assert.equal(await p.locator('#dialog tbody tr').count(),8);
    await p.locator('#stufe').selectOption('4');
    await knopf(p,'Stufe übernehmen').click();
    const st=JSON.parse(await speichern(p,'Prüfbericht als JSON'));
    const h=st.eingabe.kreise[0];
    assert.equal(h.ventil_kv,.25);
    assert.equal(h.thermostat.stufe,'4');
    erwarte(!st.ergebnis.hinweise.some(x=>x.code==='ARTIKEL_OFFEN'));
    h.thermostat.bezeichnung='Unbekannt';
    await eingabe(p,JSON.stringify(st.eingabe));
    await p.locator('#anzeige').filter({hasText:'Ventilkatalog weichen ab'}).waitFor();
    assert.equal(await p.locator('.kennzahlen').count(),0);
    console.log('90 Ventilvarianten, acht gerechnete Stufen und Fremdkennlinie geprüft');
    if (!process.env.DBR_CAB) return;
    await p.locator('#datei').setInputFiles(process.env.DBR_CAB);
    await p.locator('#importauswahl').waitFor();
    const werte=await p.locator('#importauswahl option').allInnerTexts();
    erwarte(werte.length>=5 && werte.every(t=>t.includes('CAB')));
    await knopf(p,'Auswahl öffnen').click();
    const cab=JSON.parse(await speichern(p,'Entwurf als JSON'));
    assert.equal(cab.eingabe.abschnitte[0].hin.di_mm,null);
    console.log('CAB-Entwürfe geprüft',werte.length);
}
async function intern(p,browser) {
    if (!process.env.DBR_BERICHT) return;
    const datei=path.join(process.env.DBR_BERICHT,'Heizungspruefer-intern.html');
    const s=await seite(browser,pathToFileURL(datei).href);
    p=s.p;
    await p.locator('#herkunft').filter({hasText:'38.771'}).waitFor();
    await links(p,'Kreise');
    await knopf(p,'Artikel auswählen').click();
    assert.match(await p.locator('.artikel .info').innerText(),/38.771/);
    await knopf(p,'Schließen').click();
    await knopf(p,'Ventil auswählen').click();
    assert.equal(await p.locator('#armaturtyp option').count(),90);
    await knopf(p,'Schließen').click();
    await passt(p,'Interne Einzeldatei');
    await ende(s);
    console.log('Private Einzeldatei mit beiden Katalogen geprüft');
}

// Die Importprobe lädt die Kataloge in die gemeinsame Seite und steht deshalb hinten.
const pruefungen=[start,mischen,oberflaeche,groessen,...require('./browser_dialoge.cjs'),...require('./browser_felder.cjs'),
    ...require('./browser_ansichten.cjs'),...require('./browser_dateien.cjs'),importprobe,intern];

async function lauf() {
    const browser=await chromium.launch({executablePath,headless:true});
    const s=await seite(browser);
    try {
        for (const test of pruefungen) {
            if (!process.argv[2] || process.argv.includes(test.name)) await test(s.p,browser);
        }
        await ende(s);
        console.log('Ohne Netzwerk, Browserfehler oder externe Anfragen');
    } catch (e) {
        if (!s.p.isClosed()) {
            console.error('Fehler im Browser',s.fehler,knapp(await s.p.locator('#hinweis').innerText()),knapp(await anzeige(s.p)));
        }
        throw e;
    } finally {await browser.close();}
}
lauf().catch(err=>{console.error(err);process.exitCode=1;});
