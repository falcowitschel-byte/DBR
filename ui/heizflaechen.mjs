import {auswahl,knopf,zwischen,info,paar,mehr,block,zeile,h3,typ,deutsch} from './dom.mjs';
import {ventilwahl,gekennzeichnet} from './ventile.mjs';
import {felder,position} from './felder.mjs';
import {FJVR,FUEHLER} from '../hydraulik/rtl.mjs';
import {BELAEGE} from '../hydraulik/estrich.mjs';

function lastaufteilung(s,h,rest) {
    return auswahl('Lastaufteilung',rest?'rest':'fest',
        [['rest','Verbleibende Raumlast'],['fest','Fester Anteil in Watt']],v=>s.aendern(()=>{
            h.ziel_w=v==='rest'?'rest':null;
        }));
}

function zuordnung(s,h,restErlaubt) {
    const {liste,zahl}=felder(s);
    const rest=h.ziel_w==='rest';
    return block(liste(h,'raum','Versorgter Raum',s.e.raeume.map(r=>r.id)),
        restErlaubt?lastaufteilung(s,h,rest):null,
        rest?info('Die Heizkörper mit dieser Auswahl teilen sich die übrige Raumlast nach ihrer Bezugsleistung. Rohrwärme und andere Heizflächen werden vorher angerechnet.'):
            zahl(h,'ziel_w','Anteil an der Raumheizlast W'));
}

function panel(s,h,rest) {
    const {zahl}=felder(s);
    let quelle;
    if (h.katalog) {
        quelle=block(info(h.katalog.quelle+' · '+h.katalog.schluessel+' · '+h.katalog.hinweis),
            info(deutsch(h.norm_w,2)+' W bei 75/65/20 °C · n = '+deutsch(h.n,4)),
            knopf('Katalogbezug lösen',()=>s.aendern(()=>{delete h.katalog;})));
    } else {
        quelle=block(paar(zahl(h,'norm_w','Bezugsleistung W'),zahl(h,'n','Exponent n')),
            mehr('Bezugstemperaturen und Mindeststrom',
                paar(zahl(h.bezug_c,0,'Vorlauf °C'),zahl(h.bezug_c,1,'Rücklauf °C')),
                paar(zahl(h.bezug_c,2,'Raum °C'),zahl(h,'min_prozent','VDI-Mindestanteil %',true))));
    }
    return block(zuordnung(s,h,rest),quelle,
        zeile(knopf(s.katalog?'Artikel auswählen':'Katalog laden',()=>s.artikel(h),'','oeffnen')),
        zahl(h,'kv_hk_m3_h','Zusätzlicher Heizkörper-kv m³/h',true),
        info('Nur für Widerstände eintragen, die noch nicht im Ventil- oder Stationswert enthalten sind.'));
}

export function leeresRtl() {
    return {soll_c:null,umgebung_c:null,kv_m3_h:null,max_pa:null,beleg:''};
}

function rtl(s,k) {
    const {zahl,text,druck,liste}=felder(s);
    const r=k.rtl;
    const modus=auswahl('Rücklauftemperaturbegrenzer',r?.gehaeuse??(r?'eigen':'aus'),
        [['aus','Ohne RTL'],['eigen','Eigene Armatur'],...[...FJVR].map(([nr,[name]])=>[nr,name+' · '+nr])],
        v=>s.aendern(()=>{
            if (v==='aus') {
                delete k.rtl;
                if (k.nur_rtl) {
                    delete k.nur_rtl;
                    k.ventil_kv=null;
                }
                return;
            }
            k.rtl={...leeresRtl(),soll_c:r?.soll_c??null,umgebung_c:r?.umgebung_c??null};
            if (v!=='eigen') {
                const [name,kv]=FJVR.get(v);
                Object.assign(k.rtl,{gehaeuse:v,fuehler:r?.fuehler??'',kv_m3_h:kv,max_pa:100000,
                    beleg:'Danfoss '+name+' · '+v+' · AI088586403875de, S. 1–2'});
            }
        }));
    if (!r) return modus;
    return block(modus,
        r.gehaeuse?liste(r,'fuehler','Fühler',[['','Fühler wählen'],...[...FUEHLER].map(([id,t])=>
            [id,id+' · 10 bis '+t+' °C'])]):null,
        paar(zahl(r,'soll_c','RTL-Sollwert °C'),zahl(r,'umgebung_c','Fühlerumgebung °C')),
        r.gehaeuse?info('Kvs '+deutsch(r.kv_m3_h,2)+' m³/h · zulässig 100 kPa'):
            paar(zahl(r,'kv_m3_h','Offener RTL-kv m³/h'),druck(r,'max_pa','Grenzdruck kPa')),
        text(r,'beleg','Armatur und Beleg'),
        info('Der Begrenzer drosselt nach der Rücklauftemperatur. Der Vorlauf kann deutlich heißer sein.'));
}

