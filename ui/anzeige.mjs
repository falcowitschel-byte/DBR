import {el,knopf,zwischen,info,block,h2,h3,fakten,tabelle,auswahl,fett,mehr,typ,schalter,symbol,
    deutsch,w,c,kg,liter,kpa,mass,notiz} from './dom.mjs';
import {anteile,ringgrafik} from './grafik.mjs';

export const koerper=z=>z.betrieb.kreise.flatMap(k=>k.koerper);
const prozent=r=>r.last_w>0?mass(100*r.gedeckt_w/r.last_w,'%',1):'ohne Last';
const tr=k=>k.kg_h?c(k.aus_c):'Stillstand';
const tv=k=>k.kg_h?c(k.ein_c):'Stillstand';
const kv=v=>mass(v,'m³/h',4);
const ist=(s)=>s.z.betrieb;
const soll=(z,k)=>z.auslegung?.kreise.find(a=>a.id===k.id);
const zustand=h=>['sperre','abweichung','pruefen','hinweis'].indexOf(h.stufe);

export function status(z) {
    if (z.sperre) return ['sperre','Einsatzgrenze überschritten'];
    if (z.fehlbetrag) return ['abweichung',w(z.betrieb.gesamt.fehlend_w)+' fehlen'];
    if (z.hinweise.some(h=>h.stufe!=='hinweis')) return ['pruefen','Last gedeckt, Prüfung offen'];
    return ['ok','Last rechnerisch gedeckt'];
}

export function ergebniskopf(s) {
    const z=s.z;
    const auswahlmodus=el('div','umschalten',
        schalter('Abgeglichen',!s.offen,()=>s.betriebsweise(false)),
        schalter('Offen',s.offen,()=>s.betriebsweise(true)));
    const kopf=zwischen(h2('Versorgung'),auswahlmodus);
    if (!z) return kopf;
    const [klasse,text]=status(z);
    const g=ist(s).gesamt;
    const anzahl=ist(s).raeume.length;
    return block(kopf,zwischen(el('strong','status '+klasse,symbol(klasse==='ok'?'ok':'warnung'),text),
        el('span','info',anzahl+(anzahl===1?' Raum':' Räume')+' · '+ist(s).kreise.length+(ist(s).kreise.length===1?' Kreis':' Kreise'))),
        el('dl','kennzahlen',
            ...[['Vorlauf',c(g.vorlauf_c)],['Rücklauf',c(g.ruecklauf_c)],['Massenstrom',kg(g.kg_h)],['Differenzdruck',kpa(g.pumpe_pa)]]
                .map(([k,v])=>el('div','',el('dt','',k),el('dd','',v)))));
}

function aufgabe(a) {
    const klasse={sperre:'Grenze',abweichung:'Abweichung',pruefen:'Prüfen',hinweis:'Hinweis'}[a.stufe];
    return el('li','',el('div','status '+a.stufe,symbol(a.stufe==='hinweis'?'info':'warnung'),klasse),
        el('div','',fett(a.ort+' · '),a.text));
}

export function hinweise(z,alle=false) {
    const h=z.hinweise.toSorted((a,b)=>zustand(a)-zustand(b));
    if (!h.length) return info('Keine Abweichung im geprüften Modell. Eingabedaten und Einstellbarkeit vor Ort prüfen.');
    const eintraege=liste=>el('ul','befunde',liste.map(aufgabe));
    if (alle || h.length<=5) return eintraege(h);
    return block(eintraege(h.slice(0,4)),mehr((h.length-4)+' weitere Befunde',eintraege(h.slice(4))));
}

