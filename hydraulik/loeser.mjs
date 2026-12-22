import {bedarf, fordere, summe} from './physik.mjs';
import {druckschritt} from './druck.mjs';
import {ringbedarf} from './ring.mjs';
import {auswerten} from './zustand.mjs';

function anfang(netz) {
    const m = new Map(), rest = {last: new Map(), rohr: new Map()};
    for (const r of netz.raeume.values()) if (r.rest.length) rest.last.set(r.id, r.rest_w);
    for (const k of netz.kreise) {
        const last = k.ziel_w === 'rest' ? rest.last.get(k.raum) * k.restanteil : k.ziel_w;
        const ring = k.art === 'einrohr';
        const soll = ring ? ringbedarf(k, netz.vorlauf_c, netz.cp_wh_kgk)
            : bedarf(k.kenn, netz.vorlauf_c, last, netz.cp_wh_kgk);
        const q = ring ? summe(k.stationen.map(h => h.ziel_w)) : last;
        // Startschätzung ausschließlich für die Iteration. Unlösbare Punkte haben kein Soll.
        m.set(k.id, Math.max(1, Math.min(1e6, soll ?? q / (10 * netz.cp_wh_kgk))));
    }
    return {m, rest};
}

function mischung(alt, neu, anteil) {
    if (neu === 0 || Math.abs(alt - neu) < 1e-10) return neu;
    return alt + anteil * (neu - alt);
}

function restlast(raeume, rest, anteil, plan = false) {
    let fehler = 0;
    for (const r of raeume.values()) {
        if (!r.rest_ids.length) {
            const alt = rest.rohr.get(r.id) ?? 0;
            fehler = Math.max(fehler, Math.abs(alt - r.rohr_w));
            rest.rohr.set(r.id, mischung(alt, r.rohr_w, anteil));
            continue;
        }
        const alt = rest.last.get(r.id);
        const ziel = plan ? Math.max(0, r.rest_plan_w - r.rohr_w) : r.rest_soll_w;
        fehler = Math.max(fehler, Math.abs(alt - ziel));
        rest.last.set(r.id, mischung(alt, ziel, anteil));
    }
    return fehler;
}

function massenschritt(m, neu, anteil) {
    let fehler = 0;
    for (const [id, wert] of neu) {
        const alt = m.get(id);
        fehler = Math.max(fehler, Math.abs(wert - alt) / Math.max(1, wert));
        m.set(id, mischung(alt, wert, anteil));
    }
    return fehler;
}

// Sollzustand der vorgegebenen Lastaufteilung bei freier Druckwahl, ohne
// RTL- oder Durchflussdeckel. Die Beschränkungen werden separat ausgewiesen.
export function auslegung(netz) {
    const {m, rest} = anfang(netz);
    const beschleunigen = beschleuniger(m,rest);
    for (let i = 1; i <= 360; i++) {
        beschleunigen(i);
        const z = auswerten(netz, m, rest, false);
        const neu = new Map();
        for (const k of z.kreise.values()) {
            if (k.soll_kg_h === null && (i > 30 || k.kg_h > 1e7)) return null;
            neu.set(k.id, k.soll_kg_h ?? k.kg_h * 2);
        }
        const fehler = massenschritt(m, neu, i < 50 ? 0.45 : 0.15);
        const q = restlast(z.raeume, rest, 0.5, true);
        if (fehler < 1e-10 && q < 1e-6) return {...z, schritte: i};
    }
    return null;
}

// Positive Ströme erfüllen ΔpQuelle + Auftrieb = Reibung + Drosselung.
// Gesperrte Pfade können beliebigen Restdruck halten. Keine rückwärtige Strömung.
function druckfehler(z) {
    if (z.gesamt.pumpe_pa === null) return Infinity;
    let fehler = 0;
    for (const k of z.kreise.values()) {
        const dp = k.weg.reserve_pa;
        if (k.deckel_kg_h === 0) continue;
        if (k.kg_h === 0) fehler = Math.max(fehler, dp);
        else if (k.weg.gedrosselt) fehler = Math.max(fehler, -dp);
        else fehler = Math.max(fehler, Math.abs(dp));
    }
    return fehler;
}

// Bei langsamem, gleichgerichtetem Fortschritt koppeln sich Heizkörper,
// Restlast und Bodenstrom fast linear. Aitken-Extrapolation mit einem einzigen
// Faktor für alle Zustandsgrößen. Eine beschleunigte Schätzung ist kein Befund.
// Nach jedem Sprung müssen Druck-, Wärme- und Massenbilanz erneut schließen.
function werte(m,rest) {
    return [...m.values(),...rest.last.values(),...rest.rohr.values()];
}

function extrapolieren(alt,vorher,m,rest) {
    const jetzt=werte(m,rest);
    let skalar=0, aa=0, bb=0;
    for (let i=0;i<jetzt.length;i++) {
        const bezug=Math.max(1,Math.abs(jetzt[i]));
        const a=(vorher[i]-alt[i])/bezug, b=(jetzt[i]-vorher[i])/bezug;
        aa+=a*a;
        bb+=b*b;
        skalar+=a*b;
    }
    const ratio=skalar/aa;
    if (!(ratio>.90 && ratio<1 && skalar*skalar>.99999*aa*bb)) return false;
    const schritt=Math.min(ratio/(1-ratio),60);
    const neu=jetzt.map((q,i)=>q+schritt*(q-vorher[i]));
    if (neu.some((q,i)=>!Number.isFinite(q) || Math.abs(q-jetzt[i])>.4*Math.max(1,Math.abs(jetzt[i]))
        || (i<m.size+rest.last.size && q<0))) return false;
    let j=0;
    for (const map of [m,rest.last,rest.rohr]) for (const id of map.keys()) map.set(id,neu[j++]);
    return true;
}

function beschleuniger(m,rest) {
    let a,b;
    return i=>{
        if (i<35) return;
        if (a && b && i%5===0 && extrapolieren(a,b,m,rest)) {
            a=b=undefined;
            return;
        }
        a=b;
        b=werte(m,rest);
    };
}

export function betrieb(netz, offen) {
    const {m, rest} = anfang(netz);
    const beschleunigen = beschleuniger(m,rest);
    for (let i = 1; i <= 960; i++) {
        beschleunigen(i);
        const z = auswerten(netz, m, rest, offen);
        const neu = druckschritt(netz, z);
        const anteil = i < 60 ? 0.5 : 0.22;
        const fehlerM = massenschritt(m, neu, anteil);
        const fehlerQ = offen ? 0 : restlast(z.raeume, rest, anteil);
        if (fehlerM > 1e-10 || fehlerQ > 1e-6) continue;
        const fehlerP = druckfehler(z);
        if (fehlerP > 0.02) continue;
        fordere(Math.abs(z.gesamt.bilanzfehler_w) < 1e-5 * Math.max(1, Math.abs(z.gesamt.waerme_w)),
            'Wärmebilanz des Netzes verletzt.');
        fordere(Math.abs(z.gesamt.bilanzfehler_kg_h) < 1e-6, 'Massenbilanz des Netzes verletzt.');
        return {...z, schritte: i, restfehler_pa: fehlerP};
    }
    throw new RangeError('Netz nicht konvergiert. Druckquelle, Höhen, Regelgrenzen und Auskühlung prüfen.');
}