export function setzeKennlinie(k,art) {
    for (const f of ['kennfeld','aufbau','umrechnung','zusatz_prozent','n','q_ref_w_m2','dt_ref_k','oberflaeche']) delete k[f];
    if (art==='aufbau') {
        k.aufbau={typ:'A-CT45-16x2',rohr:'PE-X',abstand_mm:null,belag_m2k_w:null,max_c:null,unten_c:null,
            r_daemmung:null,r_decke:null,r_putz:null,beleg:''};
        delete k.q_grenz_w_m2;
        return;
    }
    k.zusatz_prozent=null;
    k.q_grenz_w_m2??=null;
    if (art==='umrechnung') k.umrechnung={kh_null:null,kh_015:null,belag_m2k_w:null,einbau:'',beleg:''};
    else if (art==='tabelle') k.kennfeld={raum_c:null,vorlauf_c:null,punkte:[]};
    else Object.assign(k,{q_ref_w_m2:null,dt_ref_k:null,n:null});
}

function aufbau(s,k) {
    const {zahl,text,liste}=felder(s);
    const a=k.aufbau;
    const stufen=(feld,titel,werte)=>auswahl(titel,a[feld]??'',[['','Wählen'],...werte.map(v=>[v,deutsch(v,2)])],
        v=>s.aendern(()=>{a[feld]=v===''?null:Number(v);}));
    return block(info('Typ A mit unummanteltem Rohr 16 × 2 mm. Über dem Rohr liegen 45 mm Zementestrich.'),
        paar(liste(a,'rohr','Rohr',['PE-X','PE-RT']),stufen('abstand_mm','Abstand mm',[100,150,200])),
        paar(stufen('belag_m2k_w','Belag m²K/W',BELAEGE),zahl(a,'max_c','Oberfläche max. °C')),
        h3('Wärme nach unten'),info('Je Schicht den Widerstand in m²K/W angeben.'),
        paar(zahl(a,'r_daemmung','Dämmung'),zahl(a,'r_decke','Decke')),
        paar(zahl(a,'r_putz','Putz'),zahl(a,'unten_c','Raum darunter °C')),
        text(a,'beleg','Beleg zum Aufbau'));
}

function umrechnung(s,k) {
    const {zahl,liste,text}=felder(s);
    const a=k.umrechnung;
    return block(liste(a,'einbau','Einbausituation',[['','Bestätigen'],['eingebettet','Identischer Aufbau ohne offenen Luftspalt']]),
        info('Beide Kennlinien für denselben Aufbau als Bodenheizung nach DIN EN 1264-2 belegen. Rohrteilung und Überdeckung müssen übereinstimmen.'),
        paar(zahl(a,'kh_null','KH ohne Belag W/(m²·K)'),zahl(a,'kh_015','KH bei 0,15 W/(m²·K)')),
        zahl(a,'belag_m2k_w','Tatsächlicher Belag m²K/W'),text(a,'beleg','Beleg für die beiden Bodenkennlinien'),
        info('Für abgehängte Decken mit offenem Luftspalt eine eigene Produktkennlinie verwenden.'));
}

function leistungsansatz(k) {
    if (k.umrechnung) return 'umrechnung';
    if (k.aufbau) return 'aufbau';
    return k.kennfeld?'tabelle':'kurve';
}

function leistungsdaten(s,k) {
    const {zahl,tabelle}=felder(s);
    if (k.umrechnung) return umrechnung(s,k);
    if (k.kennfeld) {
        return block(paar(zahl(k.kennfeld,'raum_c','Raum °C'),zahl(k.kennfeld,'vorlauf_c','Eintritt °C')),
            tabelle(k.kennfeld,'punkte','Pro Zeile Rücklauf °C, W/m² und mittlere Oberfläche °C',3),
            info('Die Tabelle gilt nur bei festem Eintritt und passender Raumtemperatur.'));
    }
    return block(paar(zahl(k,'q_ref_w_m2','Leistung W/m²'),zahl(k,'dt_ref_k','Übertemperatur K')),zahl(k,'n','Exponent n'));
}

function leistung(s,k) {
    const {zahl}=felder(s);
    const auswahlwerte=[['kurve','Leistungskennlinie'],['tabelle','Produkttabelle']];
    if (k.art==='boden') auswahlwerte.push(['aufbau','Typ A · 45 mm Zementüberdeckung']);
    else auswahlwerte.push(['umrechnung','Umrechnung nach DIN EN 1264-5']);
    const modus=auswahl('Leistungsansatz',leistungsansatz(k),auswahlwerte,v=>s.aendern(()=>setzeKennlinie(k,v)));
    if (k.aufbau) return block(modus,aufbau(s,k));
    return block(modus,leistungsdaten(s,k),zahl(k,'zusatz_prozent','Zusatzwärme in % der Nutzleistung'));
}

