import {tabellenMittel} from './kennfeld.mjs';
import {abgabe, bedarf, grenze, rtlGrenze, summe, teilstueck, ventilPa, wasser} from './physik.mjs';
import {einrohr} from './ring.mjs';

// Boden nach DIN EN 1264-2 Bild A.1. Die örtliche Spitze braucht zusätzliche
// Systemdaten. Bauartspezifisches alpha für Wand/Decke nur mit eigener Quelle.
export function oberflaechenwert(k, q) {
    if (q === 0) return k.kenn.innen;
    if (k.art === 'boden') return k.kenn.innen + (q / 8.92) ** (1 / 1.1);
    if (!k.oberflaeche) return null;
    return k.kenn.innen + q / k.oberflaeche.alpha_w_m2k;
}

// Der Zielstrom gilt für einen Rücklauf genau am Sollwert des Begrenzers.
function begrenzer(k, tv, tr, m, cp, ziel) {
    const faellig = k.rtl && tv > k.rtl.soll_c && ziel > 0;
    return {
        rtl_ziel_kg_h: faellig ? (ziel * k.kenn.faktor + (k.kenn.unten_w ?? 0)) / (cp * (tv - k.rtl.soll_c)) : null,
        rtl_kg_h: rtlGrenze(k.kenn, tv, k.rtl, cp),
        rtl_l_h: k.rtl ? m*1000/wasser(tr).rho : null,
        rtl_offen_pa: k.rtl ? ventilPa(m, wasser(tr).rho, k.rtl.kv_m3_h) : 0,
    };
}

function direkt(k, tv, m, cp, ziel) {
    const {w, tr, zusatz, gueltig = true, unten_gueltig = true} = abgabe(k.kenn, tv, m, cp);
    const teile = [];
    if (k.kreisrohr) {
        const aktiv = teilstueck(k.kreisrohr, m, tv, cp, 0, tr);
        teile.push({...aktiv, name: 'Aktive Fläche'});
    }
    const soll = bedarf(k.kenn, tv, ziel, cp);
    const flaeche = {
        id: k.id, raum: k.raum, art: k.art, ziel_w: ziel, nutz_w: w,
        ein_c: tv, aus_c: tr, grenze_w: grenze(k.kenn, tv),
        kg_h: m, l_h: 1000 * m / wasser(tv).rho, soll_kg_h: soll,
        spezifisch_w_m2: k.aktiv_m2 ? w / k.aktiv_m2 : null,
        hk_pa: k.kv_hk_m3_h ? ventilPa(m, wasser(tv).rho, k.kv_hk_m3_h) : 0,
    };
    if (k.aktiv_m2) {
        const mittel = k.kennfeld && m > 0 ? tabellenMittel(k.kenn, tr) : oberflaechenwert(k, flaeche.spezifisch_w_m2);
        flaeche.oberflaeche_mittel_c = mittel;
        flaeche.oberflaeche_oben_c = k.oberflaeche ? mittel + k.oberflaeche.spitzenzuschlag_k : null;
        flaeche.grenze_w_m2 = k.q_grenz_w_m2;
        flaeche.aufbaurechnung = k.rechnung ?? null;
        if (k.abgeleitet) flaeche.umrechnung=k.abgeleitet;
        if (k.art === 'boden' || k.umrechnung) flaeche.m_d_kg_hm = 1000*m / k.kreisrohr.di_mm;
    }
    return {
        teile, tabellenbereich: gueltig, unten_gueltig, koerper: [flaeche], aus_c: tr, zusatz_w: zusatz, ziel_w: ziel,
        soll_kg_h: soll, nutz_w: w, stationen_pa: flaeche.hk_pa,
        ...begrenzer(k, tv, tr, m, cp, ziel),
    };
}

function begrenzung(k, z, rho, offen) {
    const grenzen = [];
    if (!offen && !k.nur_rtl && z.soll_kg_h !== null && !k.ring_kg_h) grenzen.push(['Last', z.soll_kg_h]);
    if (k.ring_kg_h) grenzen.push(['Ringvorgabe', k.ring_kg_h]);
    if (z.rtl_kg_h != null) grenzen.push(['RTL', z.rtl_kg_h]);
    if (k.max_l_h) grenzen.push(['Durchflussbegrenzer', k.max_l_h * rho / 1000]);
    const [grund, wert] = grenzen.toSorted((a, b) => a[1] - b[1])[0] ?? [null, null];
    return {deckel_kg_h: wert, regelung: grund};
}

function mitRohrwaerme(h, netz, rest) {
    const r = netz.raeume.get(h.raum);
    if (r.rest.length || !r.last_w) return h;
    const effektiv = Math.max(0, r.last_w - (rest.rohr.get(h.raum) ?? 0));
    return {...h, ziel_w: effektiv * h.ziel_w / r.last_w};
}

export function heizkreis(eingabe, tv, m, netz, rest, offen) {
    let k = eingabe;
    if (k.art === 'einrohr') {
        k = {...k, stationen: k.stationen.map(h => mitRohrwaerme(h, netz, rest))};
    } else {
        k = mitRohrwaerme(k, netz, rest);
    }
    const cp = netz.cp_wh_kgk;
    const ziel = k.ziel_w === 'rest' ? rest.last.get(k.raum) * k.restanteil : k.ziel_w;
    const z = k.art === 'einrohr' ? einrohr(k, tv, m, cp, offen) : direkt(k, tv, m, cp, ziel);
    const rho = wasser(tv).rho;
    const ventilKv = k.thermostat && offen ? k.thermostat.kvs_m3_h : k.ventil_kv;
    const kv = k.nur_rtl ? null : ventilKv;
    const armatur = kv === null ? 0 : ventilPa(m, rho, kv);
    const serie = z.teile.filter(t => !t.parallel);
    const sonst = summe(serie.map(t => t.reibung_pa)) + z.stationen_pa + (z.rtl_offen_pa ?? 0);
    return {
        id: k.id, art: k.art, ein_c: tv, kg_h: m, l_h: 1000 * m / rho, ...z,
        ...begrenzung(k, z, rho, offen), ventil_offen_pa: armatur, ventil_bezug_kv: kv,
        reibung_pa: sonst + armatur, auftrieb_pa: summe(serie.map(t => t.auftrieb_pa)) + (z.stationen_auftrieb_pa ?? 0),
        rohrabgabe_w: summe(z.teile.map(t => t.abgabe_w)),
    };
}
