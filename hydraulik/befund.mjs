import {ventilAbgleich, ventilhinweise} from './thermostat.mjs';
import {katalogAbgleich} from './katalog.mjs';
import {kennfeldgrenzen} from './kennfeld.mjs';
// Ursache, Prüfsperren und Einsatzgrenzen. Gerechnet wird mit ungerundeten Werten.
import {aufbereiten} from './eingabe.mjs';
import {auslegung, betrieb} from './loeser.mjs';
import {fordere, grenze, logMittel} from './physik.mjs';
import {mindeststrom} from './mindeststrom.mjs';

const toleranzW = 0.01;
const zahl = (x, stellen = 1) => x.toLocaleString('de-DE', {maximumFractionDigits: stellen});
const watt = x => zahl(x, 0) + ' W';
const kpa = x => zahl(x / 1000, 2) + ' kPa';
const meldung = (stufe, code, ort, text) => ({stufe, code, ort, text});

function gegenprobe(h, z, cp) {
    if (h.kennfeld || z.kg_h <= 0 || !z.ziel_w) return {};
    // Bei festem Massenstrom und geforderter Leistung folgt die nötige Spreizung
    // direkt aus der Energiebilanz. Die logarithmische Übertemperatur liefert Tv.
    const delta = (z.ziel_w * h.kenn.faktor + h.kenn.unten_w) / (z.kg_h * cp);
    const dt = (z.ziel_w / h.kenn.k) ** (1 / h.n);
    const tv = h.kenn.innen + delta / -Math.expm1(-delta / dt);
    const hub = z.ein_c - h.kenn.innen;
    let norm = null;
    if (h.art === 'heizkoerper' && hub > delta) {
        const [v, r, i] = h.bezug_c;
        norm = z.ziel_w * (logMittel(v - i, r - i) / logMittel(hub, hub - delta)) ** h.n;
    }
    return {vl_noetig_c: tv, norm_noetig_w: norm,
        transportgrenze_w: Math.max(0, hub * z.kg_h * cp - h.kenn.unten_w) / h.kenn.faktor};
}

function temperaturBefund(netz, h, z) {
    if (h.kennfeld) return null;
    const quelle = grenze(h.kenn, netz.vorlauf_c);
    if (z.ziel_w >= quelle) return meldung('abweichung', 'HEIZFLAECHE', h.id,
        'Selbst direkt an der Quelle läge die Leistungsgrenze bei ' + watt(quelle) +
        '. Für ' + watt(z.ziel_w) + ' reicht die Fläche bei dieser Temperatur nicht aus.');
    if (z.ziel_w >= z.grenze_w) return meldung('abweichung', 'ABKUEHLUNG', h.id,
        'Nach Auskühlung und Mischung bleiben ' + zahl(z.ein_c) + ' °C am Eintritt. Die Leistungsgrenze liegt dort bei ' +
        watt(z.grenze_w) + '. Höheren Strom mit dem gesamten Zuleitungsweg prüfen.');
    return null;
}

function stromBefund(k, s, h, z) {
    const menge = zahl(z.kg_h) + ' kg/h';
    if (s.weg.gedrosselt && s.regelung === 'RTL') return meldung('hinweis', 'RTL_LIMIT', h.id,
        'RTL begrenzt den Rücklauf auf ' + zahl(k.rtl.soll_c) + ' °C. Bei ' + menge + ' fehlen dem Kreis ' +
        watt(z.ziel_w - z.nutz_w) + ' zum vorgesehenen Anteil.');
    if (s.weg.gedrosselt && s.regelung === 'Durchflussbegrenzer') return meldung('abweichung', 'MENGENGRENZE', h.id,
        'Der eingestellte Durchfluss begrenzt den Strom auf ' + menge + '.');
    if (k.art === 'einrohr') return meldung('abweichung', 'RINGANTEIL', h.id,
        'Mit ' + zahl(100 * z.anteil_max) + ' % örtlichem Teilstrom sind nur ' + menge +
        ' möglich. Für die Last wären hier ' + zahl(z.soll_kg_h) + ' kg/h nötig.');
    return meldung('abweichung', 'DRUCK', h.id, 'Der anliegende Druck ermöglicht ' + menge +
        '. Den größten Druckverlust verursacht ' + s.weg.groesster_verlust + ' mit ' + kpa(s.weg.groesster_verlust_pa) + '.');
}

