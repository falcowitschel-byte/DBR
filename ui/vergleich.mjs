import {el,knopf,zwischen,info,block,zeile,h3,tabelle,auswahl,fett,mehr,
    deutsch,w,c,kg,kpa,notiz,dezimal} from './dom.mjs';
import {rohrstuecke} from './felder.mjs';
import {vergleich} from '../hydraulik/vergleich.mjs';

const rohrbelege=a=>[...new Set(rohrstuecke(a).map(r=>r.rohrwand?.beleg).filter(Boolean))];

const werte={temperatur:[35,38,42,45,50,55,60],druck:[5,10,15,20,25,30],rohr:[6,8,10,12,14,16,18,20]};
const titel={temperatur:'Vorlauf °C',druck:'Druck kPa',rohr:'Innenmaß mm',ring:'Soll kg/h'};
const art=weg=>weg.split('/')[0];

function vorher(s) {
    if (!s.merker) return info('Mit „Stand merken“ lässt sich die nächste Änderung mit diesem Zustand vergleichen.');
    const alt=s.merker;
    const r=s.z.betrieb.raeume;
    const neu=new Map(r.map(a=>[a.id,a]));
    const bekannt=new Set(alt.betrieb.raeume.map(a=>a.id));
    const zeilen=alt.betrieb.raeume.map(a=>{
        const b=neu.get(a.id);
        return [a.id,w(a.gedeckt_w),b?w(b.gedeckt_w):'entfallen',b?w(b.fehlend_w):'–'];
    });
    for (const z of r) if (!bekannt.has(z.id)) zeilen.push([z.id,'neu',w(z.gedeckt_w),w(z.fehlend_w)]);
    return block(info('Gemerkt · '+alt.name+' · '+(alt.offen?'offen':'abgeglichen')),
        tabelle('Nutzwärme je Raum',['Raum','Gemerkt','Jetzt','Jetzt fehlend'],zeilen));
}
function bewertung(z) {
    if (z.sperre) return el('span','sperre','Gesperrt');
    if (z.gesamt_fehlend_w>.01) return el('span','abweichung','Last fehlt');
    if (z.offen) return el('span','pruefen','Prüfen');
    return 'Gedeckt';
}

function berechnung(s,weg,wertefeld,ergebnis,r) {
    s.varianten=null;
    const liste=wertefeld.value.trim().split(/[;\s]+/).map(dezimal);
    if (!liste.length || liste.length>16 || liste.some(x=>x==null)) {
        ergebnis.replaceChildren(notiz('Eine bis 16 Zahlen eingeben, durch Leerzeichen getrennt.'));
        return;
    }
    const daten=vergleich(s.e,s.offen,weg,liste,r.id,s);
    const ring=art(weg)==='ring';
    const zeilen=daten.filter(z=>!z.fehler).map(z=>[
        deutsch(z.wert,2),w(z.nutz_w),w(z.fehlend_w),...(ring?[kg(z.ring_kg_h),c(z.ring_rl_c)]:[kg(z.quelle_kg_h),kpa(z.bedarf_pa)]),bewertung(z)]);
    const fehler=daten.filter(z=>z.fehler).map(z=>info(deutsch(z.wert)+' · '+z.fehler));
    const details=daten.filter(z=>z.hinweise?.length).map(z=>mehr(deutsch(z.wert)+' · '+z.hinweise.length+' Hinweise',
        z.hinweise.map(h=>info(h.ort+' · '+h.text))));
    const t=tabelle('Raum '+r.id+' · Last '+w(r.last_w),[titel[art(weg)],'Nutzwärme','Fehlend',...(ring?['Ringstrom','Ringrücklauf']:['Quelle','Sollweg']),'Gesamtnetz'],zeilen);
    ergebnis.replaceChildren(...(zeilen.length?[t]:[]),...fehler,...details);
    s.varianten={weg,daten};
}

