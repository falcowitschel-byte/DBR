// Erst die Massenbilanz, dann der Vorlauf bis zu den Heizflächen,
// danach der gemischte Rücklauf. Die Höhe wird auf jedem Teilweg einmal erfasst.
import {kvBedarf, summe, teilstueck, wasser} from './physik.mjs';
import {heizkreis} from './kreis.mjs';
import {pumpendruck} from './druck.mjs';

function verteilung(netz, m) {
    const mengen = new Map(m);
    for (const a of netz.rueckweg) {
        mengen.set(a.id, summe([...a.kinder, ...a.kreise].map(b => mengen.get(b.id))));
    }
    return mengen;
}

function vorlauf(netz, mengen) {
    const hin = new Map();
    const temperaturen = new Map([[netz.folge[0].id, netz.vorlauf_c]]);
    for (const a of netz.folge.slice(1)) {
        const t = teilstueck(a.hin, mengen.get(a.id), temperaturen.get(a.von), netz.cp_wh_kgk, a.hoehe_m);
        temperaturen.set(a.id, t.aus_c);
        hin.set(a.id, {...t, name: 'Vorlauf'});
    }
    return {hin, temperaturen};
}

function ruecklauf(netz, mengen, hin, kreise) {
    const aus = new Map();
    const abschnitte = new Map();
    for (const k of kreise.values()) aus.set(k.id, k.aus_c);
    const gemischt = (a, stillstand) => {
        const m = mengen.get(a.id);
        const misch = summe([...a.kinder, ...a.kreise].map(b => mengen.get(b.id) * aus.get(b.id)));
        return m > 0 ? misch / m : stillstand;
    };
    // Der Netzanfang steht im Rückweg an letzter Stelle und hat selbst kein Rohr.
    for (const a of netz.rueckweg.slice(0, -1)) {
        const m = mengen.get(a.id);
        const v = hin.get(a.id);
        const r = teilstueck(a.zurueck, m, gemischt(a, v.aus_c), netz.cp_wh_kgk, -a.hoehe_m);
        aus.set(a.id, r.aus_c);
        abschnitte.set(a.id, {
            id: a.id, kg_h: m, hin: v, zurueck: {...r, name: 'Rücklauf'},
            reibung_pa: v.reibung_pa + r.reibung_pa, auftrieb_pa: v.auftrieb_pa + r.auftrieb_pa,
            rohrabgabe_w: v.abgabe_w + r.abgabe_w,
        });
    }
    return {abschnitte, tr: gemischt(netz.folge[0], netz.vorlauf_c)};
}

function druckweg(k, z, abschnitte, druck) {
    const pfad = [...k.pfad.map(id => abschnitte.get(id)), z];
    const reibung = summe(pfad.map(p => p.reibung_pa));
    const auftrieb = summe(pfad.map(p => p.auftrieb_pa));
    const erforderlich = reibung - auftrieb;
    const reserve = druck === null ? null : druck - erforderlich;
    const gedrosselt = z.deckel_kg_h !== null && Math.abs(z.kg_h - z.deckel_kg_h) <= 1e-6 * Math.max(1, z.kg_h);
    const eng = pfad.reduce((a, b) => a.reibung_pa > b.reibung_pa ? a : b, pfad[0]);
    // Die verfügbare Druckreserve darf rechnerisch nur ein einziges Mal
    // zugeordnet werden. Bei begrenztem Rücklauf übernimmt sie das RTL.
    const rtlRegelt = k.nur_rtl || (gedrosselt && z.regelung === 'RTL');
    const drossel = reserve === null ? null : Math.max(0, reserve);
    const [amVentil, amRtl] = rtlRegelt ? [0, drossel] : [drossel, 0];
    const ventil = reserve === null || k.nur_rtl ? null : z.ventil_offen_pa + amVentil;
    const rtl = k.rtl && reserve !== null ? z.rtl_offen_pa + amRtl : null;
    const kv = reserve !== null && reserve >= -0.02 ? kvBedarf(z.kg_h, wasser(z.ein_c).rho, ventil) : null;
    return {
        pfad: pfad.map(p => p.id), reibung_pa: reibung, auftrieb_pa: auftrieb, bedarf_pa: erforderlich,
        reserve_pa: reserve, gedrosselt, groesster_verlust: eng.id, groesster_verlust_pa: eng.reibung_pa,
        ventil_gesamt_pa: ventil, kv_aequivalent: kv, rtl_gesamt_pa: rtl,
        rtl_kv_aequivalent: rtl !== null && reserve >= -0.02 ? kvBedarf(z.kg_h, wasser(z.aus_c).rho, rtl) : null,
        drossel_pa: drossel, drossel_ort: rtlRegelt ? 'RTL' : 'Abgleichventil',
    };
}