function deckung(netz, k, s, h, z) {
    Object.assign(z, gegenprobe(h, z, netz.cp_wh_kgk));
    if (z.ziel_w - z.nutz_w <= toleranzW) return [];
    const liste = [temperaturBefund(netz, h, z) ?? stromBefund(k, s, h, z)];
    if (h.art === 'heizkoerper' && z.transportgrenze_w <= z.ziel_w && z.kg_h > 0) {
        liste.push(meldung('abweichung', 'TRANSPORT', h.id, 'Selbst bei Rücklauf bis auf Raumtemperatur könnten ' +
            zahl(z.kg_h) + ' kg/h bei ' + zahl(z.ein_c) + ' °C höchstens ' + watt(z.transportgrenze_w) +
            ' übertragen. Ein größerer Heizkörper allein deckt bei diesem Strom die Last nicht.'));
    }
    return liste;
}

function produktbefunde(n, h, z) {
    const liste = [];
    if (h.anschluss && Math.abs(z.druckdifferenz_zweige_pa ?? 0) > .02) liste.push(meldung('sperre',
        'ZWEIGDRUCK', h.id, 'Die Drücke beider Wege lassen sich bei vorgegebener Fließrichtung nicht ausgleichen. ' +
        'Auftrieb und mögliche Rückströmung im Bypass oder Heizkörperzweig untersuchen.'));
    if (h.station_max_pa && (z.zweigventil_pa ?? z.station_pa) > h.station_max_pa) liste.push(meldung('sperre',
        'STATION_DRUCK', h.id, 'Der Differenzdruck an der Stationsarmatur übersteigt ' + kpa(h.station_max_pa) + '.'));
    if (h.katalog) {
        const probe = h.katalog.hinweis === 'Korrekturprobe';
        liste.push(meldung(probe ? 'pruefen' : 'hinweis', 'KATALOG', h.id,
            (probe ? 'Korrekturprobe der Datenfelder. ' : '') + h.katalog.quelle +
            ' · Ausführung und Jahr mit dem eingebauten Heizkörper abgleichen.'));
    }
    if (!h.min_prozent) return liste;
    const m = mindeststrom(n, h, z);
    z.mindeststrom = m;
    if (m.vergleich === 'offen') liste.push(meldung('pruefen', 'MINIMUM_OFFEN', h.id,
        'Für den Mindestmassenstrom einen festen Systemrücklauf oberhalb der Raumtemperatur angeben.'));
    if (m.vergleich === 'unterschritten') liste.push(meldung('abweichung', 'MINIMUM_SYSTEM', h.id,
        'Bei ' + zahl(m.system_vl_c) + '/' + zahl(m.system_rl_c) + ' °C beträgt der Vergleichsstrom ' +
        zahl(m.system_prozent) + ' % des Normstroms. Gefordert sind mindestens ' + zahl(m.prozent) + ' %.'));
    if (z.ziel_w > 0 && z.kg_h + 1e-6 < m.min_kg_h) liste.push(meldung('pruefen', 'MINIMUM_BETRIEB', h.id,
        'Im gerechneten Betrieb liegen ' + zahl(z.kg_h) + ' kg/h unter dem Bezugswert von ' + zahl(m.min_kg_h) +
        ' kg/h. Gültigkeit der Kennlinie für diesen Teilstrom prüfen.'));
    return liste;
}

