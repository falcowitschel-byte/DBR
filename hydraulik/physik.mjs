import {tabellenabgabe, tabellenstrom, tabellenwert} from './kennfeld.mjs';
import {mitVerlust} from './estrich.mjs';
// Alle Drücke in Pa, Ströme in kg/h, cp in Wh/(kg K). Abschnitte zählen einfach.
export function fordere(bedingung, hinweis) {
    if (!bedingung) throw new RangeError(hinweis);
}

export function summe(werte) {
    return werte.reduce((a, b) => a + b, 0);
}

export function bisektion(unten, oben, ausreichend, schritte = 52) {
    for (let i = 0; i < schritte; i++) {
        const mitte = (unten + oben) / 2;
        if (ausreichend(mitte)) oben = mitte;
        else unten = mitte;
    }
    return oben;
}

// Kell und Vogel wie im EAF-Fachkern. Wasser ohne Zusätze, temperaturabhängige Dichte und Viskosität.
export function wasser(t) {
    fordere(t >= 5 - 1e-8 && t <= 110 + 1e-8, 'Wasser außerhalb 5 bis 110 °C.');
    const rho = (999.83952 + t * (16.945176 + t * (-7.9870401e-3 + t * (-46.170461e-6 +
        t * (105.56302e-9 - t * 280.54253e-12))))) / (1 + 16.87985e-3 * t);
    const mu = 2.414e-5 * 10 ** (247.8 / (t + 133.15));
    return {rho, mu};
}

// Newton in x = 1/sqrt(lambda). Unabhängig von der Fixpunktiteration des EAF-Kerns.
function colebrook(re, rauheit) {
    const a = rauheit / 3.7;
    const b = 2.51 / re;
    const faktor = 2 / Math.LN10;
    let x = 6;
    for (let i = 0; i < 16; i++) {
        const y = a + b * x;
        const schritt = (x + faktor * Math.log(y)) / (1 + faktor * b / y);
        x -= schritt;
        if (Math.abs(schritt) < 1e-12) return 1 / (x * x);
    }
    throw new RangeError('Rohrreibung konvergiert nicht.');
}

export function reibung(re, rauheit) {
    fordere(re >= 0 && rauheit >= 0 && rauheit <= 0.05, 'Reynolds-Zahl oder relative Rauheit ungültig.');
    if (re === 0) return 0;
    if (re < 2300) return 64 / re;
    if (re >= 4000) return colebrook(re, rauheit);
    // Stetiger Modellübergang für den Gleichlauf mit fach-abgleich.
    const anteil = (re - 2300) / 1700;
    return (1 - anteil) * 64 / 2300 + anteil * colebrook(4000, rauheit);
}

export function ventilPa(m, rho, kv) {
    return 100 * (m / kv) ** 2 / rho;
}

export function kvBedarf(m, rho, dp) {
    return m > 0 && dp > 0 ? m * Math.sqrt(100 / (rho * dp)) : null;
}

// Teil 3, Gl. 14, bezogen auf einen Meter. Für eine konzentrische Dämmung
// kommt ihr Zylinderwiderstand dazu. Die äußere Oberfläche wandert nach außen.
export function rohrU(di, da, lambda, innen, aussen, dicke = 0, daemmung = null) {
    fordere([di, da, lambda, innen, aussen].every(n => Number.isFinite(n) && n > 0) && da > di,
        'Ungültige Rohrmaße oder Wärmeübergangswerte.');
    fordere((dicke === 0 && daemmung === null) ||
        (Number.isFinite(dicke) && dicke > 0 && Number.isFinite(daemmung) && daemmung > 0),
        'Dämmstärke und Leitfähigkeit zusammen angeben.');
    const d = da + 2 * dicke;
    const r = dicke ? Math.log(d / da) / (2 * daemmung) : 0;
    return Math.PI / (1 / (innen * di) + Math.log(da / di) / (2 * lambda) + r + 1 / (aussen * d));
}

export function auftriebPa(deltaRho, hoehe) {
    return 9.81 * deltaRho * hoehe;
}

// Bei einem aktiven Flächenrohr stehen beide Temperaturen aus der Leistungsrechnung fest.
// Übrige Rohre nutzen einen ortsfesten Umgebungswert und die exakte Exponentiallösung.
function waerme(rohr, tv, kapazitaet, fest) {
    if (fest !== undefined) return {tr: fest, t: (tv + fest) / 2, verlust: 0};
    const ua = rohr.u_w_mk * rohr.laenge_m;
    if (!ua) return {tr: tv, t: tv, verlust: 0};
    const x = kapazitaet > 0 ? ua / kapazitaet : Infinity;
    const anteil = -Math.expm1(-x);
    const abstand = tv - rohr.umgebung_c;
    return {
        tr: tv - abstand * anteil, t: rohr.umgebung_c + abstand * anteil / x,
        verlust: kapazitaet * abstand * anteil,
    };
}

export function austritt(rohr, m, tv, cp) {
    return waerme(rohr, tv, cp * m).tr;
}

