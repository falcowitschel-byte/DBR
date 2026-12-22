// VDI 3805 Blatt 2, Sätze 700 und 710.01. kv bei Xp und kvs bei vollem Hub
// beschreiben unterschiedliche Zustände derselben gewählten Voreinstellung.
import {fordere} from './physik.mjs';

export const VENTIL_SHA='5dc10561d34f272e4f0aeb22ace65f5fd6ce7f689cfdc6e6910b2213cea47082';

export async function ventileLesen(datei) {
    fordere(datei.size===58901,'Dateigröße weicht vom geprüften Ventilkatalog ab.');
    const bytes=await datei.arrayBuffer();
    const digest=new Uint8Array(await crypto.subtle.digest('SHA-256',bytes));
    const hash=[...digest].map(z=>z.toString(16).padStart(2,'0')).join('');
    fordere(hash===VENTIL_SHA,'Ventilkatalog gehört zu einem anderen Prüfstand.');
    const d=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes));
    fordere(d.format==='eaf.dbr.thermostatventile/1' && d.artikel.length===90,'Unbekannter Ventilkatalog.');
    return new Map(d.artikel.map(a=>[a.id,a]));
}

export function stufe(a,xp,wert) {
    const z=a.werte.find(([x,v])=>x===xp && v===wert);
    fordere(z,'Keine belegte Stufe bei dieser Regeldifferenz.');
    return {id:a.id,gruppe:a.gruppe,bezeichnung:a.bezeichnung,beleg:a.beleg,xp_k:xp,stufe:wert,
        kv_m3_h:z[2],kvs_m3_h:z[3],geraeusch_pa:z[4],max_pa:a.max_pa,max_c:a.max_c};
}

export function einstellen(k,a,xp,wert) {
    fordere(k.art==='heizkoerper','Thermostatventil nur am Zweirohrheizkörper wählbar.');
    k.thermostat=stufe(a,xp,wert);
    k.ventil_kv=k.thermostat.kv_m3_h;
    k.ventil_max_pa=k.thermostat.max_pa;
}

export function ventilAbgleich(eingabe,ventile) {
    const belegt=eingabe.kreise.filter(k=>k.thermostat);
    if (!belegt.length) return [];
    if (!ventile) return ['Für die Prüfung der Stufen den internen Ventilkatalog laden.'];
    const falsch=[];
    for (const k of belegt) {
        const h=k.thermostat;
        const a=ventile.get(h.id);
        const soll=a?stufe(a,h.xp_k,h.stufe):null;
        if (!soll || Object.keys(soll).some(f=>soll[f]!==h[f])) falsch.push(k.id+' – Stufe und Ventilkatalog weichen ab.');
    }
    return falsch;
}

export function pruefeStufe(k) {
    const v=k.thermostat;
    const werte=['xp_k','kv_m3_h','kvs_m3_h','geraeusch_pa','max_pa','max_c'];
    const namen=['gruppe','bezeichnung','beleg','id','stufe'];
    fordere(v && typeof v==='object' && !Array.isArray(v) && Object.keys(v).length===werte.length+namen.length &&
        namen.every(f=>typeof v[f]==='string' && v[f].trim() && v[f].length<500 && !/\p{Cc}/u.test(v[f])) &&
        werte.every(f=>Number.isFinite(v[f]) && v[f]>0),k.id+' – Ventileintrag unvollständig.');
    fordere(/^DAN11A\d{12}$/.test(v.id) && /^[1-7N]$/.test(v.stufe) && [.5,1,2].includes(v.xp_k) &&
        v.kv_m3_h===k.ventil_kv && v.max_pa===k.ventil_max_pa && v.kvs_m3_h>=v.kv_m3_h &&
        v.kvs_m3_h<=1e4 && v.geraeusch_pa<=v.max_pa && v.max_c<=350,
        k.id+' – Widersprüchliche Ventildaten. Armatur, Stufe und P-Band prüfen.');
}

export function ventilhinweise(k,z,offen,maximum) {
    const v=k.thermostat;
    if (!v) return [];
    const liste=[];
    const meldung=(stufe,code,text)=>liste.push({stufe,code,ort:k.id,text});
    const p=z.weg.ventil_gesamt_pa;
    const art=offen?'voller Hub':'Regeldifferenz '+String(v.xp_k).replace('.',',')+' K';
    meldung('hinweis','STUFE',v.bezeichnung+' · Stufe '+v.stufe+' · '+art+'. Prüfwert für die gewählte Kennlinie.');
    if (p>v.geraeusch_pa+0.02) meldung('pruefen','GERAEUSCH',
        'Ventildruck über der Geräuschgrenze von '+(v.geraeusch_pa/1000).toLocaleString('de-DE')+
        ' kPa für diese Stufe. Differenzdruck und Teillast prüfen.');
    if (maximum>v.max_c) meldung('sperre','VENTIL_TEMPERATUR','Mögliche Vorlauftemperatur überschreitet die Armaturengrenze.');
    return liste;
}
