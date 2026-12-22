// JSON im Browser und auf der Kommandozeile gleich behandeln.
// JSON.parse übernimmt die Syntaxprüfung, der zweite Durchgang prüft alle
// Objektschlüssel vor der Verwendung, auch bei Unicode-Escape-Sequenzen.
import {fordere} from './physik.mjs';
import {FORMAT,aufbereiten} from './eingabe.mjs';
import {cabEntwuerfe} from './cabdaten.mjs';

export function lesen(text) {
    fordere(typeof text==='string' && text.length<=32*1024*1024,'JSON-Datei zu groß.');
    const roh=text.replace(/^\uFEFF/,'');
    const d=JSON.parse(roh,(_k,v)=>{
        fordere(typeof v!=='number'||Number.isFinite(v),'Zahl außerhalb des gültigen Bereichs.');
        return v;
    });
    const stack=[];
    for (const token of roh.matchAll(/"(?:[^"\\]|\\.)*"\s*:?|[{}]/g)) {
        const a=token[0];
        if (a==='{') stack.push(new Set());
        else if (a==='}') stack.pop();
        else if (a.endsWith(':')) {
            const k=JSON.parse(a.slice(0,-1));
            const kopf=stack.at(-1);
            fordere(!kopf.has(k),'Doppelter JSON-Schlüssel '+k);
            kopf.add(k);
        }
    }
    return d;
}

function projekt(name,p) {
    const kreise=[];
    const ids=new Map();
    const vl=new Set();
    function raum(key) {
        const r=p.raeume[key];
        fordere(r && Number.isFinite(r.innen_c) && Number.isFinite(r.hk_last_w),'DBR-Raum unvollständig.');
        if (!ids.has(key)) ids.set(key,{id:r.name+' · '+key,temperatur_c:r.innen_c,last_w:r.hk_last_w,
            beleg:'DBR · '+key+' · '+(['Optimierung inaktiv, Last prüfen','Bauliche Last','Handvorgabe'][r.lastwahl]??'Offen')});
        return ids.get(key).id;
    }
    for (const [id,h] of Object.entries(p.heizkoerper)) {
        vl.add(h.vl_c);
        kreise.push({id,von:'Quelle',art:'heizkoerper',raum:raum(h.raum),ziel_w:'rest',norm_w:h.norm_w,
            n:h.n,bezug_c:[75,65,20],ventil_kv:null,
            beleg:'DBR · '+h.quelle+' · '+h.typ+' · '+h.laenge_mm+' mm. Ventil prüfen.'});
    }
    for (const [id,k] of Object.entries(p.fussboden)) {
        kreise.push({id,von:'Quelle',art:'boden',raum:raum(k.raum),ziel_w:null,aktiv_m2:k.flaeche_m2,
            q_ref_w_m2:null,dt_ref_k:null,n:null,zusatz_prozent:null,ventil_kv:null,q_grenz_w_m2:null,
            vl_max_c:null,kreisrohr:{di_mm:null,laenge_m:k.laenge_m,rauheit_mm:null,zeta:null},
            grenzbeleg:'',beleg:'DBR · FHK, gespeichert '+k.liter_h+' l/h. Verteiler, Last und Regelung offen.'});
    }
    fordere(kreise.length>0,'Im DBR-Projekt fehlen Heizflächen.');
    return {format:FORMAT,name:'DBR · '+name,art:'projekt',cp_wh_kgk:null,
        vorlauf_c:vl.size===1 && !Object.keys(p.fussboden).length?[...vl][0]:null,
        quellenmaximum_c:null,pumpe:{dp_pa:null,beleg:''},raeume:[...ids.values()],abschnitte:[],kreise};
}

function rohpruefung(e) {
    fordere(e?.format===FORMAT && typeof e.name==='string' && ['projekt','beispiel'].includes(e.art)
        && e.pumpe && typeof e.pumpe==='object' && ['raeume','kreise','abschnitte'].every(k=>
            Array.isArray(e[k]) && e[k].length<=1000 && e[k].every(x=>typeof x?.id==='string')),
        'Kein lesbarer Anlagenentwurf.');
    for (const k of e.kreise) {
        if (k.art==='einrohr') fordere(k.stationen?.length && k.stationen.every(h=>h.danach&&h.bezug_c),'Unvollständige Ringstationen.');
        else if (k.art==='heizkoerper') fordere(Array.isArray(k.bezug_c),'Bezugsdaten fehlen.');
        else fordere(k.kreisrohr && ['boden','wand','decke'].includes(k.art),'Unvollständige Heizfläche.');
    }
    return e;
}

export function importieren(d) {
    const warnung='Entwurf mit offenen Werten. Zuerst gemeinsame und einzelne Leitungen, Druckquelle, Ventile und Leistungsbelege ergänzen.';
    if (d.schema==='efd.gebaeude/3') {
        const v=cabEntwuerfe(d);
        return {...v,hinweise:[warnung,...v.hinweise,'Für die Übernahme einen Kreis wählen. Getrennte Vorläufe nicht zusammenlegen.']};
    }
    if (d.format==='eaf.dbr.pruefung/1') {
        const auswahl=Object.entries(d.projekte??{}).map(([name,p])=>projekt(name,p));
        for (const a of d.netz?.anlagen??[]) if (!a.ergebnis?.offen || d.netz.anlagen.length===1) auswahl.push(rohpruefung(a.eingabe));
        fordere(auswahl.length,'Prüfbericht ohne übernehmbare Anlagen.');
        return {auswahl,hinweise:[warnung,'Bei DBR werden nur Räume mit Heizflächen übernommen. Die FBH-Zuordnung, der Vorlauf und die Regelung sind zu prüfen.']};
    }
    if (d.format==='eaf.dbr.entwurf/1') return {auswahl:[rohpruefung(d.eingabe)],hinweise:[warnung]};
    const e=d.eingabe??d;
    aufbereiten(e);
    return {auswahl:[e],hinweise:[]};
}
