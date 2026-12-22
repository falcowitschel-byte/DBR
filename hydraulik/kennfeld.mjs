// Produkttabelle für eine feste Raum- und Eintrittstemperatur. Zwischen zwei
// Stützstellen wird q über der Rücklauftemperatur linear interpoliert.
function pruefe(ok, grund) {
    if (!ok) throw new RangeError(grund);
}

export function pruefeKennfeld(h, raum, vorlauf) {
    const f = h.kennfeld;
    const ort = h.id + ' · Produkttabelle';
    pruefe(f && typeof f === 'object' && Object.keys(f).every(k => ['raum_c', 'vorlauf_c', 'punkte'].includes(k)),
        ort + ' unvollständig oder unbekannte Spalten.');
    pruefe(f.raum_c === raum.temperatur_c && f.vorlauf_c === vorlauf,
        ort + ' passt nicht zu Raumtemperatur und Vorlauf.');
    pruefe(Array.isArray(f.punkte) && f.punkte.length >= 2 && f.punkte.length <= 100,
        ort + ' braucht 2 bis 100 Stützpunkte.');
    let [t, q, o] = [f.raum_c, 0, f.raum_c];
    for (const p of f.punkte) {
        pruefe(Array.isArray(p) && p.length === 3 && p.every(Number.isFinite),
            ort + ' – je Zeile Rücklauf, W/m² und mittlere Oberfläche eintragen.');
        pruefe(p[0] > t && p[0] < f.vorlauf_c && p[1] > q && p[1] <= 2000 && p[2] >= o && p[2] <= vorlauf,
            ort + ' – aufsteigende und physikalisch plausible Werte erforderlich.');
        [t, q, o] = p;
    }
    const min = f.punkte[0];
    const max = f.punkte.at(-1);
    const ziel = h.ziel_w / h.aktiv_m2;
    pruefe(!ziel || (ziel >= min[1] - 1e-8 && ziel <= max[1] + 1e-8), ort + ' deckt den Lastanteil nicht ab.');
    pruefe(!h.rtl || h.rtl.soll_c >= min[0], ort + ' beginnt über dem RTL-Sollwert.');
}

function interpolieren(punkte, x, von, nach) {
    const i = punkte.findIndex(p => p[von] >= x);
    if (i <= 0) return punkte.at(i)[nach];
    const a = punkte[i - 1], b = punkte[i];
    return a[nach] + (b[nach] - a[nach]) * ((x - a[von]) / (b[von] - a[von]));
}

export function tabellenwert(k, tr) {
    return interpolieren(k.punkte, tr, 0, 1);
}

export function tabellenMittel(k, tr) {
    return interpolieren(k.punkte, tr, 0, 2);
}

export function tabellenstrom(k, tv, ziel, cp) {
    const tr = interpolieren(k.punkte, ziel, 1, 0);
    return ziel * k.faktor / ((tv - tr) * cp);
}

export function tabellenabgabe(k, tv, m, cp) {
    const punkte = k.punkte;
    const kapazitaet = m * cp / k.faktor;
    const i = punkte.findIndex(([tr, w]) => kapazitaet * (tv - tr) <= w);
    const j = i < 0 ? punkte.length - 1 : Math.max(1, i);
    const [ta, qa] = punkte[j - 1], [tb, qb] = punkte[j];
    const steigung = (qb - qa) / (tb - ta);
    // Nur der Schnitt der Energiebilanz mit einem belegten Intervall ist gültig.
    // Randwerte dienen intern der Druckiteration. Vor Ausgabe folgt die Bereichsprüfung.
    const tr = (tv * kapazitaet - qa + steigung * ta) / (steigung + kapazitaet);
    const gueltig = tr >= punkte[0][0] - 1e-7 && tr <= punkte.at(-1)[0] + 1e-7;
    const aus = Math.max(k.innen, Math.min(tv, tr));
    const w = kapazitaet * (tv - aus);
    return {w, tr: aus, zusatz: w * (k.faktor - 1), gueltig};
}

export function kennfeldgrenzen(n, z) {
    for (const k of n.kreise) {
        if (!k.kennfeld) continue;
        const wert = z.kreise.get(k.id);
        const p = k.kenn.punkte;
        const [unten, oben] = [p[0], p.at(-1)];
        const ziel = wert.ziel_w;
        const zielOk = !ziel || (ziel >= unten[1] - 1e-6 && ziel <= oben[1] + 1e-6);
        pruefe(wert.tabellenbereich && zielOk, k.id + ' – Betriebspunkt außerhalb der Produkttabelle. ' +
            'Weitere Messpunkte für den erreichbaren Durchfluss nötig.');
    }
}
