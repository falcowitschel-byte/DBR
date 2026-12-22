// Jeder Vergleich löst die gesamte Anlage neu. Die Kalibrierung der
// einzelnen Verbraucher bleibt unverändert. Kein Eingriff in die Ausgangsdaten.
import {pruefen} from './befund.mjs';
import {fordere} from './physik.mjs';

export function variante(e,weg,wert) {
    const v=structuredClone(e);
    fordere(Number.isFinite(wert),'Zahlenwert für Variante erforderlich.');
    if (weg==='temperatur') {
        v.vorlauf_c=wert;
        // Für einen reinen Vergleich darf sich die mögliche Spitze nur erhöhen.
        v.quellenmaximum_c=Math.max(v.quellenmaximum_c,wert);
    } else if (weg==='druck') {
        fordere('dp_pa' in v.pumpe,'Eine feste Druckvorgabe würde die Pumpenkennlinie ersetzen.');
        v.pumpe.dp_pa=wert*1000;
    } else if (weg.startsWith('ring/')) {
        const k=v.kreise.find(k=>k.art==='einrohr' && 'ring/'+k.id===weg);
        fordere(k && wert>0,'Einrohrring und positive Stromvorgabe erforderlich.');
        k.ring_kg_h=wert;
    } else {
        const a=v.abschnitte.find(b=>'rohr/'+b.id===weg);
        fordere(a,'Leitungsweg für den Vergleich fehlt.');
        a.hin.di_mm=wert;
        if (a.zurueck!=='wie_hin') a.zurueck.di_mm=wert;
    }
    return v;
}

export function vergleich(e,offen,weg,werte,raum,quellen={}) {
    fordere(Array.isArray(werte) && werte.length && werte.length<=16,'Eine bis 16 Varianten je Lauf.');
    return werte.map(wert=>{
        try {
            const v=variante(e,weg,wert);
            const z=pruefen(v,offen,quellen);
            const r=z.betrieb.raeume.find(a=>a.id===raum);
            fordere(r,'Raum der Variante fehlt.');
            const ring=z.betrieb.kreise.find(k=>'ring/'+k.id===weg && k.art==='einrohr');
            return {wert,raum:r.id,ring_kg_h:ring?.kg_h??null,ring_rl_c:ring?.kg_h?ring.aus_c:null,nutz_w:r.gedeckt_w,last_w:r.last_w,fehlend_w:r.fehlend_w,
                gesamt_fehlend_w:z.betrieb.gesamt.fehlend_w,quelle_kg_h:z.betrieb.gesamt.kg_h,
                bedarf_pa:z.auslegung?.gesamt.druckbedarf_pa??null,sperre:z.sperre,
                offen:z.hinweise.some(h=>h.stufe!=='hinweis'),hinweise:z.hinweise};
        } catch (e) {
            return {wert,fehler:e.message};
        }
    });
}
