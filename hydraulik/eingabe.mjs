import {umrechnen} from './wanddecke.mjs';
import {pruefeStufe} from './thermostat.mjs';
import {pruefeKennfeld} from './kennfeld.mjs';
// Das Austauschformat ist auch die alleinige Eingabe für die Einzeldatei.
// Fehlende Zahlen bleiben Fehler. Leere Felder sind keine Nullen.
import {fordere, kennlinie, logMittel, rohrU, summe} from './physik.mjs';

import {produkt} from './rtl.mjs';
import {effektiveStation} from './ring.mjs';
import {typA} from './estrich.mjs';

export const FORMAT = 'eaf.dbr.rohrnetz/1';
export const FLAECHEN = ['boden', 'wand', 'decke'];
const ARTEN = new Set(['heizkoerper', ...FLAECHEN, 'einrohr']);
const NULLORT = 'Quelle';

function objekt(o, ort, schluessel) {
    fordere(o && typeof o === 'object' && !Array.isArray(o), ort + ' fehlt oder ist unvollständig.');
    const unbekannt = Object.keys(o).filter(k => !schluessel.includes(k));
    fordere(!unbekannt.length, ort + ' – unbekannte Felder ' + unbekannt.join(', '));
}

function text(t, ort, max = 500) {
    fordere(typeof t === 'string' && t.trim().length > 0 && t.length <= max && !/\p{Cc}/u.test(t),
        ort + ' – Text fehlt, ist zu lang oder enthält Steuerzeichen.');
}

function liste(feld, ort, maximum, minimum = 1) {
    fordere(Array.isArray(feld) && feld.length >= minimum && feld.length <= maximum,
        ort + ' – ' + minimum + ' bis ' + maximum + ' Einträge erforderlich.');
}

function bereich(n, ort, lo, hi) {
    fordere(Number.isFinite(n) && n >= lo && n <= hi, ort + ' – Zahl zwischen ' + lo + ' und ' + hi + ' erforderlich.');
    return n;
}

function kennung(o, ort, ids) {
    text(o?.id, ort + ' · Name', 120);
    const id = o.id;
    fordere(id.trim() === id && !ids.has(id) && !Object.hasOwn(Object.prototype, id),
        ort + ' – Name doppelt oder ungültig (' + id + ').');
    ids.add(id);
    return id;
}

function option(o, k, ort, lo, hi) {
    if (Object.hasOwn(o, k)) bereich(o[k], ort + ' · ' + k, lo, hi);
}

function pumpe(p) {
    objekt(p, 'Druckquelle', ['dp_pa', 'kennlinie', 'beleg']);
    text(p.beleg, 'Beleg der Druckquelle');
    fordere(Object.hasOwn(p, 'dp_pa') !== Object.hasOwn(p, 'kennlinie'),
        'Konstanten Differenzdruck oder eine Pumpenkennlinie eingeben.');
    if ('dp_pa' in p) return bereich(p.dp_pa, 'Anliegender Differenzdruck [Pa]', 0, 5e6);
    liste(p.kennlinie, 'Pumpenkennlinie', 200, 2);
    let letzterStrom = -1;
    let letzterDruck = Infinity;
    for (const punkt of p.kennlinie) {
        liste(punkt, 'Pumpenpunkt [l/h, Pa]', 2, 2);
        const q = bereich(punkt[0], 'Pumpenstrom [l/h]', 0, 1e8);
        const dp = bereich(punkt[1], 'Pumpendruck [Pa]', 0, 5e6);
        fordere(q > letzterStrom && dp <= letzterDruck, 'Pumpenstrom muss steigen, der Druck darf nicht steigen.');
        letzterStrom = q;
        letzterDruck = dp;
    }
    fordere(p.kennlinie[0][0] === 0 && letzterDruck === 0 && p.kennlinie[0][1] > 0,
        'Pumpenkennlinie vom Absperrdruck bis 0 Pa angeben. Keine Verlängerung über Messpunkte.');
}

