// Zahlenproben aus den im Quellenverzeichnis genannten Ausgaben.
// Historische Zwischenrundungen werden nur in der Referenzspalte verwendet.
import {abgabe, auftriebPa, kennwert, logMittel, rohrU, summe, teilstueck} from './physik.mjs';
import {mischen} from './ring.mjs';

const cp = 1.163;

function grundlagen() {
    const lasten = [1000, 800, 1200, 1000];
    const m = summe(lasten) / (cp * 15);
    let ein = 70;
    const werte = lasten.map((w, index) => {
        const tr = ein - w / (cp * m * 0.35);
        const misch = mischen(ein, tr, 0.35);
        const faktor = [0.682, 0.624, 0.523, 0.469][index];
        const z = {
            last_w: w, ein_c: ein, aus_c: tr, misch_c: misch,
            norm_mit_tabellenfaktor_w: w * 1.15 / faktor,
            norm_aus_temperaturen_w: w * 1.15 / (logMittel(ein - 20, tr - 20) / 59.44) ** 1.3,
            tabelle_w: [1686, 1475, 2639, 2425][index],
        };
        ein = misch;
        return z;
    });
    return {kg_h: m, hk_kg_h: m * 0.35, bypass_kg_h: m * 0.65, werte};
}

// Teil 2, Tabelle 6 und Bild 5. Auslegungsfrage bei vorgegebener
// Stationsleistung, keine Behauptung über die wirkliche Versorgung.
function kettenrechnung(ruecklauf_c) {
    const lasten=[924,...new Array(9).fill(708),850];
    const m=summe(lasten)/(cp*(110-ruecklauf_c));
    const bild5=[579,469,null,530,null,null,null,705,765,836,1127];
    let ein=110;
    const stationen=lasten.map((last_w,i)=>{
        const tr=ein-last_w/(m*cp*.5);
        const misch=mischen(ein,tr,.5);
        const norm=last_w*(59.44/logMittel(ein-20,tr-20))**1.3;
        const punkt={geschoss:10-i,last_w,ein_c:ein,aus_c:tr,misch_c:misch,norm_noetig_w:norm,
            bild5_w:ruecklauf_c===68?bild5[i]:null};
        ein=misch;
        return punkt;
    });
    return {kg_h:m,ruecklauf_c,stationen};
}

function optimierung() {
    const m = 8146 / (cp * 42);
    const neu = 8146 / (cp * 36.5);
    const tief = 8146 / (cp * 44.6);
    const k = {innen: 20, k: 555 / 59.44 ** 1.3, faktor: 1, n: 1.3};
    const tr = 110 - 924 / (cp * 167 * 0.5);
    const faktor = kennwert(k, 110, 100.5) / 555;
    return {
        kettensoll:[68,73.5,65.4].map(kettenrechnung),
        ursprung_kg_h: m, hk_gerundet_kg_h: 167 * 0.5, rl_hk_c: tr, faktor, soll_norm_w: 924 / faktor,
        angehoben_kg_h: neu, abgesenkt_kg_h: tief, ziel_w: 924,
        vorher_w: abgabe(k, 110, m * 0.5, cp).w, nachher_w: abgabe(k, 110, neu * 0.5, cp).w,
    };
}

function auftriebUndRohre() {
    const auftrieb = summe([2.4, 4.1, 6.2, 8].map((delta, i) => auftriebPa(delta, i === 3 ? 1 : 2.75)));
    const leitungen = [
        [1.55, 70, 4255, 14.5], [1, 70, 2892, 14.5], [1, 70, 1663, 14.3],
        [1, 59, 1529, 14.3], [0.5, 66, 4130, 14.5],
    ];
    // Teil 3, Gl. 15 und 16. In S. 9 sind in der Textzeile zwei
    // Geschwindigkeiten vertauscht. Hier zählen die fünf Einzelrechnungen.
    const v = [1, .65, .35, .35, 1].map(x => 229 * x / (3600 * 977 * .000123));
    const vText = [.53,.34,.18,.18,.53]; // 0,18527 m/s im Aufsatz mit 0,18 angesetzt
    const alpha = leitungen.map(([, t], i) => 2040 * (1 + .015 * t) * vText[i] ** .87 / .0125 ** .13);
    const q = leitungen.map(([l, t, ai, aa]) => rohrU(0.0125, 0.0172, 40, ai, aa) * l * (t - 20));
    return {
        auftrieb_pa: auftrieb, keller_pa: 16890 - auftrieb, dach_pa: 16890 + auftrieb,
        v_m_s:v, v_aufsatz_m_s:vText, alpha_i:alpha, abgabe_w: q, gesamt_w: summe(q), restlast_w: 1000 - summe(q),
    };
}

function praxis() {
    const k = {innen: 20, k: 1000 / logMittel(50, 30) ** 1.3, n: 1.3, faktor: 1};
    const last = x => abgabe(k, 70, 1000 * x / (20 * cp), cp).w / 10;
    const rohr = {di_mm: 25.6, laenge_m: 1, rauheit_mm: 0.01, zeta: 0, u_w_mk: 0};
    const t = teilstueck(rohr, 1204, 35, cp, 0);
    return {
        hesse_halb_prozent: last(0.5), hesse_doppelt_prozent: last(2),
        shk_zeta_pa: 972 * 0.24 ** 2 / 2 * 5.5,
        glaesmann: {v_m_s: t.v_m_s, pa_m: t.pa_m, tabelle_pa_m: 209, t_c: 35, rauheit_mm: 0.01},
    };
}

export function referenzen() {
    return {teil1: grundlagen(), teil2: optimierung(), teil3: auftriebUndRohre(), praxis: praxis()};
}
