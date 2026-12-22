// Für Projektangaben ausschließlich Textknoten verwenden. Keine HTML-Auswertung.
export const $ = id => document.getElementById(id);
export const deutsch = (n, stellen=1) => Number.isFinite(n)
    ? n.toLocaleString('de-DE',{maximumFractionDigits:stellen}) : 'offen';
export const mass = (n,einheit,stellen=1) => Number.isFinite(n) ? deutsch(n,stellen)+' '+einheit : 'offen';
export const w = n => mass(n,'W',0);
export const c = n => mass(n,'°C');
export const kpa = n => n==null ? 'offen' : mass(n/1000,'kPa',2);
export const kg = n => mass(n,'kg/h');
export const liter = n => mass(n,'l/h');
export const typen = {einrohr:'Einrohr',heizkoerper:'Heizkörper',boden:'Fußboden',wand:'Wand',decke:'Decke'};
export const typ = h => h.rtl?'Boden mit RTL':typen[h.art];

export function el(tag,klasse,...inhalt) {
    const n=document.createElement(tag);
    if (klasse) n.className=klasse;
    n.append(...inhalt.flat().filter(x=>x!=null && x!==false));
    return n;
}
export const zeile = (...inhalt) => el('div','aktionen',...inhalt);
export const paar = (...inhalt) => el('div','paar',...inhalt);
export const block = (...inhalt) => el('div','block',...inhalt);
export const info = (...inhalt) => el('p','info',...inhalt);
export const h2 = text => el('h2','',text);
export const h3 = text => el('h3','',text);
export const fett = text => el('strong','',text);
export const zwischen = (...inhalt) => el('div','zwischen',...inhalt);

const icons = {
    oeffnen:'M4 20a1 1 0 0 1 -1 -1V6a2 2 0 0 1 2 -2h5l2 3h7a2 2 0 0 1 2 2v2H7l-3 9h15l3 -9',
    sichern:'M12 3v12m-5 -5l5 5l5 -5M4 16v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2 -2v-3',
    drucken:'M6 9V3h12v6M6 17H4a2 2 0 0 1 -2 -2v-4a2 2 0 0 1 2 -2h16a2 2 0 0 1 2 2v4a2 2 0 0 1 -2 2h-2M6 14h12v7H6zM17 11.5h1',
    dunkel:'M20 14A9 9 0 0 1 10 4a9 9 0 1 0 10 10',
    hell:'M7 12a5 5 0 1 0 10 0a5 5 0 1 0 -10 0M12 2v1m0 18v1M2 12h1m18 0h1M5 5l1 1m12 12l1 1M5 19l1 -1M18 6l1 -1',
    zurueck:'M4 4v7h7M4 11l4 -4a7 7 0 1 1 0 10',
    weiter:'M20 4v7h-7m7 0l-4 -4a7 7 0 1 0 0 10',
    neu:'M5 12h14M12 5v14',
    warnung:'M11 4a1.2 1.2 0 0 1 2 0l9 15a1 1 0 0 1 -1 1H3a1 1 0 0 1 -1 -1zM12 9v5m0 3v.1',
    ok:'M5 12l5 5L20 6',
    info:'M3 12a9 9 0 0 0 18 0a9 9 0 0 0 -18 0M12 8v.1M11 12h1v4h1',
    entfernen:'M4 7h16M9 7V4h6v3m-9 0l1 13h10l1 -13M10 10v7m4 -7v7',
    merken:'M6 3h12v18l-6 -4l-6 4z',
    nachoben:'M12 20V4m-6 6l6 -6l6 6',
    nachunten:'M12 4v16m-6 -6l6 6l6 -6',
    daten:'M8 6l-6 6l6 6M16 6l6 6l-6 6M14 4l-4 16',
    links:'M10 6l-6 6l6 6M4 12h16',
    rechts:'M14 6l6 6l-6 6M4 12h16',
};
export function symbol(art) {
    const ns='http://www.w3.org/2000/svg';
    const svg=document.createElementNS(ns,'svg');
    for (const [k,v] of Object.entries({viewBox:'0 0 24 24',width:20,height:20,'aria-hidden':'true',
        fill:'none',stroke:'currentColor','stroke-width':1.8,'stroke-linecap':'round','stroke-linejoin':'round'})) {
        svg.setAttribute(k,String(v));
    }
    const p=document.createElementNS(ns,'path');
    p.setAttribute('d',icons[art]);
    svg.append(p);
    return svg;
}

