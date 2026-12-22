// Frei gewählte Rechenbeispiele ohne Kunden- oder Katalogdaten.
import {FORMAT} from './eingabe.mjs';

import {fjvr} from './rtl.mjs';

const beleg = 'Rechenannahme für den Vergleich';
const bezug = [75, 65, 20];

export function raum(id, temperatur_c, last_w) {
    return {id, temperatur_c, last_w, beleg};
}

export function leitung(di_mm, laenge_m, zeta, u_w_mk = 0, umgebung_c = 18) {
    return {di_mm, laenge_m, rauheit_mm: 0.01, zeta, u_w_mk, umgebung_c};
}

export function abschnitt(id, von, hoehe_m, hin) {
    return {id, von, hoehe_m, hin, zurueck: 'wie_hin', beleg};
}

export function panel(id, von, raumId, norm_w, ziel_w) {
    return {id, von, art: 'heizkoerper', raum: raumId, ziel_w, norm_w, n: 1.3, bezug_c: [...bezug],
        ventil_kv: 0.8, beleg};
}

export function flaeche(id, von, raumId, art, {ziel_w, aktiv_m2, q_ref_w_m2, laenge_m, vl_max_c}) {
    return {id, von, art, raum: raumId, ziel_w, aktiv_m2, q_ref_w_m2, dt_ref_k: 10, n: 1,
        zusatz_prozent: 10, ventil_kv: 0.48, q_grenz_w_m2: 90, vl_max_c,
        kreisrohr: {di_mm: 12, laenge_m, rauheit_mm: 0.007, zeta: 10},
        beleg, grenzbeleg: 'Angenommene Systemgrenzen, kein Beleg für einen konkreten Aufbau'};
}

export function rtlKreis(id, von, raumId, ziel_w) {
    return {...flaeche(id, von, raumId, 'boden',
        {ziel_w, aktiv_m2: 5, q_ref_w_m2: 50, laenge_m: 50, vl_max_c: 48}),
        rtl: fjvr('003L1013', '003L1040', 32, 24)};
}

export function estrich() {
    const {q_ref_w_m2, dt_ref_k, n, zusatz_prozent, q_grenz_w_m2, ...k} =
        flaeche('Boden Esszimmer', 'Quelle', 'Esszimmer', 'boden',
            {ziel_w: 580, aktiv_m2: 10, q_ref_w_m2: 1, laenge_m: 72, vl_max_c: 40});
    k.aufbau = {typ: 'A-CT45-16x2', rohr: 'PE-X', abstand_mm: 150, belag_m2k_w: .05,
        max_c: 29, unten_c: 15, r_daemmung: 1.25, r_decke: .1, r_putz: .02,
        beleg: 'Prüfbeispiel DIN EN 1264-2, Typ A. Angenommene Schichten und Raumtemperaturen.'};
    return {...grund('Fußboden · 16 × 2 mm in Zementestrich', 35, 16000),
        raeume: [raum('Esszimmer', 20, 580)], abschnitte: [], kreise: [k]};
}

// Einrohranschluss nach den Teilwegen aus Teil 3. Der Zulauf steigt 0,5 m, das Wasser
// fällt im Heizkörper und in der Rückleitung je 0,5 m. Wärmeübergänge aus dem Aufsatz.
export function einrohrRohre() {
    const e = einrohrBeispiel();
    e.name = 'Einrohrring · Bypass aus Rohrstücken';
    const k = e.kreise[0];
    delete k.ring_kg_h;
    const wand = alpha_i => ({wand_mm: 2.35, lambda_w_mk: 40, alpha_i, alpha_a: 14.4,
        beleg: 'Teil 3, S. 9, blankes Stahlrohr 17,2 × 2,35 mm'});
    const stueck = (r, laenge_m, hoehe_m, zeta, alpha) => ({di_mm: 12.5, laenge_m, hoehe_m, zeta,
        rauheit_mm: .045, umgebung_c: 20, in_raum: r, rohrwand: wand(alpha)});
    for (const h of k.stationen) {
        delete h.anteil_max;
        delete h.station_kv;
        h.anschluss = {ventil_kv: .9, hk_hoehe_m: -.5, beleg: 'Rohrlängen in Anlehnung an Teil 3, übrige Werte angenommen',
            hin: stueck(h.raum, 1, .5, 2.5, 1663), zurueck: stueck(h.raum, 1, -.5, 2.5, 1529),
            bypass: stueck(h.raum, .5, -.5, 3, 2892)};
    }
    // Die Bypässe überbrücken je 0,5 m Höhe. Die Rohre danach entsprechend verkürzen.
    for (const h of k.stationen) h.danach.hoehe_m += .5;
    return e;
}

function grund(name, vorlauf_c, dp_pa) {
    return {format: FORMAT, name, art: 'beispiel', vorlauf_c, quellenmaximum_c: vorlauf_c, cp_wh_kgk: 1.163,
        pumpe: {dp_pa, beleg}, v_warn_m_s: 0.7, r_warn_pa_m: 200};
}

export function dach(di = 8, vorlauf = 42) {
    return {...grund('Dachgeschoss · ' + di + ' mm innen bei ' + vorlauf + ' °C', vorlauf, 15000),
        raeume: [raum('Wohnen DG', 20, 1250), raum('Küche EG', 20, 820)],
        abschnitte: [
            abschnitt('Stamm', 'Quelle', 1, leitung(20, 6, 4, 0.15)),
            abschnitt('Steigleitung DG', 'Stamm', 10, leitung(di, 24, 8, 0.18)),
            abschnitt('Abgang EG', 'Stamm', 0, leitung(14, 4, 3, 0.15)),
        ],
        kreise: [panel('Flachheizkörper DG', 'Steigleitung DG', 'Wohnen DG', 4400, 'rest'),
            panel('Flachheizkörper EG', 'Abgang EG', 'Küche EG', 3200, 'rest')],
    };
}