function raeumePruefen(felder) {
    const ids = new Set();
    const raeume = new Map();
    liste(felder, 'Räume', 1000);
    for (const r of felder) {
        const ort = kennung(r, 'Raum', ids);
        objekt(r, ort, ['id', 'temperatur_c', 'last_w', 'beleg']);
        bereich(r.temperatur_c, ort + ' · Raumtemperatur [°C]', 5, 40);
        bereich(r.last_w, ort + ' · Heizlast [W]', 0, 1e7);
        text(r.beleg, ort + ' · Lastbeleg');
        raeume.set(r.id, {...r, ziele: [], rest: []});
    }
    return raeume;
}

const ROHR = ['di_mm', 'laenge_m', 'rauheit_mm', 'zeta', 'kv_m3_h'];

function waermedurchgang(di, a, ort) {
    objekt(a, ort, ['wand_mm', 'lambda_w_mk', 'alpha_i', 'alpha_a', 'daemm_mm', 'daemm_lambda_w_mk', 'beleg']);
    text(a.beleg, ort + ' · Quelle für Maße und Wärmeübergang');
    bereich(a.wand_mm, ort + ' · Wanddicke [mm]', .01, 200);
    bereich(a.lambda_w_mk, ort + ' · Wärmeleitfähigkeit [W/(m K)]', .01, 1000);
    bereich(a.alpha_i, ort + ' · Wärmeübergang innen [W/(m² K)]', .01, 1e6);
    bereich(a.alpha_a, ort + ' · Wärmeübergang außen [W/(m² K)]', .01, 1e6);
    if ('daemm_mm' in a || 'daemm_lambda_w_mk' in a) {
        bereich(a.daemm_mm, ort + ' · Dämmstärke [mm]', .01, 1000);
        bereich(a.daemm_lambda_w_mk, ort + ' · Wärmeleitfähigkeit der Dämmung [W/(m K)]', .001, 10);
    }
    return rohrU(di / 1000, (di + 2 * a.wand_mm) / 1000, a.lambda_w_mk, a.alpha_i, a.alpha_a,
        (a.daemm_mm ?? 0) / 1000, a.daemm_lambda_w_mk);
}

function rohr(r, ort, art, raeume) {
    const aktiv = art === 'aktiv';
    const extra = ['umgebung_c', 'u_w_mk', 'in_raum', 'rohrwand'];
    if (art === 'ring') extra.push('hoehe_m');
    objekt(r, ort, aktiv ? ROHR : ROHR.concat(extra));
    bereich(r.laenge_m, ort + ' · Länge [m]', 0.001, 1e5);
    bereich(r.di_mm, ort + ' · Innendurchmesser [mm]', 1, 2000);
    bereich(r.rauheit_mm, ort + ' · Rauheit [mm]', 0, r.di_mm * 0.05);
    bereich(r.zeta, ort + ' · Summe ζ', 0, 1e5);
    option(r, 'kv_m3_h', ort, 0.0001, 1e5);
    if (aktiv) return r;
    if ('rohrwand' in r) {
        fordere(!('u_w_mk' in r), ort + ' – Wärmedurchgang direkt oder aus der Rohrwand angeben.');
        r = {...r, u_w_mk: waermedurchgang(r.di_mm, r.rohrwand, ort)};
    }
    if (art === 'ring') bereich(r.hoehe_m, ort + ' · Höhendifferenz [m]', -r.laenge_m, r.laenge_m);
    bereich(r.u_w_mk, ort + ' · Wärmedurchgang [W/(m K)]', 0, 200);
    if (r.u_w_mk || 'umgebung_c' in r) bereich(r.umgebung_c, ort + ' · Umgebung [°C]', 5, 50);
    if ('in_raum' in r) {
        fordere(raeume.has(r.in_raum) && raeume.get(r.in_raum).temperatur_c === r.umgebung_c && r.u_w_mk > 0,
            ort + ' – Wärmezuordnung erfordert Raum, passende Umgebungstemperatur und Wärmedurchgang.');
    }
    return r;
}