function erlaeuterung(s,r,h) {
    const k=ist(s).kreise.find(a=>a.id===h.id || a.koerper.some(b=>b.id===h.id));
    const a=soll(s.z,k);
    if (k.rtl_kg_h!=null && k.weg.gedrosselt && k.regelung==='RTL' && r.rest_ids.length) {
        return el('p','erlaeuterung','Der RTL-Kreis liefert ',fett(w(k.nutz_w)),r.rest_ids.length===1?'. Der Heizkörper übernimmt ':'. Die Heizkörper übernehmen ',
            fett(w(r.restheizkoerper_w)),'. Zusätzlich gibt der Boden '+w(k.zusatz_w)+' nach unten ab.');
    }
    if (h.ziel_w-h.nutz_w<=.01) return null;
    if (h.grenze_w!=null && h.grenze_w<=h.ziel_w) {
        return el('p','erlaeuterung','Bei '+tv(h)+' am Eintritt liegt die thermische Grenze bei ',fett(w(h.grenze_w)),
            '. '+w(h.ziel_w)+' erfordern mehr Heizfläche oder eine höhere Eintrittstemperatur.');
    }
    return el('p','erlaeuterung',fett(kg(h.kg_h)),' erreichen den Verbraucher. ',
        a && k.art!=='einrohr'?'Bei gleichzeitiger Sollversorgung wären '+kg(a.kg_h)+' nötig. ':'',
        'Der größte Druckverlust entsteht bei „'+k.weg.groesster_verlust+'“.');
}

function raumname(r,i,s) {
    if (!s) return r.id;
    return knopf(r.id,()=>s.ausgabeRaum(i),s.raum===r.id?'textknopf gewaehlt':'textknopf');
}

function raumtabelle(z,s=null) {
    return tabelle('Raumbilanz',['Raum','Heizlast','Nutzwärme','Deckung','Fehlend'],
        z.betrieb.raeume.map((r,i)=>[
            raumname(r,i,s),w(r.last_w),w(r.gedeckt_w),prozent(r),el('span',r.fehlend_w>.01?'abweichung':'',w(r.fehlend_w))]));
}

function geraetewerte(ger,s=null) {
    return tabelle('Betrieb der Heizflächen',['Heizfläche','Eintritt','Rücklauf','Strom','Nutzwärme'],
        ger.map(h=>[s?knopf(h.id,()=>s.ausgabeKreis(h.id),'textknopf'):h.id,tv(h),tr(h),kg(h.kg_h),w(h.nutz_w)]));
}

function rtlProbe(z,id=null) {
    const p=z.probe_ohne_rtl;
    if (!p) return null;
    if (p.fehler) return notiz('Gegenprobe mit geschlossenen RTL-Kreisen offen. '+p.fehler);
    const liste=id?p.raeume.filter(v=>v.id===id):p.raeume;
    if (!liste.length) return null;
    const werte=liste.map(r=>el('p','',fett(r.id+' · '),
        'Bei geschlossenem RTL kommen '+w(r.gedeckt_w)+' von '+w(r.last_w)+' an. ',
        r.fehlend_w>.01?el('strong','abweichung','Es fehlen '+w(r.fehlend_w)+'.'):'Die Raumlast ist rechnerisch gedeckt.'));
    const beschreibung=info('Vergleich mit geschlossenen Bodenkreisen und unveränderter Druckquelle. Geschlossen sind '+
        p.zu.join(', ')+'. Alle verbleibenden Verbraucher wurden neu gerechnet.');
    const inhalt=block(beschreibung,geraetewerte(p.heizkoerper.filter(h=>!id||id===h.raum)),
        ...p.hinweise.filter(h=>h.stufe!=='hinweis').map(h=>info(h.ort+' · '+h.text)));
    if (!id) return block(h3('Gegenprobe mit geschlossenen RTL-Kreisen'),...werte,inhalt);
    return block(...werte,mehr('Wie die Gegenprobe ohne RTL-Wärme ausfällt',inhalt));
}

export function raeume(s) {
    const z=s.z;
    const r=ist(s).raeume.find(x=>s.raum===x.id);
    const ger=koerper(z).filter(h=>h.raum===r.id);
    const wichtig=ger.find(h=>h.ziel_w-h.nutz_w>.01)??ger.find(h=>h.art==='boden')??ger[0];
    const wahl=auswahl('Raum prüfen',r.id,ist(s).raeume.map(x=>x.id),v=>s.ausgabeRaum(s.e.raeume.findIndex(x=>x.id===v)));
    return block(el('div','raumkopf',wahl,el('div','leistung',
        el('strong',r.fehlend_w>.01?'abweichung':'',w(r.gedeckt_w)),el('span','',' von '+w(r.last_w)))),
        anteile(r,ger),erlaeuterung(s,r,wichtig),
        rtlProbe(z,r.id),geraetewerte(ger,s),h3('Prüfhinweise'),hinweise(z),raumtabelle(z,s));
}

