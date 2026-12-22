// Stückweise lineare Teilnetze für einen Iterationsschritt. Die Sekanten der
// Widerstände werden anschließend bei den neuen Strömen und Temperaturen erneuert.
import {bisektion, fordere, wasser} from './physik.mjs';

export function pumpendruck(pumpe, liter) {
    if ('dp_pa' in pumpe) return pumpe.dp_pa;
    const k = pumpe.kennlinie;
    for (let i = 1; i < k.length; i++) {
        const [q1, p1] = k[i - 1];
        const [q2, p2] = k[i];
        if (liter <= q2) return p1 + (p2 - p1) * (liter - q1) / (q2 - q1);
    }
    return null; // außerhalb des belegten Bereichs
}

function widerstand(z) {
    // Ersatzwiderstand nur zum Anfahren aus dem Stillstand. Im Ergebnis wird
    // ausschließlich der tatsächliche Druckverlust geprüft.
    const r = z.kg_h > 0 ? z.reibung_pa / z.kg_h : 1;
    return Math.max(1e-10, r);
}

function verbraucher(z) {
    const m = z.deckel_kg_h;
    if (m === 0) return [];
    const r = widerstand(z);
    const p = -z.auftrieb_pa;
    const punkte = [{p, m: 0, s: 1 / r}];
    if (m !== null) punkte.push({p: p + m * r, m, s: 0});
    return punkte;
}

// Für Parallelzweige addieren sich die Massenströme bei gleichem Druck.
// Die unterschiedliche statische Wirkung bleibt je Zweig erhalten.
function parallel(linien) {
    const wechsel = [];
    for (const linie of linien) {
        let vorher = 0;
        for (const {p, s} of linie) {
            wechsel.push({p, ds: s - vorher, dn: Number(s > 0) - Number(vorher > 0)});
            vorher = s;
        }
    }
    wechsel.sort((a, b) => a.p - b.p);
    const linie = [];
    let aktiv = 0, s = 0, m = 0, alt = 0;
    for (const w of wechsel) {
        m += (w.p - alt) * s;
        aktiv += w.dn;
        s = aktiv ? Math.max(0, s + w.ds) : 0;
        linie.push({p: w.p, m, s});
        alt = w.p;
    }
    return linie;
}

function strom(linie, druck) {
    let i = linie.length - 1;
    while (i >= 0 && linie[i].p > druck) i--;
    if (i < 0) return 0;
    const {p, m, s} = linie[i];
    return m + (druck - p) * s;
}

function pumpeTreffen(netz, linie) {
    const pumpe = netz.pumpe;
    if ('dp_pa' in pumpe) return pumpe.dp_pa;
    const faktor = 1000 / wasser(netz.vorlauf_c).rho;
    const qMax = pumpe.kennlinie.at(-1)[0];
    fordere(strom(linie, 0) * faktor <= qMax, 'Auftrieb führt über das Ende der Pumpenkennlinie hinaus.');
    return bisektion(0, pumpe.kennlinie[0][1], p => {
        const q = strom(linie, p) * faktor;
        return q > qMax || p >= pumpendruck(pumpe, q);
    });
}

function reihe(linie, a) {
    const r = widerstand(a);
    return linie.map(({p, m, s}) => ({p: p + r * m - a.auftrieb_pa, m, s: s / (1 + r * s)}));
}

export function druckschritt(netz, zustand) {
    const linien = new Map();
    for (const z of zustand.kreise.values()) linien.set(z.id, verbraucher(z));
    for (const a of netz.rueckweg) {
        const kinder = [...a.kinder, ...a.kreise].map(b => linien.get(b.id));
        const innen = parallel(kinder);
        const leitungen = zustand.abschnitte.get(a.id);
        linien.set(a.id, leitungen ? reihe(innen, leitungen) : innen);
    }
    const wurzel = netz.folge[0].id;
    const druck = new Map([[wurzel, pumpeTreffen(netz, linien.get(wurzel))]]);
    const m = new Map();
    for (const a of netz.folge) {
        const p = druck.get(a.id);
        for (const b of a.kinder) {
            const z = zustand.abschnitte.get(b.id);
            druck.set(b.id, p + z.auftrieb_pa - widerstand(z) * strom(linien.get(b.id), p));
        }
        for (const k of a.kreise) {
            const deckel = zustand.kreise.get(k.id).deckel_kg_h ?? Infinity;
            const wert = Math.min(deckel, strom(linien.get(k.id), p));
            fordere(Number.isFinite(wert) && wert >= 0, k.id + ' – ungültiger Massenstrom.');
            m.set(k.id, wert);
        }
    }
    return m;
}