function anschluss(a, ids, raeume) {
    const ort = kennung(a, 'Abschnitt', ids);
    objekt(a, ort, ['id', 'von', 'hoehe_m', 'hin', 'zurueck', 'beleg']);
    text(a.von, ort + ' · Ausgangspunkt');
    text(a.beleg, ort + ' · Rohrdaten');
    const hin = rohr(a.hin, ort + ' · Vorlauf', 'leitung', raeume);
    const rueck = a.zurueck === 'wie_hin' ? hin : rohr(a.zurueck, ort + ' · Rücklauf', 'leitung', raeume);
    const l = Math.min(a.hin.laenge_m, rueck.laenge_m);
    bereich(a.hoehe_m, ort + ' · Höhe zum Verbraucher [m]', -l, l);
    return {...a, hin, zurueck: rueck, kinder: [], kreise: []};
}

function zielZuordnen(h, raeume, restErlaubt) {
    const raum = raeume.get(h.raum);
    fordere(raum, h.id + ' – Raum fehlt.');
    if (h.ziel_w === 'rest') {
        fordere(restErlaubt, raum.id + ' – Restlast nur an direkte Heizkörper vergeben.');
        raum.rest.push(h.id);
    } else {
        bereich(h.ziel_w, h.id + ' · Lastanteil [W]', 0, raum.last_w);
        raum.ziele.push(h.ziel_w);
    }
    if (!h.kennfeld) bereich(h.n, h.id + ' · Exponent', 1, 2);
    return raum;
}

const HK = ['norm_w', 'bezug_c', 'min_prozent', 'kv_hk_m3_h', 'katalog'];
const ZIEL = ['raum', 'ziel_w', 'n'];
const BASIS = ['id', 'art', 'beleg'];
const FLAECHE = ['aktiv_m2', 'q_grenz_w_m2', 'vl_max_c', 'zusatz_prozent',
    'kreisrohr', 'grenzbeleg', 'laenge_max_m', 'rtl', 'oberflaeche'];

function heizkoerper(h) {
    bereich(h.norm_w, h.id + ' · Bezugsleistung [W]', 0.01, 1e7);
    liste(h.bezug_c, h.id + ' · Bezug [Vorlauf, Rücklauf, Raum]', 3, 3);
    const [v, r, i] = h.bezug_c;
    for (const t of h.bezug_c) bereich(t, h.id + ' · Bezugstemperatur [°C]', 0, 120);
    fordere(v > r && r > i, h.id + ' – Bezug erfordert Vorlauf über Rücklauf und Rücklauf über Raumtemperatur.');
    option(h, 'kv_hk_m3_h', h.id, 0.0001, 1e5);
    if ('min_prozent' in h) {
        bereich(h.min_prozent, h.id + ' · Mindestanteil [%]', 0.001, 100);
        fordere(v === 75 && r === 65 && i === 20, h.id + ' – VDI-Mindestanteil erfordert Bezug 75/65/20 °C.');
    }
    if ('katalog' in h) {
        const k = h.katalog;
        objekt(k, h.id + ' · Katalog', ['quelle', 'schluessel', 'hinweis', 'norm_w', 'n', 'min_prozent']);
        text(k.quelle, h.id + ' · Katalogbeleg');
        text(k.schluessel, h.id + ' · Katalogschlüssel');
        fordere(['Bestand', 'Korrekturprobe'].includes(k.hinweis) && k.norm_w === h.norm_w && k.n === h.n
            && k.min_prozent === (h.min_prozent ?? null) && v === 75 && r === 65 && i === 20,
            h.id + ' – Leistungsdaten passen nicht zum ausgewählten Artikel. Katalogbezug lösen oder neu wählen.');
    }
}

