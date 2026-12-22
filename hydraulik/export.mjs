// Das Tabellenformat trennt Zahlen von Text. Dezimalkomma für deutsche Tabellenprogramme.
function zelle(v) {
    if (v==null) return '';
    if (typeof v==='number') {
        if (!Number.isFinite(v)) throw new RangeError('Ungültiger Zahlenwert im Export.');
        return String(v).replace('.',',');
    }
    const sicher=String(v).replace(/\p{Cc}/gu,' ').replace(/^[\s\p{Cf}]*[=+@\-＝＋＠－]/u,"'$&");
    return '"'+sicher.replaceAll('"','""')+'"';
}

export function csv(zeilen) {
    return '\uFEFF'+zeilen.map(z=>z.map(zelle).join(';')).join('\r\n')+'\r\n';
}

function pruefstatus(a) {
    if (a.fehler) return 'Unberechenbar';
    if (a.sperre) return 'Grenze';
    return a.offen?'Prüfen':'Gedeckt';
}

export function tabellen(z,varianten) {
    const b=z.betrieb;
    const koerper=b.kreise.flatMap(k=>k.koerper.map(h=>[k,h]));
    const rohre=[...b.abschnitte.flatMap(a=>[[a.id,a.hin],[a.id,a.zurueck]]),
        ...b.kreise.flatMap(k=>k.teile.map(t=>[k.id,t]))];
    const tab={
        Raeume:[['Raum','Heizlast W','Nutzwärme W','Rohrwärme W','Fehlend W','Überschuss W'],
            ...b.raeume.map(r=>[r.id,r.last_w,r.gedeckt_w,r.rohr_w,r.fehlend_w,r.ueber_w])],
        Heizflaechen:[['Kreis','Heizfläche','Raum','Art','Ziel W','Nutzwärme W','Eintritt °C','Rücklauf °C',
                'Massenstrom kg/h','Volumenstrom l/h','Bypass kg/h','Mischtemperatur °C','Oberfläche Mittel °C','Grenze W'],
            ...koerper.map(([k,h])=>[k.id,h.id,h.raum,h.art,h.ziel_w,h.nutz_w,h.kg_h?h.ein_c:null,
                h.kg_h?h.aus_c:null,h.kg_h,h.l_h,h.bypass_kg_h,k.kg_h?h.misch_c:null,h.oberflaeche_mittel_c,h.grenze_w])],
        Heizkreise:[['Kreis','Art','Betrieb kg/h','Soll kg/h','Sollbedarf Pa','Druckquelle Pa','Betriebsbedarf Pa',
                'Auftrieb Pa','Reserve Pa','Ventil Pa','RTL Pa','RTL-Grenzstrom kg/h','Zusatzwärme W'],
            ...b.kreise.map(k=>{
                const a=z.auslegung?.kreise.find(t=>t.id===k.id);
                return [k.id,k.art,k.kg_h,a?.kg_h,a?.weg.bedarf_pa,b.gesamt.pumpe_pa,k.weg.bedarf_pa,
                    k.weg.auftrieb_pa,k.weg.reserve_pa,k.weg.ventil_gesamt_pa,k.weg.rtl_gesamt_pa,k.rtl_kg_h,k.zusatz_w];
            })],
        Rohre:[['Weg','Teilstück','Länge m','Innen mm','Massenstrom kg/h','Geschwindigkeit m/s','Re','Pa/m',
                'Druckverlust Pa','Eintritt °C','Austritt °C','Rohrwärme W','U W/(m K)','Umgebung °C','Angerechnet in','Richtung m','Auftrieb Pa'],
            ...rohre.map(([id,r])=>[id,r.name,r.laenge_m,r.di_mm,r.kg_h,r.v_m_s,r.re,r.pa_m,r.reibung_pa,
                r.kg_h?r.ein_c:null,r.kg_h?r.aus_c:null,r.abgabe_w,r.u_w_mk,r.umgebung_c,r.in_raum,r.hoehe_m,r.auftrieb_pa])],
        Hinweise:[['Prüfstufe','Kennung','Ort','Befund'],...z.hinweise.map(h=>[h.stufe,h.code,h.ort,h.text])],
    };
    if (z.probe_ohne_rtl?.raeume) tab.OhneRTL=[['Raum','Heizlast W','Nutzwärme W','Fehlend W','Geschlossene RTL-Kreise'],
        ...z.probe_ohne_rtl.raeume.map(r=>[r.id,r.last_w,r.gedeckt_w,r.fehlend_w,z.probe_ohne_rtl.zu.join(', ')])];
    if (varianten) tab.Varianten=[[varianten.weg,'Raum','Last W','Nutzwärme W','Fehlend W','Gesamt fehlend W',
        'Massenstrom Quelle kg/h','Sollbedarf Pa','Ringstrom kg/h','Ringrücklauf °C','Prüfstatus','Hinweise'],
        ...varianten.daten.map(a=>[a.wert,a.raum,a.last_w,a.nutz_w,a.fehlend_w,a.gesamt_fehlend_w,a.quelle_kg_h,
            a.bedarf_pa,a.ring_kg_h,a.ring_rl_c,pruefstatus(a),
            a.fehler??a.hinweise.map(h=>h.ort+' · '+h.text).join(' / ')])];
    return tab;
}