function grenzen(s,k) {
    const {zahl,text}=felder(s);
    const o=k.oberflaeche;
    const wahl=auswahl('Örtliche Temperaturspitze',o?'beleg':'offen',
        [['offen','Beleg fehlt'],['beleg','Obergrenze belegt']],v=>s.aendern(()=>{
            if (v==='offen') delete k.oberflaeche;
            else k.oberflaeche={max_c:k.aufbau?.max_c??null,spitzenzuschlag_k:null,beleg:''};
        }));
    return block(h3('Aufbau und Grenzen'),
        paar(zahl(k,'vl_max_c','Vorlauf max. °C'),zahl(k,'q_grenz_w_m2',k.aufbau?'Engere Grenze W/m²':'Grenzleistung W/m²',!!k.aufbau)),
        zahl(k,'laenge_max_m','Aktive Länge max. m',true),text(k,'grenzbeleg','Beleg der Systemgrenzen'),wahl,
        o?paar(zahl(o,'max_c','Spitze max. °C'),zahl(o,'spitzenzuschlag_k','Über dem Mittel K')):null,
        o && k.art!=='boden' && !k.kennfeld?zahl(o,'alpha_w_m2k','Oberflächenkennwert W/(m²·K)'):null,
        o?text(o,'beleg','Beleg der Temperaturspitze'):null);
}

function flaechenKreis(s,k) {
    const {zahl,rohr}=felder(s);
    return block(zuordnung(s,k,false),k.art==='boden'?rtl(s,k):null,
        zahl(k,'aktiv_m2','Aktive Fläche m²'),leistung(s,k),
        mehr('Rohr in der Heizfläche',rohr(k.kreisrohr,'aktiv')),grenzen(s,k));
}

// Der Teilstrom folgt aus dem Druckausgleich beider Wege zwischen den T-Stücken.
function teilwege(s,h) {
    const {zahl,druck,rohr,text}=felder(s);
    const a=h.anschluss;
    return block(info('Der Teilstrom ergibt sich aus dem Druck in beiden Wegen. T-Stücke über Σ ζ erfassen.'),
        paar(zahl(a,'ventil_kv','Ventil am Heizkörper kv m³/h'),zahl(a,'hk_hoehe_m','Höhe im Heizkörper m')),
        druck(h,'station_max_pa','Grenzdruck des Ventils kPa',true),
        info('Höhen in Fließrichtung, aufwärts positiv. Zulauf, Heizkörper und Rückleitung ergeben zusammen die Höhe des Bypasses.'),
        mehr('Rohr zum Heizkörper',rohr(a.hin,'ring')),mehr('Rohr vom Heizkörper',rohr(a.zurueck,'ring')),
        mehr('Bypass',rohr(a.bypass,'ring')),text(a,'beleg','Quelle der Anschlussdaten'));
}

function stationsdaten(s,h) {
    const {zahl,druck}=felder(s);
    if (h.anschluss) return teilwege(s,h);
    if (h.armatur) return info(h.armatur+' · höchstens 35 % · 2,5 m³/h · 60 kPa');
    return block(paar(zahl(h,'anteil_max','Maximaler Anteil 0–1'),zahl(h,'station_kv','Station kv m³/h')),
        druck(h,'station_max_pa','Grenzdruck der Station kPa',true));
}

