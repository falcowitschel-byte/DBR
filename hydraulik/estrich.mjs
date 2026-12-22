// DIN EN 1264-2:2021-08, enger Prüffall Typ A.
// Unummanteltes PE-X/PE-RT 16 x 2 mm, 45 mm Zementestrich über dem Rohr.
// Nur die aufgeführten Stützstellen, kein allgemeiner Normdatenbestand.

export const BELAEGE = [0, .05, .1, .15];
const teilungsfaktor = [1.23, 1.188, 1.156, 1.134];
const werte = new Map([
    [100, {ad: [1.029, 1.025, 1.022, 1.018], bg: 89.3, ng: .033}],
    [150, {ad: [1.040, 1.034, 1.029, 1.024], bg: 76.3, ng: .076}],
    [200, {ad: [1.046, 1.040, 1.035, 1.030], bg: 63.1, ng: .123}],
]);

export function typA(a, ti) {
    const t = werte.get(a.abstand_mm);
    const i = BELAEGE.indexOf(a.belag_m2k_w);
    if (!t || i === -1) throw new RangeError(
        'Typ A – Stützstellen 100, 150 oder 200 mm und Belag 0, 0,05, 0,10 oder 0,15 m²K/W nutzen.');
    const oben = .045 / 1.2;
    const ab = (1/10.8 + .045) / (1/10.8 + oben + a.belag_m2k_w);
    // mu = 0 für 45 mm Überdeckung, mD = −1 für 16 mm Durchmesser, B = 6,7.
    const kh = 6.7 * ab * teilungsfaktor[i] ** (1 - a.abstand_mm/75) / t.ad[i];
    const phi = ((a.max_c - ti) / 9) ** 1.1;
    const dt = phi * (t.bg / kh) ** (1 / (1 - t.ng));
    const ro = .0926 + a.belag_m2k_w + oben;
    const ru = a.r_daemmung + a.r_decke + a.r_putz + .17;
    return {
        kh_w_m2k: kh, dt_grenz_k: dt, q_grenz_w_m2: dt * kh, ro_m2k_w: ro, ru_m2k_w: ru,
        anteil_unten: ro / ru, sockel_w_m2: (ti - a.unten_c) / ru,
    };
}

// Separate Wärmebilanz für einen kühleren Raum unter der aktiven Fläche.
// Bei zu wenig Wasser ist keine positive Nutzleistung mit Tr > Ti lösbar.
export function mitVerlust(k, tv, m, cp) {
    const kap = m*cp;
    const hub = Math.max(0, tv - k.innen);
    const q0 = k.unten_w;
    if (kap*hub <= q0) return {w: 0, tr: tv - hub, zusatz: kap*hub, unten_gueltig: false};
    // x = ln((Tv-Ti)/(Tr-Ti)), ΔTlm = hub*(1-exp(-x))/x.
    // Bisektion des Wärmegleichgewichts. Stabiles Verhalten auch nahe Tr = Ti.
    let lo = 0, hi = 50;
    for (let i = 0; i < 64; i++) {
        const x = (lo + hi)/2;
        const spreizung = -Math.expm1(-x)*hub;
        if (kap*spreizung > k.faktor * k.k * spreizung/x + q0) hi = x;
        else lo = x;
    }
    const spreizung = -Math.expm1(-hi) * hub;
    const w = Math.max(0, (spreizung*kap - q0) / k.faktor);
    return {w, tr: tv - spreizung, zusatz: w * (k.faktor - 1) + q0, unten_gueltig: true};
}