export function teilstueck(rohr, m, tv, cp, dz, fest) {
    const {tr, t, verlust} = waerme(rohr, tv, cp * m, fest);
    const {rho, mu} = wasser(t);
    const d = rohr.di_mm / 1000;
    const v = 4 * m / (3600 * rho * Math.PI * d * d);
    const re = rho * v * d / mu;
    const lambda = reibung(re, rohr.rauheit_mm / rohr.di_mm);
    const dynamisch = rho * v ** 2 / 2;
    const r = lambda * dynamisch / d;
    const rohrPa = r * rohr.laenge_m;
    const formPa = rohr.zeta * dynamisch;
    const armaturPa = rohr.kv_m3_h ? ventilPa(m, rho, rohr.kv_m3_h) : 0;
    // Das Netz muss je Umlauf höhengeschlossen sein. Der Bezugswert kürzt sich heraus.
    const auftrieb = auftriebPa(1000 - rho, dz);
    return {
        kg_h: m, l_h: 1000 * m / rho, ein_c: tv, aus_c: tr, mittel_c: t, rho_kg_m3: rho,
        laenge_m: rohr.laenge_m, di_mm: rohr.di_mm, rauheit_mm: rohr.rauheit_mm, zeta: rohr.zeta,
        kv_m3_h: rohr.kv_m3_h ?? null, hoehe_m: dz, v_m_s: v, re, lambda,
        bereich: bereich(re), pa_m: r, rohr_pa: rohrPa, zeta_pa: formPa, armatur_pa: armaturPa,
        reibung_pa: rohrPa + formPa + armaturPa, auftrieb_pa: auftrieb, abgabe_w: verlust,
        u_w_mk: rohr.u_w_mk ?? null, umgebung_c: rohr.umgebung_c ?? null,
        in_raum: rohr.in_raum ?? null,
    };
}

function bereich(re) {
    if (re === 0) return 'Stillstand';
    if (re < 2300) return 'laminar';
    return re < 4000 ? 'Übergang' : 'turbulent';
}

export function logMittel(v, r) {
    fordere(v >= r && r >= 0, 'Unzulässige Temperaturfolge.');
    if (v === r) return v;
    return r === 0 ? 0 : (v - r) / Math.log1p((v - r) / r);
}

// Kennlinie gibt NUTZleistung ab. rückseitige Zusatzabgabe wird nur wasserseitig addiert.
export function kennlinie(h, raum) {
    if (h.kennfeld) return {
        innen: raum.temperatur_c, faktor: 1 + h.zusatz_prozent / 100,
        punkte: h.kennfeld.punkte.map(([tr, q, o]) => [tr, q * h.aktiv_m2, o]),
    };
    const panel = h.art === 'heizkoerper';
    const norm = panel ? h.norm_w : h.aktiv_m2 * h.q_ref_w_m2;
    const dt = panel ? logMittel(h.bezug_c[0] - h.bezug_c[2], h.bezug_c[1] - h.bezug_c[2]) : h.dt_ref_k;
    return {
        innen: raum.temperatur_c, n: h.n, k: norm / dt ** h.n,
        unten_w: h.rechnung ? h.rechnung.sockel_w_m2 * h.aktiv_m2 : 0,
        faktor: panel ? 1 : 1 + h.zusatz_prozent / 100,
    };
}

export function grenze(k, tv) {
    if (k.punkte) return null;
    return k.k * Math.max(0, tv - k.innen) ** k.n;
}

export function kennwert(k, tv, tr) {
    if (k.punkte) return tabellenwert(k, tr);
    return k.k * logMittel(tv - k.innen, tr - k.innen) ** k.n;
}

// u = ln((Tv-Ti)/(Tr-Ti)), f(u) = (1-exp(-u))/u. Auch bei fast ausgekühltem
// Rücklauf bleibt die Rechnung stabil. Für n=1 ergibt sich die Exponentiallösung.
function relativ(u) {
    return u === 0 ? 1 : -Math.expm1(-u) / u;
}

export function abgabe(k, tv, m, cp) {
    const hub = tv - k.innen;
    if (m === 0) return {w: 0, tr: tv, zusatz: 0};
    if (k.unten_w) return mitVerlust(k, tv, m, cp);
    if (hub <= 0) return {w: 0, tr: tv, zusatz: 0};
    if (k.punkte) return tabellenabgabe(k, tv, m, cp);
    const a = k.faktor * k.k * hub ** (k.n - 1) / (m * cp);
    const u = k.n === 1 ? a : bisektion(0, Math.min(a, 50), x => x >= a * relativ(x) ** (k.n - 1));
    const delta = -Math.expm1(-u) * hub;
    const w = m * cp * delta / k.faktor;
    return {w, tr: tv - delta, zusatz: w * (k.faktor - 1)};
}

// null bezeichnet einen thermisch unerreichbaren Punkt. Das Gleichheitszeichen ist
// entscheidend, die Grenzleistung bei verschwindender Spreizung braucht unendlichen Strom.
export function bedarf(k, tv, ziel, cp) {
    if (ziel === 0) return 0;
    if (k.punkte) return tabellenstrom(k, tv, ziel, cp);
    const max = grenze(k, tv);
    if (ziel >= max) return null;
    const a = (ziel / max) ** (1 / k.n);
    const u = bisektion(0, Math.min(50, 1 / a), x => relativ(x) <= a);
    const spreizung = (tv - k.innen) * -Math.expm1(-u);
    return (ziel * k.faktor + (k.unten_w ?? 0)) / (cp * spreizung);
}

export function rtlGrenze(k, tv, rtl, cp) {
    if (!rtl || rtl.soll_c >= tv || (k.punkte && rtl.soll_c > k.punkte.at(-1)[0])) return null;
    return (kennwert(k, tv, rtl.soll_c) * k.faktor + (k.unten_w ?? 0)) / (cp * (tv - rtl.soll_c));
}