function raumbilanzen(netz, kreise, abschnitte) {
    const ergebnis = new Map();
    for (const r of netz.raeume.values()) {
        ergebnis.set(r.id, {
            id: r.id, last_w: r.last_w, temperatur_c: r.temperatur_c, rest_ids: r.rest, rest_plan_w: r.rest_w,
            heizflaechen_w: 0, restheizkoerper_w: 0, rohr_w: 0,
        });
    }
    const kredit = teil => {
        if (teil.in_raum) ergebnis.get(teil.in_raum).rohr_w += teil.abgabe_w;
    };
    for (const a of abschnitte.values()) {
        kredit(a.hin);
        kredit(a.zurueck);
    }
    for (const k of kreise.values()) {
        k.teile.forEach(kredit);
        for (const h of k.koerper) {
            const r = ergebnis.get(h.raum);
            r.heizflaechen_w += h.nutz_w;
            if (r.rest_ids.includes(h.id)) r.restheizkoerper_w += h.nutz_w;
        }
    }
    for (const r of ergebnis.values()) {
        r.gedeckt_w = r.heizflaechen_w + r.rohr_w;
        r.fehlend_w = Math.max(0, r.last_w - r.gedeckt_w);
        r.ueber_w = Math.max(0, r.gedeckt_w - r.last_w);
        if (r.rest_ids.length) r.rest_soll_w = Math.max(0, r.last_w - r.gedeckt_w + r.restheizkoerper_w);
    }
    return ergebnis;
}

export function auswerten(netz, m, rest, offen) {
    const mengen = verteilung(netz, m);
    const {hin, temperaturen} = vorlauf(netz, mengen);
    const kreise = new Map();
    for (const k of netz.kreise) {
        kreise.set(k.id, heizkreis(k, temperaturen.get(k.von), m.get(k.id), netz, rest, offen));
    }
    const {abschnitte, tr} = ruecklauf(netz, mengen, hin, kreise);
    const raeume = raumbilanzen(netz, kreise, abschnitte);
    const masse = mengen.get(netz.folge[0].id);
    const liter = 1000 * masse / wasser(netz.vorlauf_c).rho;
    const dp = pumpendruck(netz.pumpe, liter);
    let minimum = 0;
    for (const k of netz.kreise) {
        const z = kreise.get(k.id);
        z.weg = druckweg(k, z, abschnitte, dp);
        if (z.kg_h > 0) minimum = Math.max(minimum, z.weg.bedarf_pa);
    }
    const heiz = summe([...kreise.values()].map(k => k.nutz_w));
    const zusatz = summe([...kreise.values()].map(k => k.zusatz_w));
    const rohr = summe([...abschnitte.values(), ...kreise.values()].map(a => a.rohrabgabe_w));
    const waerme = masse * netz.cp_wh_kgk * (netz.vorlauf_c - tr);
    const gesamt = {
        kg_h: masse, l_h: liter, vorlauf_c: netz.vorlauf_c, ruecklauf_c: masse > 0 ? tr : null,
        pumpe_pa: dp, druckbedarf_pa: minimum, waerme_w: waerme, heizflaechen_w: heiz, zusatz_w: zusatz,
        rohr_w: rohr, davon_im_raum_w: summe([...raeume.values()].map(r => r.rohr_w)),
        fehlend_w: summe([...raeume.values()].map(r => r.fehlend_w)),
        bilanzfehler_w: waerme - heiz - zusatz - rohr,
        bilanzfehler_kg_h: masse - summe([...m.values()]),
    };
    return {abschnitte, kreise, raeume, gesamt};
}