function kreisAuswahl(s) {
    const index=Math.max(0,Math.min(s.kreisIndex,ist(s).kreise.length-1));
    const k=ist(s).kreise[index];
    const wahl=auswahl('Heizkreis oder Verbraucher',index,ist(s).kreise.map((a,i)=>[i,a.id]),
        v=>{s.kreisIndex=Number(v);s.zeichnen();});
    const bearbeiten=knopf('Kreis bearbeiten',()=>s.wechsel('kreis',index),'textknopf','links');
    return [k,s.e.kreise[index],zwischen(wahl,bearbeiten)];
}

function stromtabelle(z,k) {
    const a=soll(z,k);
    return tabelle('Massenstrom und Druckbedarf',['Zustand','Eintritt','Strom','Druckweg'],[
        ['Soll im Netz',a?tv(a):'offen',kg(a?.kg_h),kpa(a?.weg.bedarf_pa)],
        ['Betrieb',tv(k),kg(k.kg_h),kpa(k.weg.bedarf_pa)],
    ]);
}

function rohrtabelle(zeilen,s=null) {
    return tabelle('Teilstücke im Betrieb',['Abschnitt','m / innen mm','kg/h','m/s','Pa/m','Verlust'],
        zeilen.map(([name,t,i])=>[
            s && i!=null?knopf(name,()=>s.wechsel('leitung',i),'textknopf'):name,
            deutsch(t.laenge_m,2)+' / '+deutsch(t.di_mm,2),deutsch(t.kg_h),deutsch(t.v_m_s,3),
            deutsch(t.pa_m),kpa(t.reibung_pa)]));
}

function druckwerte(k,z) {
    const p=k.weg;
    return fakten([['Verfügbar',kpa(z.betrieb.gesamt.pumpe_pa)],['Verlust am Weg',kpa(p.reibung_pa)],
        ['Auftrieb',kpa(p.auftrieb_pa)],['Reserve für Drosselung',kpa(p.reserve_pa)],
        ['Ventildruck',kpa(p.ventil_gesamt_pa)],['Rechnerischer kv',kv(p.kv_aequivalent)]]);
}

function tiefen(zeilen) {
    return tabelle('Wärme und Strömung',['Teilstück','Eintritt','Austritt','W/(m·K)','Rohrwärme','Strömung'],
        zeilen.map(([name,t])=>[name,tv(t),tr(t),deutsch(t.u_w_mk,3),w(t.abgabe_w),t.bereich+' · Re '+deutsch(t.re,0)]));
}

export function netz(s) {
    const [k,,wahl]=kreisAuswahl(s);
    const a=soll(s.z,k);
    const wege=k.weg.pfad.slice(0,-1).map(id=>ist(s).abschnitte.find(b=>b.id===id));
    const strecke=(b,r)=>[b.id+' · '+b[r].name,b[r],s.e.abschnitte.findIndex(t=>t.id===b.id)];
    const zeilen=[...wege.map(b=>strecke(b,'hin')),...k.teile.map(t=>[t.name,t]),
        ...wege.toReversed().map(b=>strecke(b,'zurueck'))];
    const kritisch=a?.weg.reserve_pa<-.02?notiz('Im Sollpunkt fehlen '+kpa(-a.weg.reserve_pa)+
        ' auf diesem Weg. Das ist keine Empfehlung, die Pumpe so weit anzuheben.','abweichung'):null;
    const g=ist(s).gesamt;
    return block(wahl,stromtabelle(s.z,k),kritisch,
        info('Der Sollpunkt gilt für alle Lastanteile bei freier Druckwahl. Der Betrieb berücksichtigt Ventile, RTL und Pumpenkennlinie.'),
        zeilen.length?rohrtabelle(zeilen,s):info('Dieser Verbraucher ist direkt an die Druckquelle angeschlossen.'),
        druckwerte(k,s.z),info('Der rechnerische kv ist ein Vergleichswert am Abgleichventil. Der RTL-Kreis weist seine eigene Drosselung aus.'),
        zeilen.length?mehr('Strömung und Rohrwärme',tiefen(zeilen)):null,
        h3('Bilanz der Anlage'),fakten([['Quelle',w(g.waerme_w)],['Nutzwärme der Heizflächen',w(g.heizflaechen_w)],
            ['Zusatzwärme',w(g.zusatz_w)],['Rohrwärme',w(g.rohr_w)],['Davon im Raum',w(g.davon_im_raum_w)],
            ['Volumenstrom',liter(g.l_h)]]),info('Größter Rechenrest '+mass(ist(s).restfehler_pa,'Pa',5)+
                '. Die Wärmebilanz schließt auf '+mass(Math.abs(g.bilanzfehler_w),'W',5)+'.'));
}

