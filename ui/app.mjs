import {$,info,block,zeile,h2,h3,knopf,auswahl,tabs,schliessen,notiz,meldung} from './dom.mjs';
import {internerStand} from './intern.mjs';
import {aktionen} from './aktionen.mjs';
import {system,raum,abschnitt} from './felder.mjs';
import {kreis} from './heizflaechen.mjs';
import {status,ergebniskopf,raeume,netz,geraete,druckansicht} from './anzeige.mjs';
import {varianten,quellen} from './vergleich.mjs';
import {speichern,dateien,jsonEditor} from './datei.mjs';
import {beispiele,dach,einrohrRohre,estrich,eingebettet} from '../hydraulik/beispiele.mjs';
import {produktfall} from '../hydraulik/produktfall.mjs';
import {FORMAT} from '../hydraulik/eingabe.mjs';
import {pruefen} from '../hydraulik/befund.mjs';


const muster={...beispiele(),eng:dach(6),estrich:estrich(),produkt:produktfall(),eingebettet:eingebettet(),
    rohre:einrohrRohre()};
const namen={bad:'Bad mit RTL und Heizkörper',dach:'Dachgeschoss · 8 mm',weiter:'Dachgeschoss · 16 mm',
    kalt:'Dachgeschoss · 38 °C',eng:'Dachgeschoss · 6 mm',flaechen:'Boden, Wand und Decke',
    ring:'Einrohrring · vier Stationen',mischhaus:'Alle fünf Systeme mit RTL',
    estrich:'Fußboden · Zementestrich',produkt:'Kennfelder am Verteiler',eingebettet:'Wand und Decke · Umrechnung',
    rohre:'Einrohrring · Bypass aus Rohrstücken'};
const links={system:'System',raum:'Räume',leitung:'Rohre',kreis:'Kreise'};
const rechts={raum:'Räume',netz:'Leitungsweg',geraete:'Heizflächen',varianten:'Varianten',quellen:'Quellen'};
const eingabe={system,raum,leitung:abschnitt,kreis};
const ausgabe={raum:raeume,netz,geraete,varianten,quellen};
const leer=()=>({format:FORMAT,name:'Neue Anlage',art:'projekt',vorlauf_c:null,quellenmaximum_c:null,cp_wh_kgk:null,
    pumpe:{dp_pa:null,beleg:''},raeume:[],abschnitte:[],kreise:[]});
const positionen=()=>({raum:0,leitung:0,kreis:0,station:0});
const verlauf=[], spaeter=[];
let gruppe;
const s={e:null,z:null,pos:positionen(),eingabe:'system',ansicht:'raum',kreisIndex:0,raum:null,
    merker:null,katalog:null,ventile:null,wartet:null,weg:'temperatur',varianten:null,offen:false,gesichert:''};

function stand() {
    const {e,pos,eingabe,ansicht,kreisIndex,raum,offen,wahl,gesichert}=s;
    return structuredClone({e,pos,eingabe,ansicht,kreisIndex,raum,offen,wahl,gesichert});
}

function aendern(aktion,neu=true,folge=null) {
    if (!folge || folge!==gruppe) {
        verlauf.push(stand());
        if (verlauf.length>30) verlauf.shift();
        gruppe=folge;
    }
    spaeter.length=0;
    s.wahl='';
    $('hinweis').replaceChildren();
    aktion();
    rechnen(neu);
}

function schritt(rueck) {
    const [von,nach]=rueck?[verlauf,spaeter]:[spaeter,verlauf];
    gruppe=null;
    nach.push(stand());
    Object.assign(s,von.pop());
    $('hinweis').replaceChildren();
    rechnen(true);
}

function laden(e,offen=false,wahl='') {
    function anwenden() {
        Object.assign(s,{e:structuredClone(e),wahl,offen,raum:e.raeume[0]?.id,kreisIndex:0,
            pos:positionen(),eingabe:'system',ansicht:'raum',weg:'temperatur',merker:null,gesichert:JSON.stringify(e)});
    }
    if (s.e) aendern(anwenden);
    else {anwenden();rechnen(true);}
}

function waehlen() {
    const optionen=[['neu','Neue Anlage anlegen'],...Object.entries(namen)];
    if (!s.wahl) optionen.unshift(['',s.e.name||'In Bearbeitung']);
    const titel=s.e.art==='beispiel'?'Rechenbeispiel':'Projekteingabe';
    const vorlage=auswahl(titel,s.wahl,optionen,key=>{
        if (key) laden(key==='neu'?leer():muster[key],false,key);
    },'beispiel');
    $('auswahl').replaceChildren(vorlage);
}

function anlage() {
    const rueck=knopf('Zurück',()=>schritt(true),'','zurueck');
    const vor=knopf('Wiederholen',()=>schritt(false),'','weiter');
    rueck.disabled=!verlauf.length;
    vor.disabled=!spaeter.length;
    $('bearbeiten').replaceChildren(rueck,vor,knopf('JSON',()=>jsonEditor(s),'textknopf','daten'));
    waehlen();
}