function station(s,k) {
    const {name,rohr,text}=felder(s);
    const j=s.pos.station=Math.max(0,Math.min(s.pos.station,k.stationen.length-1));
    const h=k.stationen[j];
    const ort=auswahl('Station in Fließrichtung',j,k.stationen.map((a,i)=>[i,(i+1)+' · '+a.id]),
        v=>s.wechsel('kreis',s.pos.kreis,Number(v)));
    const schieben=richtung=>s.aendern(()=>{
        const p=j+richtung;
        const ziel=k.stationen[p];
        const danach=ziel.danach;
        ziel.danach=h.danach;
        h.danach=danach;
        k.stationen[p]=h;
        k.stationen[j]=ziel;
        s.pos.station=p;
    });
    const modell=auswahl('Anschlussarmatur',h.anschluss?'rohre':h.armatur??'frei',
        [['frei','Eigene Daten'],['RA-KE','Danfoss RA-KE'],['RA-KEW','Danfoss RA-KEW'],['rohre','Bypass aus Rohrstücken']],
        v=>s.aendern(()=>{
            if (v==='rohre') {
                for (const f of ['armatur','anteil_max','station_kv','station_max_pa']) delete h[f];
                h.anschluss={hin:neuesRingrohr(),zurueck:neuesRingrohr(),bypass:neuesRingrohr(),
                    hk_hoehe_m:null,ventil_kv:null,beleg:''};
                return;
            }
            if (h.anschluss) {
                delete h.anschluss;
                Object.assign(h,{anteil_max:null,station_kv:null});
            }
            if (v==='frei') delete h.armatur;
            else Object.assign(h,{armatur:v,anteil_max:.35,station_kv:2.5,station_max_pa:60000});
        }));
    return block(h3('Heizkörper im Ring'),ort,
        zeile(j?knopf('Früher',()=>schieben(-1),'','nachoben'):null,
            j<k.stationen.length-1?knopf('Später',()=>schieben(1),'','nachunten'):null,
            knopf('Station',()=>s.neueStation(k),'','neu')),
        info('Beim Verschieben bleiben die Rohrstücke vor Ort.'),
        name(h,'Name der Station'),modell,
        stationsdaten(s,h),panel(s,h,false),text(h,'beleg','Quelle der Stationsdaten'),
        mehr('Rohr nach der Mischung',rohr(h.danach,'ring')),
        k.stationen.length>1?knopf('Station entfernen',()=>s.aendern(()=>k.stationen.splice(j,1)),'textknopf','entfernen'):null);
}

function neuesRingrohr() {
    return {di_mm:null,laenge_m:null,hoehe_m:null,rauheit_mm:null,zeta:null,u_w_mk:null,umgebung_c:null};
}

function ring(s,k) {
    const {zahl,rohr}=felder(s);
    return block(zahl(k,'ring_kg_h','Ringvorgabe kg/h',true),
        info('Ohne Vorgabe wird der Mindeststrom für die Stationslasten gesucht. Die Höhen müssen sich schließen.'),
        k.davor?mehr('Rohr vor der ersten Station',rohr(k.davor,'ring'),
            knopf('Anfangsrohr entfernen',()=>s.aendern(()=>{delete k.davor;}),'textknopf','entfernen')):
            knopf('Anfangsrohr ergänzen',()=>s.aendern(()=>{k.davor=neuesRingrohr();}),'','neu'),
        station(s,k));
}

function armaturenwahl(s,k) {
    return auswahl('Armaturen im Bodenkreis',k.nur_rtl?'rtl':'beide',
        [['beide','Abgleichventil und RTL'],['rtl','Ausschließlich RTL']],v=>s.aendern(()=>{
            if (v==='rtl') {
                k.nur_rtl=true;
                delete k.ventil_kv;
                delete k.ventil_max_pa;
                delete k.max_l_h;
            } else {
                delete k.nur_rtl;
                k.ventil_kv=null;
            }
        }));
}

function armatur(s,k) {
    const {zahl,druck,text}=felder(s);
    const schaltung=k.rtl?armaturenwahl(s,k):null;
    const beschriftung=s.ventile?'Ventil auswählen':'Ventilkatalog laden';
    const auswahlknopf=k.art==='heizkoerper' && !k.thermostat?
        zeile(knopf(beschriftung,()=>ventilwahl(s,k),'','oeffnen')):null;
    const ventil=k.thermostat?gekennzeichnet(s,k):paar(zahl(k,'ventil_kv','Offener kv m³/h'),druck(k,'ventil_max_pa','Grenzdruck kPa',true));
    return block(schaltung,k.nur_rtl?
        info('Die Wunschleistung ist nur ein Vergleichswert. Der Durchfluss folgt Druck und Rücklaufgrenze.'):
        block(ventil,auswahlknopf,zahl(k,'max_l_h','Durchflussbegrenzung l/h',true)),
        text(k,'beleg','Quelle der Kreis- und Ventildaten'));
}

function kreisdaten(s,k) {
    if (k.art==='einrohr') return ring(s,k);
    return k.art==='heizkoerper'?panel(s,k,true):flaechenKreis(s,k);
}

export function kreis(s) {
    const {name,anschluss}=felder(s);
    const liste=s.e.kreise;
    const aus=position(s,'kreis',liste,'Heizkreis oder Heizkörper');
    const k=liste[s.pos.kreis];
    const neu=knopf('Kreis ergänzen',s.neuerKreis,'','neu');
    if (!k) return block(info('Noch keine Heizflächen vorhanden.'),neu);
    return block(aus,zwischen(h3(typ(k)),neu),name(k,'Bezeichnung'),anschluss(k),kreisdaten(s,k),
        h3('Armatur am Kreis'),
        armatur(s,k),
        knopf('Kreis entfernen',()=>s.aendern(()=>liste.splice(s.pos.kreis,1)),'textknopf','entfernen'));
}