function oberflaeche(h, raum) {
    const o = h.oberflaeche;
    const felder = ['max_c', 'spitzenzuschlag_k', 'beleg'];
    if (h.art !== 'boden' && !h.kennfeld) felder.push('alpha_w_m2k');
    objekt(o, h.id + ' · Oberfläche', felder);
    bereich(o.max_c, h.id + ' · zulässige Spitze [°C]', raum.temperatur_c, 100);
    bereich(o.spitzenzuschlag_k, h.id + ' · obere Differenz zum Mittel [K]', 0, 60);
    text(o.beleg, h.id + ' · Oberflächenbeleg');
    if (h.art !== 'boden' && !h.kennfeld) bereich(o.alpha_w_m2k, h.id + ' · Systemkennwert der Oberfläche', 0.1, 100);
}

function aufbau(h, r) {
    const ort = h.id + ' · Typ A';
    const a = h.aufbau;
    objekt(a, ort, ['typ', 'rohr', 'abstand_mm', 'belag_m2k_w', 'max_c',
        'r_daemmung', 'r_decke', 'r_putz', 'unten_c', 'beleg']);
    fordere(h.art === 'boden' && a.typ === 'A-CT45-16x2' && ['PE-X', 'PE-RT'].includes(a.rohr)
        && h.kreisrohr?.di_mm === 12, ort + ' – nur PE-X oder PE-RT 16 × 2 mm in Zementestrich, Überdeckung 45 mm.');
    text(a.beleg, ort + ' · Beleg zum Aufbau');
    bereich(a.max_c, ort + ' · zulässige Spitze', r.temperatur_c + .1, r.temperatur_c + 15);
    for (const key of ['r_daemmung', 'r_decke', 'r_putz']) bereich(a[key], ort + ' · ' + key, 0, 100);
    fordere(a.r_daemmung > 0, ort + ' – Dämmung zum Untergrund erforderlich.');
    bereich(a.unten_c, ort + ' · Raum unter der Heizfläche', 0, r.temperatur_c);
    const rechnung = typA(a, r.temperatur_c);
    if (h.oberflaeche) fordere(h.oberflaeche.max_c === a.max_c, ort + ' – widersprüchliche Oberflächengrenzen.');
    return {...h, rechnung, n: 1, dt_ref_k: 10, q_ref_w_m2: rechnung.kh_w_m2k * 10,
        zusatz_prozent: 100 * rechnung.anteil_unten,
        q_grenz_w_m2: Math.min(h.q_grenz_w_m2 ?? Infinity, rechnung.q_grenz_w_m2)};
}

function flaeche(h, raum) {
    bereich(h.aktiv_m2, h.id + ' · aktive Fläche [m²]', 0.01, 1e4);
    if (!h.kennfeld) bereich(h.q_ref_w_m2, h.id + ' · Kennwert [W/m²]', 0.01, 2e3);
    if (!h.kennfeld) bereich(h.dt_ref_k, h.id + ' · Bezugsübertemperatur [K]', 0.01, 100);
    bereich(h.zusatz_prozent, h.id + ' · zusätzliche Wärmeabgabe [% der Nutzleistung]', 0, 500);
    bereich(h.q_grenz_w_m2, h.id + ' · spezifische Grenzleistung [W/m²]', 0.01, 2e3);
    bereich(h.vl_max_c, h.id + ' · zulässiger Vorlauf [°C]', 5, 110);
    text(h.grenzbeleg, h.id + ' · Nachweis für Aufbau, Oberfläche und Vorlauf');
    rohr(h.kreisrohr, h.id + ' · aktives Rohr', 'aktiv');
    option(h, 'laenge_max_m', h.id, 0.01, 1e5);
    if ('oberflaeche' in h) oberflaeche(h, raum);
    if (!('rtl' in h)) return;
    fordere(h.art === 'boden', h.id + ' – RTL ist hier nur für einen eigenen Bodenkreis vorgesehen.');
    objekt(h.rtl, h.id + ' · RTL', ['soll_c', 'umgebung_c', 'kv_m3_h', 'beleg', 'max_pa', 'gehaeuse', 'fuehler']);
    const s = h.rtl;
    bereich(s.soll_c, h.id + ' · RTL-Sollwert [°C]', raum.temperatur_c + 0.01, 100);
    bereich(s.umgebung_c, h.id + ' · Fühlerumgebung [°C]', 5, 80);
    bereich(s.kv_m3_h, h.id + ' · offener RTL-kv [m³/h]', 0.0001, 1e4);
    bereich(s.max_pa, h.id + ' · zulässiger RTL-Differenzdruck [Pa]', 1, 5e6);
    text(s.beleg, h.id + ' · RTL-Beleg');
    produkt(s, h.id);
}