// Rechenbedingung der Bodenkennlinie. Sie betrifft auch umgerechnete Wand- und Deckenflächen.
function durchflusspruefung(k, z) {
    const liste = [];
    const gering = z.kg_h > 0 && z.koerper[0].m_d_kg_hm <= 4000 + 1e-6;
    if (k.art === 'boden' && gering) {
        liste.push(meldung('pruefen', 'BODEN_STROM', k.id,
            'Massenstrom je Meter Innendurchmesser ' + zahl(z.koerper[0].m_d_kg_hm, 0) +
            ' kg/(h·m). Die Rechenbedingung > 4.000 nach DIN EN 1264-2, Abschnitt 4, ist nicht erfüllt. ' +
            'Leistung bei kleinem Durchfluss separat belegen.'));
    }
    if (k.umrechnung) {
        liste.push(meldung(gering?'pruefen':'hinweis','UMRECHNUNG',k.id,
            'Kennlinie nach DIN EN 1264-5 aus zwei Bodenkennlinien desselben Aufbaus umgerechnet. '+
            (gering?'Kleinen Durchfluss gesondert belegen.':'Einbau, Bezugstemperaturen und Abdeckung prüfen.')));
    }
    return liste;
}

function grenzpruefung(k, z, maximum) {
    const liste = [];
    const sperre = (code, text) => liste.push(meldung('sperre', code, k.id, text));
    if (z.unten_gueltig === false) sperre('WAERME_UNTEN',
        'Der Strom reicht nicht für den Wärmeverlust nach unten. Keine belastbare Nutzleistung.');
    liste.push(...durchflusspruefung(k, z));
    if (!k.oberflaeche) {
        liste.push(meldung('pruefen', 'OBERFLAECHE_OFFEN', k.id,
            'Örtliche Oberflächentemperatur nicht geprüft. Beleg für die Temperaturspitze fehlt.'));
    } else if (z.koerper[0].oberflaeche_oben_c > k.oberflaeche.max_c + 1e-8) {
        sperre('OBERFLAECHE', 'Die obere Abschätzung der Oberflächentemperatur liegt über ' +
            zahl(k.oberflaeche.max_c) + ' °C. Belag, Verlegeabstand und Zulauf prüfen.');
    }
    if (maximum > k.vl_max_c) {
        const was = k.rtl ? ' Der RTL-Begrenzer wirkt auf den Rücklauf.' : '';
        sperre('VORLAUF', 'Möglicher Eintritt ' + zahl(maximum) + ' °C über der Aufbaugrenze von ' +
            zahl(k.vl_max_c) + ' °C.' + was + ' Vorlaufschutz und Aufbau klären.');
    }
    if (z.koerper[0].spezifisch_w_m2 > k.q_grenz_w_m2 + 1e-8) {
        sperre('FLAECHENGRENZE', 'Die spezifische Abgabe überschreitet die angegebene Grenze von ' +
            zahl(k.q_grenz_w_m2) + ' W/m². Oberfläche und Aufbau prüfen.');
    }
    if (k.laenge_max_m && k.kreisrohr.laenge_m > k.laenge_max_m) {
        sperre('LAENGE', 'Aktive Kreislänge überschreitet die eingegebene Systemgrenze.');
    }
    if (k.rtl?.umgebung_c > k.rtl?.soll_c) {
        sperre('FUEHLER', 'Umgebung des RTL-Fühlers ist wärmer als sein Sollwert. Regelung ungeklärt.');
    }
    if (k.rtl && z.weg.rtl_gesamt_pa > k.rtl.max_pa) {
        sperre('RTL_DRUCK', 'Der gerechnete Differenzdruck am RTL übersteigt den angegebenen Grenzwert.');
    }
    return liste;
}

function rohrhinweise(n, t, ort) {
    const punkte = [];
    if (n.v_warn_m_s && t.v_m_s > n.v_warn_m_s) punkte.push(zahl(t.v_m_s, 2) + ' m/s');
    if (n.r_warn_pa_m && t.pa_m > n.r_warn_pa_m) punkte.push(zahl(t.pa_m, 0) + ' Pa/m');
    return punkte.length ? [meldung('pruefen', 'ROHR', ort + ' · ' + t.name,
        'Eingegebene Warnschwelle überschritten (' + punkte.join(', ') + ').')] : [];
}