export function bad() {
    return {...grund('Zweirohr · Bad mit Rücklauftemperaturbegrenzer', 45, 16000),
        raeume: [raum('Bad', 24, 1007), raum('Wohnen', 20, 1250)],
        abschnitte: [
            abschnitt('Stamm', 'Quelle', 2, leitung(20, 8, 4, 0.15)),
            abschnitt('Badabzweig', 'Stamm', 0, leitung(15, 5, 3, 0.12)),
            abschnitt('Wohnen', 'Stamm', 0, leitung(16, 5, 3, 0.12)),
        ],
        kreise: [
            panel('Flachheizkörper Bad', 'Badabzweig', 'Bad', 3000, 'rest'),
            rtlKreis('Fußboden Bad', 'Badabzweig', 'Bad', 400),
            panel('Flachheizkörper Wohnen', 'Wohnen', 'Wohnen', 3600, 'rest'),
        ],
    };
}

export function flaechen() {
    return {...grund('Fußboden, Wand und Decke am Verteiler', 35, 18000),
        raeume: [raum('Wohnen', 20, 1170), raum('Büro', 20, 460), raum('Schlafen', 18, 490)],
        abschnitte: [abschnitt('Verteiler', 'Quelle', 3, leitung(20, 8, 5, 0.12))],
        kreise: [
            flaeche('Boden Fenster', 'Verteiler', 'Wohnen', 'boden',
                {ziel_w: 620, aktiv_m2: 12, q_ref_w_m2: 49, laenge_m: 85, vl_max_c: 40}),
            flaeche('Boden innen', 'Verteiler', 'Wohnen', 'boden',
                {ziel_w: 550, aktiv_m2: 11, q_ref_w_m2: 49, laenge_m: 77, vl_max_c: 40}),
            flaeche('Wand innen', 'Verteiler', 'Büro', 'wand',
                {ziel_w: 460, aktiv_m2: 9, q_ref_w_m2: 44, laenge_m: 75, vl_max_c: 42}),
            flaeche('Decke', 'Verteiler', 'Schlafen', 'decke',
                {ziel_w: 490, aktiv_m2: 12, q_ref_w_m2: 37, laenge_m: 65, vl_max_c: 39}),
        ],
    };
}

export function einrohrBeispiel() {
    const lasten = [1000, 800, 1200, 1000];
    const leistungen = [1784, 1487, 2698, 2698];
    const ort = i => 'Zimmer ' + (i + 1);
    const stationen = lasten.map((ziel_w, i) => ({
        id: 'Heizkörper ' + (i + 1), art: 'heizkoerper', raum: ort(i), ziel_w, n: 1.3,
        norm_w: leistungen[i], bezug_c: [90, 70, 20], anteil_max: 0.35, station_kv: 2.4,
        danach: {...leitung(16, 4, 3, 0.3, 20), hoehe_m: i === 3 ? -1 : -2.75, in_raum: ort(i)},
        beleg: 'Teil 1, PDF S. 11, Tabelle 5. Stations-kv und Rohre angenommen.',
    }));
    return {...grund('Einrohrring · vier Stationen mit Bypass', 70, 19000),
        raeume: lasten.map((q, i) => raum(ort(i), 20, q)), abschnitte: [],
        kreise: [{id: 'Ring', art: 'einrohr', von: 'Quelle', ventil_kv: 1.7,
            davor: {...leitung(16, 12, 3, 0.18, 18), hoehe_m: 9.25},
            ring_kg_h: 4000 / (1.163 * 15), stationen, beleg}],
    };
}

export function mischhaus() {
    const e = flaechen();
    const b = bad();
    const ring = einrohrBeispiel();
    const z = ring.kreise[0];
    z.von = 'Stamm';
    z.ring_kg_h = 310;
    for (const [i, h] of z.stationen.entries()) {
        h.bezug_c = [...bezug];
        h.norm_w = [3200, 3100, 6000, 6000][i];
        h.anteil_max = 0.5;
        h.beleg = beleg;
    }
    const fl = e.kreise.map(k => ({...k, vl_max_c: 46, von: 'Verteiler',
        raum: k.raum === 'Wohnen' ? 'Esszimmer' : k.raum}));
    return {...grund('Mischhaus · alle Systeme an einer Quelle', 45, 28000),
        pumpe: {kennlinie: [[0, 34000], [500, 30000], [950, 21000], [1600, 0]], beleg},
        raeume: [...b.raeume, ...e.raeume.map(r => r.id === 'Wohnen' ? {...r, id: 'Esszimmer'} : r), ...ring.raeume],
        abschnitte: [...b.abschnitte, {...e.abschnitte[0], von: 'Stamm'}],
        kreise: [...b.kreise, ...fl, z],
    };
}

export function beispiele() {
    return {bad: bad(), dach: dach(), weiter: dach(16), kalt: dach(16, 38), flaechen: flaechen(),
        ring: einrohrBeispiel(), mischhaus: mischhaus()};
}

export function eingebettet() {
    const e=flaechen();
    e.name='Wand und Decke · Umrechnung nach DIN EN 1264-5';
    for (const k of e.kreise.filter(k=>k.art==='wand' || k.art==='decke')) {
        for (const f of ['q_ref_w_m2','n','dt_ref_k']) delete k[f];
        k.umrechnung={kh_null:7,kh_015:3.5,belag_m2k_w:.05,einbau:'eingebettet',
            beleg:'Beide Bodenkennwerte und identischer Aufbau für diese Zahlenprobe angenommen.'};
    }
    return e;
}