function stationsrohre(a, id, raeume) {
    objekt(a, id, ['hin', 'zurueck', 'bypass', 'hk_hoehe_m', 'ventil_kv', 'beleg']);
    text(a.beleg, id + ' · Quelle der Anschlussdaten');
    const hin = rohr(a.hin, id + ' · zum Heizkörper', 'ring', raeume);
    const zurueck = rohr(a.zurueck, id + ' · vom Heizkörper', 'ring', raeume);
    const bypass = rohr(a.bypass, id + ' · Bypass', 'ring', raeume);
    bereich(a.ventil_kv, id + ' · Heizkörperventil kv [m³/h]', .0001, 1e4);
    bereich(a.hk_hoehe_m, id + ' · Höhenänderung im Heizkörper [m]', -8, 8);
    fordere(Math.abs(hin.hoehe_m + a.hk_hoehe_m + zurueck.hoehe_m - bypass.hoehe_m) < 1e-8,
        id + ' – Höhen von Bypass und Heizkörperweg zwischen den Abzweigen müssen übereinstimmen.');
    return {...a, hin, zurueck, bypass};
}

function station(h, ids, raeume) {
    kennung(h, 'Ringstation', ids);
    const modell = 'anschluss' in h ? ['anschluss'] : ['anteil_max', 'station_kv', 'armatur'];
    objekt(h, h.id, [...BASIS, ...ZIEL, ...HK, 'station_max_pa', 'danach', ...modell]);
    fordere(h.art === 'heizkoerper', h.id + ' – im Ring nur Heizkörper zulässig.');
    text(h.beleg, h.id + ' · Stationsbeleg');
    const r = zielZuordnen(h, raeume, false);
    heizkoerper(h);
    const danach = rohr(h.danach, h.id + ' · Rohr zur nächsten Station oder zum Austritt', 'ring', raeume);
    option(h, 'station_max_pa', h.id, 1, 5e6);
    if ('anschluss' in h) {
        const anschluss = stationsrohre(h.anschluss, h.id, raeume);
        return {...h, danach, anschluss, kenn: kennlinie(h, r)};
    }
    bereich(h.anteil_max, h.id + ' · Anteil am Ringmassenstrom', 0.001, 1);
    bereich(h.station_kv, h.id + ' · Stations-kv [m³/h]', 0.0001, 1e4);
    if ('armatur' in h) {
        fordere(['RA-KE', 'RA-KEW'].includes(h.armatur) && Math.abs(h.anteil_max - 0.35) < 1e-9 &&
            h.station_kv === 2.5 && h.station_max_pa === 60000,
            h.id + ' – Danfoss RA-KE/RA-KEW erfordert 35 %, 2,5 m³/h und 60 kPa Einsatzgrenze.');
    }
    return {...h, danach, ...effektiveStation(h), kenn: kennlinie(h, r)};
}

function ring(k, ids, raeume) {
    liste(k.stationen, k.id + ' · Stationen', 150);
    const stationen = k.stationen.map(h => station(h, ids, raeume));
    option(k, 'ring_kg_h', k.id, 0.001, 1e7);
    if ('davor' in k) k = {...k, davor: rohr(k.davor, k.id + ' · Rohr vor dem ersten Heizkörper', 'ring', raeume)};
    const dz = summe(stationen.map(h => h.danach.hoehe_m + (h.anschluss?.bypass.hoehe_m ?? 0))) + (k.davor?.hoehe_m ?? 0);
    fordere(Math.abs(dz) < 1e-8, k.id + ' – Höhen im Ring schließen nicht am selben Knoten.');
    return {...k, stationen};
}