function pfadpruefung(k, z, soll) {
    const liste = [];
    if (soll?.weg.reserve_pa != null && soll.weg.reserve_pa < -0.02) {
        liste.push(meldung('abweichung', 'DRUCKBEDARF', k.id,
            'Bei gleichzeitiger Sollversorgung fehlen auf diesem Weg ' + kpa(-soll.weg.reserve_pa) + '.'));
    }
    if (k.ventil_max_pa && z.weg.ventil_gesamt_pa > k.ventil_max_pa) {
        liste.push(meldung('sperre', 'VENTILDRUCK', k.id, 'Möglicher Ventildruck über dem eingetragenen Grenzwert.'));
    }
    if (z.ziel_w > 0 && z.kg_h === 0) {
        liste.push(meldung('abweichung', 'STILLSTAND', k.id, 'Kein Durchfluss. Druckquelle und Auftrieb prüfen.'));
    }
    if (k.ring_kg_h && z.kg_h + 1e-4 < k.ring_kg_h) {
        liste.push(meldung('pruefen', 'RINGVORGABE', k.id, 'Der verfügbare Druck reicht für die Ringvorgabe nicht aus.'));
    }
    return liste;
}

function kreisbefunde(n, k, z, soll) {
    const liste = pfadpruefung(k, z, soll);
    const koerper = k.stationen ?? [k];
    for (const [i, h] of koerper.entries()) {
        liste.push(...deckung(n, k, z, h, z.koerper[i]), ...produktbefunde(n, h, z.koerper[i]));
    }
    if (k.kreisrohr) liste.push(...grenzpruefung(k, z, Math.max(n.quellenmaximum_c, z.ein_c)));
    const absperrdruck = n.pumpe.dp_pa ?? n.pumpe.kennlinie[0][1];
    if (absperrdruck > Math.min(k.rtl?.max_pa ?? Infinity, k.ventil_max_pa ?? Infinity)) {
        liste.push(meldung('pruefen', 'SCHLIESSDRUCK', k.id,
            'Der Druck der Quelle bei geschlossenen Ventilen übersteigt eine Armaturengrenze. ' +
            'Tatsächliche Druckbegrenzung und Betrieb bei Teillast prüfen.'));
    }
    for (const t of z.teile) liste.push(...rohrhinweise(n, t, k.id));
    return liste;
}

function beurteilung(n, ist, soll, offen) {
    const liste = [];
    if (!soll) liste.push(meldung('pruefen', 'KEIN_SOLL', n.name,
        'Kein gemeinsamer endlicher Sollpunkt ermittelt. Sollwerte am erreichten Eintritt einzeln beurteilen.'));
    else if (soll.gesamt.pumpe_pa === null) liste.push(meldung('abweichung', 'PUMPENBEREICH', n.name,
        'Der Sollstrom liegt außerhalb der Pumpenkennlinie.'));
    for (const r of ist.raeume.values()) {
        if (r.fehlend_w > toleranzW) liste.push(meldung('abweichung', 'FEHLBETRAG', r.id,
            'Zur Raumheizlast fehlen ' + watt(r.fehlend_w) + '.'));
        if (r.ueber_w > toleranzW) liste.push(meldung('pruefen', 'UEBERSCHUSS', r.id,
            'Rechnerischer Überschuss ' + watt(r.ueber_w) + '. Teillast und Regelbarkeit prüfen.'));
    }
    for (const k of n.kreise) {
        const z=ist.kreise.get(k.id);
        liste.push(...kreisbefunde(n, k, z, soll?.kreise.get(k.id)),
            ...ventilhinweise(k,z,offen,Math.max(n.quellenmaximum_c,z.ein_c)));
        if (k.nur_rtl) liste.push(meldung('hinweis','NUR_RTL',k.id,
            'Nur der Rücklaufbegrenzer regelt diesen Kreis. Die Wunschleistung begrenzt den Durchfluss nicht.'));
        if (n.art==='projekt' && k.von==='Quelle') liste.push(meldung('pruefen','DIREKT',k.id,
            'Kein eigener Zuleitungsweg angegeben. Druck und Temperatur gelten hier am direkten Anschluss. '+
            'Vorgelagerte Engpässe sind nur bei vollständig aufgenommenem Leitungsweg erfasst.'));
    }
    for (const a of ist.abschnitte.values()) {
        liste.push(...rohrhinweise(n, a.hin, a.id), ...rohrhinweise(n, a.zurueck, a.id));
    }
    return liste;
}