function wiederherstellen(container,kind) {
    const key=d=>d.querySelector('summary')?.textContent;
    const offen=new Set([...container.querySelectorAll('details[open]')].map(key));
    container.replaceChildren(kind);
    for (const d of container.querySelectorAll('details')) if (offen.has(key(d))) d.open=true;
}

function eingaben() {
    tabs('eingabetabs',links,s.eingabe,k=>wechsel(k));
    try {
        wiederherstellen($('formular'),eingabe[s.eingabe](s));
    } catch (e) {
        $('formular').replaceChildren(notiz('Eingabestruktur prüfen. '+e.message,'abweichung'),
            knopf('Netzdaten öffnen',()=>jsonEditor(s),'','daten'));
    }
}

function wechsel(k,i,j) {
    if (i!==undefined) s.pos[k]=i;
    if (k==='raum') s.raum=s.e.raeume[s.pos.raum]?.id;
    if (k==='kreis') {
        s.pos.station=j??0;
        s.kreisIndex=s.pos.kreis;
        const h=s.e.kreise[s.pos.kreis];
        const id=h?.stationen?.[s.pos.station]?.raum??h?.raum;
        if (id) setzeRaum(id);
    }
    s.eingabe=k;
    eingaben();
    zeichnen();
    if ($('eingabetabs').getBoundingClientRect().top<0) $('eingabetabs').scrollIntoView();
}

function setzeRaum(id) {
    s.raum=id;
    s.pos.raum=Math.max(0,s.e.raeume.findIndex(x=>x.id===id));
}
function ausgabeRaum(i) {
    setzeRaum(s.e.raeume[i].id);
    if (s.eingabe==='raum') eingaben();
    zeichnen();
}
function ausgabeKreis(id) {
    s.kreisIndex=s.z.betrieb.kreise.findIndex(k=>k.koerper.some(h=>h.id===id));
    s.ansicht='geraete';
    zeichnen();
    $('ansichten').scrollIntoView({block:'nearest'});
}
function zeichnen() {
    $('druck').replaceChildren();
    $('kurz').textContent='Zum Ergebnis · '+(s.z?status(s.z)[1]:'Rechnung offen');
    $('drucken').disabled=!s.z;
    $('ergebniskopf').replaceChildren(ergebniskopf(s));
    if (s.z) {
        tabs('ansichten',rechts,s.ansicht,k=>{s.ansicht=k;zeichnen();});
        wiederherstellen($('anzeige'),ausgabe[s.ansicht](s));
    } else {
        $('ansichten').replaceChildren();
        $('anzeige').replaceChildren(block(h3('Rechnung offen'),notiz(s.fehler,'abweichung'),
            info('Fehlende Angaben ergänzen. Unvollständige Anlagen lassen sich als Entwurf speichern.'),
            s.e.raeume.length?null:zeile(knopf('Raum anlegen',s.neuerRaum,'primaer','neu'))));
    }
}

function rechnen(neu) {
    s.z=null;
    s.varianten=null;
    try {
        s.z=pruefen(s.e,s.offen,s);
    } catch (e) {
        s.fehler=e.message;
    }
    if (!s.e.raeume.some(r=>r.id===s.raum)) setzeRaum(s.e.raeume[s.pos.raum]?.id??s.e.raeume[0]?.id);
    if (s.eingabe==='kreis') s.kreisIndex=s.pos.kreis;
    anlage();
    if (neu) eingaben();
    zeichnen();
}

function werkzeuge(dunkel) {
    document.documentElement.dataset.theme=dunkel?'dark':'light';
    const drucken=knopf('Drucken',()=>window.print(),'','drucken');
    drucken.id='drucken';
    drucken.disabled=!s.z;
    const thema=dunkel?'hell':'dunkel';
    const stil=knopf(dunkel?'Hell':'Dunkel',()=>werkzeuge(!dunkel),'',thema);
    $('werkzeuge').replaceChildren(knopf('Datei öffnen',()=>$('datei').click(),'','oeffnen'),
        knopf('Speichern',()=>speichern(s),'primaer','sichern'),drucken,stil);
}

Object.assign(s,aktionen(s),{wechsel,aendern,laden,rechnen,zeichnen,ausgabeRaum,ausgabeKreis,
    betriebsweise:offen=>{s.offen=offen;rechnen(false);},
    merken:()=>{s.merker=structuredClone(s.z);zeichnen();meldung('Stand für den Vorher-nachher-Vergleich gemerkt.');}});
$('schliessen').onclick=schliessen;
werkzeuge(matchMedia('(prefers-color-scheme: dark)').matches);
dateien(s);
laden(muster.bad,false,'bad');
void internerStand(s);
window.addEventListener('beforeprint',()=>{
    $('druck').replaceChildren(s.z?druckansicht(s):h2('Rechnung offen. '+s.fehler));
});
window.addEventListener('beforeunload',event=>{
    if (s.gesichert!==JSON.stringify(s.e)) event.preventDefault();
});