function kreisfelder(k, panel) {
    if (k.art === 'einrohr') return ['stationen', 'davor', 'ring_kg_h'];
    if (panel) return ZIEL.concat(HK,'thermostat');
    if ('umrechnung' in k) return ['raum','ziel_w','umrechnung',...FLAECHE];
    if ('aufbau' in k) return ['raum', 'ziel_w', 'aufbau', ...FLAECHE.filter(f => f !== 'zusatz_prozent')];
    if ('kennfeld' in k) return ['raum', 'ziel_w', 'kennfeld', ...FLAECHE];
    return ZIEL.concat(FLAECHE, 'q_ref_w_m2', 'dt_ref_k');
}

function kreis(k, ids, raeume, vorlauf) {
    const ort = kennung(k, 'Heizkreis', ids);
    fordere(ARTEN.has(k.art), ort + ' – unbekannte Heizkreisart.');
    const allgemein = [...BASIS, 'von', 'ventil_kv', 'ventil_max_pa', 'max_l_h'];
    const panel = k.art === 'heizkoerper';
    const felder = kreisfelder(k, panel);
    if (k.art==='boden' && k.rtl) felder.push('nur_rtl');
    objekt(k, ort, allgemein.concat(felder));
    text(k.beleg, ort + ' · Leistungs- und Armaturenbeleg');
    text(k.von, ort + ' · Anschluss');
    if ('nur_rtl' in k) {
        fordere(k.nur_rtl===true && !('ventil_kv' in k || 'ventil_max_pa' in k || 'max_l_h' in k),
            ort+' – bei ausschließlicher RTL-Regelung keine zweite Armatur oder Durchflussbegrenzung angeben.');
    } else {
        bereich(k.ventil_kv, ort + ' · Ventil-kv [m³/h]', 0.0001, 1e4);
    }
    if ('thermostat' in k) pruefeStufe(k);
    option(k, 'ventil_max_pa', ort, 1, 5e6);
    option(k, 'max_l_h', ort, 0.001, 1e7);
    if (k.art === 'einrohr') return ring(k, ids, raeume);
    if ('umrechnung' in k) {
        const a=k.umrechnung;
        objekt(a,k.id+' · Kennlinienumrechnung',['kh_null','kh_015','belag_m2k_w','einbau','beleg']);
        text(a.beleg,k.id+' · Beleg der Bodenkennlinien');
        const abgeleitet=umrechnen(k.art,a);
        k={...k,abgeleitet,n:1,dt_ref_k:10,q_ref_w_m2:abgeleitet.norm_w_m2};
    }
    if ('aufbau' in k) {
        fordere(raeume.has(k.raum), k.id + ' – Raum fehlt.');
        option(k, 'q_grenz_w_m2', k.id, .01, 2000);
        k = aufbau(k, raeume.get(k.raum));
    }
    const r = zielZuordnen(k, raeume, panel);
    if (panel) heizkoerper(k);
    else {
        if ('kennfeld' in k) pruefeKennfeld(k, r, vorlauf);
        flaeche(k, r);
    }
    return {...k, kenn: kennlinie(k, r)};
}

