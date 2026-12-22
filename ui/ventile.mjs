import {$,el,info,block,zeile,knopf,auswahl,dialog,schliessen,tabelle,deutsch,kg,kpa,w,notiz} from './dom.mjs';
import {einstellen} from '../hydraulik/thermostat.mjs';
import {pruefen} from '../hydraulik/befund.mjs';

function bewerten(z,geraeusch) {
    if (z.sperre) return 'Grenze';
    if (geraeusch) return 'Geräusch prüfen';
    if (z.fehlbetrag) return 'Last fehlt';
    return z.hinweise.some(h=>h.stufe!=='hinweis')?'Prüfen':'Gedeckt';
}

function teststufen(s,k,a,xp) {
    const zeilen=[];
    const i=s.e.kreise.indexOf(k);
    const reihe=a.werte.filter(p=>p[0]===xp).toReversed();
    for (const [,stufe,kv] of reihe) {
        try {
            const e=structuredClone(s.e);
            einstellen(e.kreise[i],a,xp,stufe);
            const z=pruefen(e,false,s);
            const teil=z.betrieb.kreise[i];
            const raum=z.betrieb.raeume.find(x=>x.id===k.raum);
            const geraeusch=z.hinweise.some(h=>h.code==='GERAEUSCH' && h.ort===k.id);
            zeilen.push([stufe,deutsch(kv,3),kg(teil.kg_h),kpa(teil.weg.ventil_gesamt_pa),w(raum.fehlend_w),bewerten(z,geraeusch)]);
        } catch (e) {
            return notiz(e.message,'abweichung');
        }
    }
    return block(tabelle('Massenstrom und Raumdeckung · '+k.raum,
        ['Stufe','kv','Strom','Ventil','Fehlt','Netz'],zeilen),
        info('Jede Stufe berechnet das gesamte Netz im abgeglichenen Zustand. Die Thermostatregelung kann die Leistung drosseln. Hinweise der gewählten Variante anschließend im Befund prüfen.'));
}
function waehlen(s,k) {
    const artikel=[...s.ventile.values()];
    let a=s.ventile.get(k.thermostat?.id)??artikel.find(x=>x.id==='DAN11A001000015001');
    let xp=k.thermostat?.xp_k??2;
    let stufe=k.thermostat?.stufe??'N';
    const inhalt=el('div','block');
    const zeigen=()=>{
        const optionen=artikel.map(h=>[h.id,h.bezeichnung+' · '+h.id]);
        const version=auswahl('Armatur und Fühler',a.id,optionen,id=>{a=s.ventile.get(id);zeigen();},'armaturtyp');
        const xps=[...new Set(a.werte.map(z=>z[0]))].sort((x,y)=>x-y);
        if (!xps.includes(xp)) xp=xps[0];
        const temperatur=auswahl('Regeldifferenz Xp',xp,xps.map(x=>[x,deutsch(x)+' K']),v=>{xp=Number(v);zeigen();});
        // Der geprüfte Katalog belegt je Regeldifferenz alle acht Stufen.
        const werte=a.werte.filter(z=>z[0]===xp).toReversed();
        const wahl=auswahl('Voreinstellung',stufe,werte.map(z=>[z[1],z[1]+' · kv '+deutsch(z[2],3)]),v=>{stufe=v;zeigen();},'stufe');
        const [, , kv,kvs,schall]=werte.find(z=>z[1]===stufe);
        const vorschau=el('div','block');
        const anwenden=()=>{
            schliessen();
            s.aendern(()=>einstellen(k,a,xp,stufe));
        };
        inhalt.replaceChildren(version,info(a.gruppe+' · DN '+deutsch(a.dn)+' · Herstellerdatensatz '+a.beleg),
            el('div','paar',temperatur,wahl),
            info('kv '+deutsch(kv,3)+' m³/h, kvs '+deutsch(kvs,3)+' m³/h. Geräuschgrenze '+kpa(schall)+
                ', zulässiger Differenzdruck '+kpa(a.max_pa)+'.'),
            zeile(knopf('Stufe übernehmen',anwenden,'primaer'),
                knopf('Alle Stufen rechnen',()=>vorschau.replaceChildren(teststufen(s,k,a,xp)))),
            vorschau,
            info('Nur belegte Stützstellen. Die Übernahme ersetzt den bisherigen Ventilwert und seine Druckgrenze. Vor Ort Typ, Fühler und Baujahr prüfen.'));
    };
    zeigen();
    dialog('Thermostatventil vergleichen',inhalt);
}
export function ventilwahl(s,k) {
    if (!s.ventile) {
        s.ventilziel=k;
        $('armaturen').click();
    } else waehlen(s,k);
}

export function gekennzeichnet(s,k) {
    const v=k.thermostat;
    const loesen=()=>s.aendern(()=>{
        delete k.thermostat;
        delete k.ventil_max_pa;
        k.ventil_kv=null;
    });
    return block(info(v.bezeichnung+' · '+v.id),
        info('Voreinstellung '+v.stufe+' bei '+deutsch(v.xp_k)+' K. kv '+deutsch(v.kv_m3_h,3)+
            ' und kvs '+deutsch(v.kvs_m3_h,3)+' m³/h. Geräuschgrenze '+kpa(v.geraeusch_pa)+'.'),
        zeile(knopf(s.ventile?'Stufen vergleichen':'Ventilkatalog laden',()=>ventilwahl(s,k),'','oeffnen'),
            knopf('Eigene Werte eingeben',loesen,'textknopf')));
}