export function knopf(text,aktion,klasse='',icon=null) {
    const n=el('button',klasse,icon?symbol(icon):null,el('span','',text));
    n.type='button';
    n.addEventListener('click',aktion);
    return n;
}
export function schalter(text,aktiv,aktion) {
    const n=knopf(text,aktion);
    n.setAttribute('aria-pressed',String(aktiv));
    return n;
}
export function tabs(id,werte,aktiv,aktion) {
    const n=$(id);
    const eintraege=Object.entries(werte);
    if (!n.childElementCount) n.replaceChildren(...eintraege.map(([k,t])=>schalter(t,aktiv===k,()=>aktion(k))));
    for (const [i,[k]] of eintraege.entries()) n.children[i].setAttribute('aria-pressed',String(aktiv===k));
}

export function auswahl(titel,wert,optionen,aktion,id='') {
    const s=el('select');
    if (id) s.id=id;
    for (const p of optionen) {
        const [v,t] = Array.isArray(p) ? p : [p,p];
        const o=el('option','',t);
        o.value=String(v);
        s.append(o);
    }
    s.value=String(wert??'');
    s.addEventListener('change',()=>aktion(s.value));
    return el('label','feld', el('span','',titel),s);
}

export function mehr(titel,...inhalt) {
    const d=el('details','',el('summary','',titel),block(...inhalt));
    return d;
}

export function tabelle(titel,kopf,zeilen) {
    const table=el('table');
    table.append(el('caption','',titel));
    const head=el('thead','',el('tr','',kopf.map(t=>el('th','',t))));
    const body=el('tbody');
    for (const a of zeilen) {
        const tr=el('tr');
        for (const [i,z] of a.entries()) {
            const td=el(i===0?'th':'td','',z);
            if (i===0) td.scope='row';
            else td.dataset.spalte=kopf[i];
            tr.append(td);
        }
        body.append(tr);
    }
    table.append(head,body);
    return table;
}

export function fakten(werte) {
    const dl=el('dl','fakten');
    for (const [k,v] of werte) dl.append(el('div','',el('dt','',k),el('dd','',v)));
    return dl;
}

const NOTIZZEICHEN={ok:'ok',hinweis:'info'};

export function notiz(text,klasse='pruefen') {
    return el('p','notiz '+klasse,symbol(NOTIZZEICHEN[klasse]??'warnung'),el('span','',text));
}

export function dialog(titel,...inhalt) {
    $('dialogtitel').textContent=titel;
    $('dialoginhalt').replaceChildren(...inhalt);
    $('dialogfehler').textContent='';
    if (!$('dialog').open) $('dialog').showModal();
}
export const schliessen=()=>$('dialog').close();

export function meldung(text,klasse='hinweis') {
    if ($('dialog').open) {
        $('dialogfehler').textContent = text;
        return;
    }
    $('hinweis').replaceChildren(notiz(text,klasse));
    $('hinweis').scrollIntoView({block:'nearest'});
}
export function datei(name,text,mime='application/json') {
    const url=URL.createObjectURL(new Blob([text],{type:mime+';charset=utf-8'}));
    const a=el('a');
    a.href=url;
    a.download=name;
    a.click();
    setTimeout(()=>URL.revokeObjectURL(url),2000);
}

export function dezimal(text) {
    const t=String(text).trim();
    if (!/^[+-]?(?:\d+(?:[.,]\d*)?|[.,]\d+)(?:e[+-]?\d+)?$/i.test(t)) return null;
    const n=Number(t.replace(',','.'));
    return Number.isFinite(n)?n:null;
}
