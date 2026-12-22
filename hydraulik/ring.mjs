// Mattioli, Scheithauer, Haag, Teile 1 bis 3 (1993). Am Abzweig teilt
// sich der örtliche Ringstrom. Nach jedem Bypass fließt wieder der ganze Strom.
import {anschlussBerechnen, zielMischung} from './anschluss.mjs';
import {abgabe, bedarf, bisektion, grenze, kennwert, summe, teilstueck, ventilPa, wasser} from './physik.mjs';

export function mischen(tv, tr, anteil) {
    return tv - anteil * (tv - tr);
}

// VDI 3805 Blatt 2, Anhang A. Eine zusätzliche Drossel im Heizkörperzweig
// verringert dessen kv. Der Bypass behält seinen eigenen Leitwert.
export function effektiveStation(h) {
    const bypass = h.station_kv * (1 - h.anteil_max);
    const hk = h.station_kv * h.anteil_max;
    const zweig = h.kv_hk_m3_h ? 1 / Math.hypot(1 / hk, 1 / h.kv_hk_m3_h) : hk;
    return {
        anteil_nenn: h.anteil_max,
        anteil_max: h.kv_hk_m3_h ? zweig / (bypass + zweig) : h.anteil_max,
        station_kv: h.kv_hk_m3_h ? bypass + zweig : h.station_kv,
    };
}

function folgerohr(rohr, m, tv, cp, name) {
    return {...teilstueck(rohr, m, tv, cp, rohr.hoehe_m), name};
}

// Für den Sollstrom zählen die nacheinander anfallenden Lasten. Ein nicht
// drosselbarer Vollstromkörper kann dem Ring zusätzliche Leistung entziehen.
function reicht(k, tv, m, cp) {
    let ein = k.davor ? teilstueck(k.davor, m, tv, cp, k.davor.hoehe_m).aus_c : tv;
    for (const h of k.stationen) {
        if (h.anschluss) {
            const misch = zielMischung(h, ein, m, cp);
            if (misch === null) return false;
            ein = teilstueck(h.danach, m, misch, cp, h.danach.hoehe_m).aus_c;
            continue;
        }
        const tr = ein - h.ziel_w / (cp * m * h.anteil_max);
        if (h.ziel_w && (tr <= h.kenn.innen || kennwert(h.kenn, ein, tr) < h.ziel_w)) return false;
        const q = h.anteil_max === 1 ? abgabe(h.kenn, ein, m, cp).w : h.ziel_w;
        ein = teilstueck(h.danach, m, ein - q / (m * cp), cp, h.danach.hoehe_m).aus_c;
    }
    return true;
}

export function ringbedarf(k, tv, cp) {
    const last = summe(k.stationen.map(h => h.ziel_w));
    if (last === 0) return 0;
    if (k.stationen.some(h => h.ziel_w > 0 && h.ziel_w >= grenze(h.kenn, tv))) return null;
    let oben = last / (cp * 10);
    for (let i = 0; i < 32; i++) {
        if (reicht(k, tv, oben, cp)) return bisektion(0, oben, m => reicht(k, tv, m, cp), 40);
        oben *= 2;
    }
    return null;
}

function abzweig(h, m, ein, cp, offen) {
    const req = bedarf(h.kenn, ein, h.ziel_w, cp);
    const max = h.anteil_max;
    // Modell mit festem Bypass-kv. Bei Vollstrom fehlt der Bypass.
    const regelt = max < 1 && (!offen || h.ziel_w === 0) && req !== null && m > 0;
    const x = regelt ? Math.min(max, req / m) : max;
    const kv = max === 1 ? h.station_kv : h.station_kv * (1 - max) / (1 - x);
    const druck = ventilPa(m, wasser(ein).rho, kv);
    const {w, tr} = abgabe(h.kenn, ein, m * x, cp);
    return {
        id: h.id, raum: h.raum, art: h.art, ziel_w: h.ziel_w,
        ein_c: ein, aus_c: tr, misch_c: mischen(ein, tr, x), nutz_w: w,
        grenze_w: grenze(h.kenn, ein), kg_h: m * x, soll_kg_h: req,
        l_h: 1000 * m * x / wasser(ein).rho, bypass_kg_h: m * (1 - x),
        anteil: x, anteil_nenn: h.anteil_nenn, anteil_max: max, station_kv: kv, station_pa: druck,
        hk_pa: h.kv_hk_m3_h ? ventilPa(m * x, wasser(ein).rho, h.kv_hk_m3_h) : 0,
    };
}

export function einrohr(k, tv, m, cp, offen) {
    const teile = [];
    const koerper = [];
    if (k.davor) teile.push(folgerohr(k.davor, m, tv, cp, 'Ringanfang'));
    let ein = teile.at(-1)?.aus_c ?? tv;
    for (const h of k.stationen) {
        const wege = h.anschluss ? anschlussBerechnen(h, ein, m, cp, offen) : null;
        const z = wege?.koerper ?? abzweig(h, m, ein, cp, offen);
        if (wege) teile.push(...wege.teile);
        koerper.push(z);
        const teil = folgerohr(h.danach, m, z.misch_c, cp, 'nach ' + z.id);
        teile.push(teil);
        ein = teil.aus_c;
    }
    const soll = ringbedarf(k, tv, cp);
    const druck = summe(koerper.map(h => h.station_pa));
    const statisch = summe(koerper.map(h => h.station_auftrieb_pa ?? 0));
    const ziel = summe(koerper.map(h => h.ziel_w));
    return {
        teile, koerper, aus_c: ein, zusatz_w: 0, ziel_w: ziel, soll_kg_h: soll,
        nutz_w: summe(koerper.map(h => h.nutz_w)), stationen_pa: druck, stationen_auftrieb_pa: statisch,
        ringvorgabe_kg_h: k.ring_kg_h ?? null,
    };
}