function topologie(abschnitte, kreise) {
    const wurzel = {id: NULLORT, kinder: [], kreise: []};
    const knoten = new Map([[NULLORT, wurzel], ...abschnitte.map(a => [a.id, a])]);
    for (const a of [...abschnitte, ...kreise]) {
        const eltern = knoten.get(a.von);
        fordere(eltern, a.id + ' – Anschluss unbekannt (' + a.von + ').');
        if (a.kinder) eltern.kinder.push(a);
        else eltern.kreise.push(a);
    }
    const folge = [wurzel];
    wurzel.pfad = [];
    for (const a of folge) {
        fordere(a.kinder.length + a.kreise.length > 0, a.id + ' – kein Verbraucher angeschlossen.');
        fordere(a.pfad.length <= 100, a.id + ' – mehr als 100 aufeinanderfolgende Abschnitte.');
        for (const b of a.kinder) {
            b.pfad = a.pfad.concat(b.id);
            folge.push(b);
        }
        for (const k of a.kreise) k.pfad = a.pfad;
    }
    fordere(folge.length === knoten.size, 'Abgetrennter oder zyklischer Leitungsweg. Für Einrohrkreise Ringstationen verwenden.');
    for (const k of kreise) {
        if (k.kennfeld) fordere(k.pfad.every(id => knoten.get(id).hin.u_w_mk === 0),
            k.id + ' – Tabelle mit festem Eintritt erfordert einen definierten Vorlauf ohne Abkühlung.');
    }
    return {folge, rueckweg: folge.toReversed()};
}

// Alle Restheizkörper eines Raums auf denselben Referenzpunkt umrechnen.
function restanteile(raeume, kreise) {
    const norm = new Map(), dt = logMittel(55, 45);
    for (const k of kreise) {
        if (k.ziel_w === 'rest') norm.set(k.id, k.kenn.k * dt ** k.n);
    }
    for (const r of raeume.values()) r.normsumme = summe(r.rest.map(id => norm.get(id)));
    for (const k of kreise) {
        if (k.ziel_w === 'rest') k.restanteil = norm.get(k.id) / raeume.get(k.raum).normsumme;
    }
}

export function aufbereiten(e) {
    objekt(e, 'Anlage', ['format', 'name', 'art', 'vorlauf_c', 'quellenmaximum_c', 'cp_wh_kgk',
        'pumpe', 'raeume', 'abschnitte', 'kreise', 'v_warn_m_s', 'r_warn_pa_m', 'system_rl_c']);
    fordere(e.format === FORMAT, 'Unbekanntes Netzformat. Erwartet wird ' + FORMAT + '.');
    text(e.name, 'Anlage', 150);
    fordere(['beispiel', 'projekt'].includes(e.art), 'Anlage als Beispiel oder Projekt kennzeichnen.');
    bereich(e.vorlauf_c, 'Vorlauf [°C]', 5, 110);
    option(e, 'system_rl_c', 'Systemrücklauf [°C]', 5, e.vorlauf_c - 0.001);
    bereich(e.quellenmaximum_c, 'Höchster möglicher Vorlauf [°C]', e.vorlauf_c, 110);
    bereich(e.cp_wh_kgk, 'Wärmekapazität [Wh/(kg K)]', 1.1, 1.25);
    option(e, 'v_warn_m_s', 'Anlage', 0.01, 20);
    option(e, 'r_warn_pa_m', 'Anlage', 1, 1e6);
    pumpe(e.pumpe);
    const raeume = raeumePruefen(e.raeume);
    const ids = new Set([NULLORT]);
    liste(e.abschnitte, 'Leitungsabschnitte', 1000, 0);
    liste(e.kreise, 'Heizkreise', 1000);
    const abschnitte = e.abschnitte.map(a => anschluss(a, ids, raeume));
    const kreise = e.kreise.map(k => kreis(k, ids, raeume, e.vorlauf_c));
    fordere(ids.size <= 2501, 'Mehr als 2500 Bauteile im Netz.');
    for (const r of raeume.values()) {
        const rest = r.last_w - summe(r.ziele);
        fordere(r.ziele.length > 0 || r.rest.length, r.id + ' – keine Heizfläche angeschlossen.');
        fordere(rest >= -1e-6 && (r.rest.length || rest < 1e-6),
            r.id + ' – Summe der Lastanteile passt nicht zur Raumheizlast.');
        r.rest_w = Math.max(0, rest);
    }
    restanteile(raeume, kreise);
    return {...e, raeume, kreise, abschnitte, ...topologie(abschnitte, kreise)};
}