function ventilDaten(k,e) {
    const v=e.thermostat;
    if (!v) return null;
    return block(h3('Thermostatventil'),info(v.bezeichnung+' · '+v.id),
        fakten([['Voreinstellung',v.stufe],['Regeldifferenz',mass(v.xp_k,'K')],['kv im Rechenfall',kv(k.ventil_bezug_kv)],
            ['Ventildruck',kpa(k.weg.ventil_gesamt_pa)],['Geräuschgrenze',kpa(v.geraeusch_pa)],['Zulässig',kpa(v.max_pa)]]),
        info('Im abgeglichenen Fall gilt der kv-Wert bei angegebener Regeldifferenz als Obergrenze. Im offenen Fall gilt der kvs-Wert dieser Stufe bei vollem Hub.'));
}

function heizkoerperwerte(h) {
    const werte=[];
    if (h.transportgrenze_w!=null) werte.push(['Transportgrenze bei Iststrom',w(h.transportgrenze_w)],
        ['Nötiger Eintritt bei Iststrom',c(h.vl_noetig_c)],['Nötige Bezugsleistung bei gleichem n',h.norm_noetig_w==null?'nicht erreichbar':w(h.norm_noetig_w)]);
    if (h.anteil!=null) werte.push(['Bypass',kg(h.bypass_kg_h)],['Nach Mischung',c(h.misch_c)],
        ['Anteil maximal',mass(100*h.anteil_max,'%')],['Anteil im Betrieb',mass(100*h.anteil,'%')],
        ['Station · Reibung',kpa(h.station_pa)]);
    if (h.zweigventil_pa!=null) werte.push(['Vor dem Abzweig',c(h.ring_ein_c)],['Auftrieb',kpa(h.station_auftrieb_pa)],
        ['Ventil im Heizkörperzweig',kpa(h.zweigventil_pa)],['Wirksamer Ventil-kv',kv(h.zweigventil_kv)],
        ['Druckdifferenz der Wege',mass(h.druckdifferenz_zweige_pa,'Pa',4)]);
    return werte;
}

function flaechenwerte(h) {
    const werte=[['Flächenleistung',mass(h.spezifisch_w_m2,'W/m²')],['Grenze',mass(h.grenze_w_m2,'W/m²')],
        ['Mittlere Oberfläche',c(h.oberflaeche_mittel_c)],['Obere Abschätzung',c(h.oberflaeche_oben_c)]];
    if (h.umrechnung) werte.push(['Kennwert KH',mass(h.umrechnung.kh_w_m2k,'W/(m²·K)',3)],
        ['Zusätzlicher Widerstand',mass(h.umrechnung.delta_r_m2k_w,'m²K/W',4)],
        ['Normwert bei 10 K',mass(h.umrechnung.norm_w_m2,'W/m²')]);
    const a=h.aufbaurechnung;
    if (a) werte.push(['Kennwert KH',mass(a.kh_w_m2k,'W/(m²·K)',3)],
        ['Grenzübertemperatur',mass(a.dt_grenz_k,'K',2)],
        ['Widerstand oben',mass(a.ro_m2k_w,'m²K/W',4)],['Widerstand unten',mass(a.ru_m2k_w,'m²K/W',4)]);
    return werte;
}

function koerperdaten(h) {
    const werte=[['Leistungsziel',w(h.ziel_w)],['Nutzwärme',w(h.nutz_w)],['Massenstrom',kg(h.kg_h)],
        ['Volumenstrom am Eintritt',liter(h.l_h)],['Eintritt',tv(h)],['Rücklauf',tr(h)]];
    if (h.grenze_w!=null) werte.push(['Grenze bei festem Eintritt',w(h.grenze_w)],['Sollstrom bei diesem Eintritt',kg(h.soll_kg_h)]);
    werte.push(...(h.art==='heizkoerper'?heizkoerperwerte(h):flaechenwerte(h)));
    const m=h.mindeststrom;
    if (m) werte.push(['VDI-Mindeststrom',kg(m.min_kg_h)],['Bei festem Systemrücklauf',kg(m.system_kg_h)],
        ['VDI-Vergleich',m.vergleich],['Betrieb / Norm',mass(m.betrieb_prozent,'%')]);
    return fakten(werte);
}

