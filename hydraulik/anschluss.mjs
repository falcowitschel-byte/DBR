// Einrohranschluss aus drei Rohrstrecken. Zwei Pfade zwischen denselben
// T-Stücken. Im ersten liegen Zulauf, Ventil, Heizkörper und Rückleitung,
// im zweiten der Bypass. Die Höhenänderungen beider Wege müssen gleich sein.
import {abgabe, auftriebPa, austritt, bedarf, grenze, kennwert, kvBedarf,
    teilstueck, ventilPa, wasser} from './physik.mjs';

// Sekantenschritt. Außerhalb des Einschlusses und auf Anforderung wird halbiert.
function naechster(unten, oben, fu, fo, halbieren) {
    const x = oben - fo * (oben - unten) / (fo - fu);
    return halbieren || !(x > unten && x < oben) ? (unten + oben) / 2 : x;
}

// Illinois-Verfahren für steigendes f mit f(unten) < 0 <= f(oben). Der Einschluss
// bleibt erhalten. Bei zu langsamem Fortschritt halbiert der nächste Schritt.
function nullstelle(unten, oben, f, fu, fo) {
    let seite = 0;
    for (let i = 0; i < 90 && oben - unten > 1e-13 * oben; i++) {
        const x = naechster(unten, oben, fu, fo, i % 6 === 5);
        const y = f(x);
        if (y === 0) return x;
        if (y > 0) {
            oben = x;
            fo = y;
            if (seite === 1) fu /= 2;
            seite = 1;
        } else {
            unten = x;
            fu = y;
            if (seite === -1) fo /= 2;
            seite = -1;
        }
    }
    return oben;
}

function strecke(r, m, tv, cp) {
    return teilstueck(r, m, tv, cp, r.hoehe_m);
}

function anschlusswege(h, ein, m, cp, hk) {
    const a = h.anschluss;
    const hin = strecke(a.hin, hk, ein, cp);
    const tv = hin.aus_c;
    const z = abgabe(h.kenn, tv, hk, cp);
    const zurueck = strecke(a.zurueck, hk, z.tr, cp);
    const bypass = strecke(a.bypass, m - hk, ein, cp);
    const rho = wasser(tv).rho;
    const hkPa = h.kv_hk_m3_h ? ventilPa(hk, rho, h.kv_hk_m3_h) : 0;
    const ventil = ventilPa(hk, rho, a.ventil_kv);
    const statisch = auftriebPa(1000 - wasser((tv + z.tr) / 2).rho, a.hk_hoehe_m);
    const auftrieb = hin.auftrieb_pa + statisch + zurueck.auftrieb_pa;
    const reibung = hin.reibung_pa + hkPa + ventil + zurueck.reibung_pa;
    const differenz = (bypass.reibung_pa - bypass.auftrieb_pa) - (reibung - auftrieb);
    return {hin, zurueck, bypass, z, rho, hkPa, ventil, auftrieb, reibung, differenz};
}

// Bei gegebenem Eintritt am T-Stück wird der HK-Zulauf mit dem jeweiligen
// Teilstrom abgekühlt. Diesen Temperaturabfall nicht dem ganzen Ring zuordnen.
function zielstrom(h, ein, m, cp) {
    if (!h.ziel_w) return 0;
    const fehlt = hk => {
        const tv = austritt(h.anschluss.hin, hk, ein, cp);
        const tr = tv - h.ziel_w / (cp * hk);
        return (tr > h.kenn.innen ? kennwert(h.kenn, tv, tr) : 0) - h.ziel_w;
    };
    const bei = m > 0 ? fehlt(m) : -1;
    return bei >= 0 ? nullstelle(0, m, fehlt, -h.ziel_w, bei) : null;
}

function mischung(w, hk, m) {
    if (m === 0) return w.bypass.aus_c;
    return w.bypass.aus_c + hk / m * (w.zurueck.aus_c - w.bypass.aus_c);
}

// Für die Suche nach dem kleinsten Ringstrom genügt die Prüfung, ob das
// Ventil am benötigten Heizkörperstrom noch drosseln kann.
export function zielMischung(h, ein, m, cp) {
    const hk = zielstrom(h, ein, m, cp);
    if (hk === null) return null;
    const w = anschlusswege(h, ein, m, cp, hk);
    if (w.differenz < -1e-8) return null;
    return mischung(w, hk, m);
}

function freierStrom(h, ein, m, cp) {
    if (!m) return 0;
    const f = hk => -anschlusswege(h, ein, m, cp, hk).differenz;
    const zu = f(0), voll = f(m);
    if (zu >= 0) return 0;
    if (voll < 0) return m;
    return nullstelle(0, m, f, zu, voll);
}

export function anschlussBerechnen(h, ein, m, cp, offen) {
    const frei = freierStrom(h, ein, m, cp);
    // Ohne Last bleibt die Station auch im offenen Vergleich geschlossen, wie beim festen Bypassanteil.
    const zu = h.ziel_w === 0;
    const ziel = offen && !zu ? null : zielstrom(h, ein, m, cp);
    const hk = Math.min(frei, ziel ?? frei);
    const x = m ? hk / m : 0;
    const w = anschlusswege(h, ein, m, cp, hk);
    const {hin, zurueck, bypass, z, rho} = w;
    const tv = hin.aus_c;
    const drossel = ziel !== null && ziel <= frei ? Math.max(0, w.differenz) : 0;
    // Zwei gleich große Druckabfälle in parallelen Wegen zählen nur einmal.
    // Aufteilung von Reibung und statischem Anteil nach Massenstrom.
    const reibung = x * (w.reibung + drossel) + (1 - x) * bypass.reibung_pa;
    const auftrieb = x * w.auftrieb + (1 - x) * bypass.auftrieb_pa;
    const teil = (t, ort) => ({...t, name: h.id + ' · ' + ort, parallel: true});
    return {
        teile: [teil(hin, 'zum Heizkörper'), teil(zurueck, 'vom Heizkörper'), teil(bypass, 'Bypass')],
        koerper: {
            id: h.id, raum: h.raum, art: h.art, ziel_w: h.ziel_w,
            ring_ein_c: ein, ein_c: tv, aus_c: z.tr, misch_c: mischung(w, hk, m),
            nutz_w: z.w, grenze_w: grenze(h.kenn, tv), soll_kg_h: bedarf(h.kenn, tv, h.ziel_w, cp),
            kg_h: hk, l_h: 1000 * hk / rho, bypass_kg_h: m - hk, anteil: x,
            anteil_max: m ? frei / m : 0, station_pa: reibung, station_auftrieb_pa: auftrieb,
            hk_pa: w.hkPa, zweigventil_offen_pa: w.ventil, zweigventil_pa: w.ventil + drossel,
            zweigventil_kv: kvBedarf(hk, rho, w.ventil + drossel),
            // Ein geschlossenes Ventil hält den Restdruck in beiden Richtungen.
            druckdifferenz_zweige_pa: m && !zu ? w.differenz - drossel : null,
        },
    };
}