export function varianten(s) {
    const e=s.e;
    const r=s.z.betrieb.raeume.find(b=>b.id===s.raum);
    const optionen=[['temperatur','Vorlauf in °C'],...('dp_pa' in e.pumpe?[['druck','Druck in kPa']]:[]),
        ...e.kreise.filter(k=>k.art==='einrohr').map(k=>['ring/'+k.id,k.id+' · Ringvorgabe kg/h']),
        ...e.abschnitte.map(a=>['rohr/'+a.id,a.id+' · innen mm'])];
    let weg=optionen.some(([k])=>k===s.weg)?s.weg:'temperatur';
    const wertefeld=el('input');
    const ergebnis=el('div','block');
    const lesen=()=>berechnung(s,weg,wertefeld,ergebnis,r);
    const wechsel=()=>{
        s.weg=weg;
        if (art(weg)==='ring') {
            const k=s.z.betrieb.kreise.find(x=>'ring/'+x.id===weg);
            const m=k.ringvorgabe_kg_h??k.soll_kg_h??k.kg_h;
            wertefeld.value=m?[.6,.8,1,1.2,1.4,1.6].map(f=>(f*m).toFixed(2).replace('.',',')).join(' '):'';
        } else wertefeld.value=werte[art(weg)].join(' ');
        lesen();
    };

    const feld=el('label','feld',el('span','','Prüfwerte'),wertefeld);
    const raum=raumwahl(s,r);
    const richtung=el('select');
    for (const [k,v] of optionen) {
        const o=el('option','',v);
        o.value=k;
        richtung.append(o);
    }
    richtung.value=weg;
    richtung.id='variation';
    richtung.onchange=()=>{weg=richtung.value;wechsel();};
    const parameter=el('label','feld',el('span','','Verändern'),richtung);
    wertefeld.addEventListener('keydown',event=>{if(event.key==='Enter') lesen();});
    wechsel();
    return block(zwischen(h3('Varianten rechnen'),knopf('Stand merken',s.merken,'','merken')),
        info('Jeder Wert berechnet das ganze Netz neu. Innenmaße gelten für beide Richtungen. Ein höherer Vorlauf erhöht auch die geprüfte Temperaturspitze.'),
        el('div','paar',raum,parameter),zeile(feld,knopf('Vergleichen',lesen,'primaer')),ergebnis,
        h3('Vorher und nachher'),vorher(s));
}

function raumwahl(s,r) {
    return auswahl('Raum',r.id,s.e.raeume.map(t=>t.id),v=>{s.raum=v;s.zeichnen();});
}

export function quellen(s) {
    return block(h3('Was die Rechnung beantwortet'),
        info('Die berechnete Raumdeckung gilt für den eingegebenen Zustand. Die Raumheizlast muss aus einer separaten Berechnung oder Aufnahme stammen.'),
        el('p','',fett('Abgeglichen. '),'Regelbare Verbraucher drosseln zur Sollleistung. Der Bedarf kann den verfügbaren Druck übersteigen.'),
        el('p','',fett('Offen. '),'Die Abgleichventile öffnen. Rücklaufbegrenzer, Ringvorgaben und Durchflussgrenzen bleiben wirksam.'),
        h3('Rechengrundlagen'),
        el('p','','Mattioli, Scheithauer und Haag, Einrohrheizung, Teile 1 bis 3 (1993). Örtliche Teilströme, Bypass, Rückmischung, Heizkörper in Reihe, Rohrwärme und Auftrieb.'),
        el('p','','Darcy-Weisbach, Colebrook-White, Stoffwerte von Wasser und Energiegleichgewicht. Zwischen Re 2.300 und 4.000 wird der Reibungsbeiwert linear überblendet.'),
        el('p','','DIN EN 442-2 und VDI 3805 Blatt 6. Die Umrechnung verwendet die logarithmische Übertemperatur. Der Mindeststrom wird mit festem Systemrücklauf verglichen.'),
        el('p','','DIN EN 1264-2, -4 und -5. Die Flächenleistung stammt aus den Eingabedaten oder dem angegebenen Typ-A-Sonderfall. Die mittlere Oberflächentemperatur ist keine örtliche Spitze.'),
        el('p','','Danfoss FJVR, AI088586403875de, und RA-KE, VKJPA103. Die Rechnung bildet einen stationären Grenzwert ab. Reales Regelverhalten und Vorlaufschutz gesondert beurteilen.'),
        h3('Angaben zur Anlage'),info(s.e.name+' · '+s.e.pumpe.beleg),
        ...s.e.raeume.map(r=>info(r.id+' · '+r.beleg)),
        ...s.e.abschnitte.map(a=>info(a.id+' · '+[a.beleg,...rohrbelege(a)].join(' · '))),
        ...s.e.kreise.flatMap(k=>k.stationen??[]).map(h=>info(h.id+' · '+[h.beleg,h.anschluss?.beleg,...rohrbelege(h)].filter(Boolean).join(' · '))),
        ...s.e.kreise.map(k=>info(k.id+' · '+[k.beleg,...rohrbelege(k),k.rtl?.beleg,k.grenzbeleg,k.aufbau?.beleg,k.umrechnung?.beleg].filter(Boolean).join(' · '))),
        info('Die Quellen- und Prüfproben sind im Projekt unter QUELLEN.md beschrieben.'));
}