export function rtlDaten(k,e) {
    return block(h3('Rücklauftemperaturbegrenzer'),fakten([['RTL-Sollwert',c(e.rtl.soll_c)],['Rücklauf',tr(k)],
        ['Bei Sollwert und Zielanteil',kg(k.rtl_ziel_kg_h)],['Grenze aus der Kennlinie',kg(k.rtl_kg_h)],
        ['Druck am RTL',kpa(k.weg.rtl_gesamt_pa)],['Rechnerischer RTL-kv',kv(k.weg.rtl_kv_aequivalent)]]),
        info(e.rtl.beleg),info('Der Sollwert begrenzt den Rücklauf nach oben. Der Druck, die Last oder die Heizfläche können schon vorher begrenzen.'));
}

export function ringtabelle(k) {
    return tabelle('Aufteilung im Ring',['Station','Heizkörper','Bypass','Eintritt','Mischung'],
        k.koerper.map(h=>[h.id,kg(h.kg_h),kg(h.bypass_kg_h),tv(h),k.kg_h?c(h.misch_c):'Stillstand']));
}

function ringdaten(k) {
    return block(k.kg_h?ringgrafik(k):null,ringtabelle(k),
        info('Der Bypass mischt sich nach jeder Station mit dem Heizkörperrücklauf. Die Teilströme werden nicht zum Ringstrom addiert.'));
}

export function geraete(s) {
    const [k,e,wahl]=kreisAuswahl(s);
    const zeilen=k.koerper.map(h=>k.koerper.length===1?koerperdaten(h):mehr(h.id,koerperdaten(h)));
    return block(wahl,h3(typ(e)+' · '+e.id),stromtabelle(s.z,k),
        k.art==='einrohr'?ringdaten(k):null,
        ...zeilen,ventilDaten(k,e),e.rtl?rtlDaten(k,e):null,info(e.beleg),
        e.grenzbeleg?info(e.grenzbeleg):null,e.umrechnung?info(e.umrechnung.beleg):null,
        h3('Prüfhinweise'),hinweise(s.z));
}

export function druckansicht(s) {
    const z=s.z;
    const g=z.betrieb.gesamt;
    const teile=[...z.betrieb.abschnitte.flatMap(a=>[[a.id+' · hin',a.hin],[a.id+' · zurück',a.zurueck]]),
        ...z.betrieb.kreise.flatMap(k=>k.teile.map(t=>[k.id+' · '+t.name,t]))];
    return block(h2(s.e.name),info((z.art==='beispiel'?'Rechenbeispiel':'Projekteingabe')+' · '+(z.offen?'Geöffnet':'Abgeglichen')+
        ' · '+new Date().toLocaleDateString('de-DE')),
        fett(status(z)[1]),info('Stationäre Gegenrechnung. Keine Freigabe zur Montage, Pumpen- oder Ventileinstellung.'),
        fakten([['Vorlauf',c(g.vorlauf_c)],['Rücklauf',c(g.ruecklauf_c)],['Massenstrom',kg(g.kg_h)],['Pumpendruck',kpa(g.pumpe_pa)]]),
        raumtabelle(z),rtlProbe(z),hinweise(z,true),geraetewerte(koerper(z)),teile.length?rohrtabelle(teile):null,
        ...z.betrieb.kreise.map((k,i)=>block(h3(k.id),stromtabelle(z,k),druckwerte(k,z),
            k.art==='einrohr'?ringtabelle(k):null,ventilDaten(k,s.e.kreise[i]),s.e.kreise[i].rtl?rtlDaten(k,s.e.kreise[i]):null,info(s.e.kreise[i].beleg))),
        h3('Nachweise'),info(s.e.pumpe.beleg),...s.e.raeume.map(r=>info(r.id+' · '+r.beleg)),
        ...s.e.abschnitte.map(a=>info(a.id+' · '+a.beleg)),
        info('Vorausgesetzt sind die eingegebenen Lasten, Rohrmaße und Kennlinien. Die vollständigen Ein- und Ausgabedaten gehören zum Bericht.'));
}