function ausgabe(z) {
    if (!z) return null;
    return {
        ...z, kreise: [...z.kreise.values()], abschnitte: [...z.abschnitte.values()].reverse(),
        raeume: [...z.raeume.values()],
    };
}

function produktpruefung(eingabe, quellen) {
    const liste=[];
    for (const [art,pruefung,katalog] of [['Heizkörper',katalogAbgleich,quellen.katalog],
            ['Ventile',ventilAbgleich,quellen.ventile]]) {
        const fehler=pruefung(eingabe,katalog);
        fordere(!katalog || !fehler.length,fehler.join(' '));
        for (const grund of fehler) liste.push(meldung('pruefen','ARTIKEL_OFFEN',art,grund));
    }
    return liste;
}

// Vergleich bei geschlossenem RTL. Nur in Räumen mit expliziter Restlastzuordnung.
// Auch gemeinsam benutzte Leitungen und die übrigen Verbraucher werden neu gelöst.
function rtlProbe(eingabe, n, offen) {
    const ohne = eingabe.kreise.filter(k=>k.rtl && n.raeume.get(k.raum).rest.length);
    if (!ohne.length) return null;
    const zu = new Set(ohne.map(k=>k.id));
    const kreise = eingabe.kreise.filter(k=>!zu.has(k.id));
    const wege = new Set(n.kreise.filter(k=>!zu.has(k.id)).flatMap(k=>k.pfad));
    const abschnitte = eingabe.abschnitte.filter(a=>wege.has(a.id));
    const fall = {zu:[...zu]};
    try {
        const test = aufbereiten({...eingabe,kreise,abschnitte});
        const z = betrieb(test,offen);
        kennfeldgrenzen(test,z);
        const betroffene = new Set(ohne.map(k=>k.raum));
        const raeume = [...z.raeume.values()].filter(r=>betroffene.has(r.id));
        const hk = [...z.kreise.values()].flatMap(k=>k.koerper)
            .filter(h=>betroffene.has(h.raum) && test.raeume.get(h.raum).rest.includes(h.id));
        const hinweise = beurteilung(test,z,auslegung(test),offen);
        return {...fall,raeume,heizkoerper:hk,hinweise,gesamt:z.gesamt};
    } catch (e) {
        return {...fall,fehler:e.message};
    }
}

export function pruefen(eingabe, offen = false, quellen = {}) {
    const n = aufbereiten(eingabe);
    const artikel = produktpruefung(eingabe,quellen);
    const ist = betrieb(n, offen);
    const soll = auslegung(n);
    kennfeldgrenzen(n, ist);
    if (soll) kennfeldgrenzen(n, soll);
    const hinweise = [...beurteilung(n, ist, soll, offen), ...artikel];
    const sperre = hinweise.some(h => h.stufe === 'sperre');
    const fehlbetrag = [...ist.raeume.values()].some(r => r.fehlend_w > toleranzW);
    return {
        format: 'eaf.dbr.netzbefund/1', name: n.name, art: n.art, offen,
        sperre, fehlbetrag, hinweise, betrieb: ausgabe(ist), auslegung: ausgabe(soll),
        probe_ohne_rtl: rtlProbe(eingabe, n, offen),
    };
}
