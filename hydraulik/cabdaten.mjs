// Lesender Adapter für das EAF-Arbeitsformat HYNET, Stand 21.12.
// Aktionen für den lokalen Wasm-Abgleich und gesonderte Entwürfe mit offenen Anlagenwerten.
import {fordere, logMittel, summe} from './physik.mjs';
import {FORMAT} from './eingabe.mjs';

const istText = x => typeof x === 'string' && x.length <= 500 && x.trim().length > 0;
const positiv = x => Number.isFinite(x) && x > 0;

function liste(d, ort, max = 2500) {
    fordere(Array.isArray(d) && d.length <= max, ort + ' fehlt oder zu groß.');
    return d;
}

function index(d, feld, ort) {
    const m = new Map();
    for (const z of liste(d, ort)) {
        const id = z?.[feld];
        fordere(istText(id) && !m.has(id), ort + ' – Kennung leer oder doppelt.');
        m.set(id,z);
    }
    return m;
}

function kreise(fach) {
    const map = new Map();
    for (const [name,k] of index(fach.kreise,'kreis','CAB-Heizkreise')) {
        fordere(positiv(k.vl) && positiv(k.weg) && istText(k.quelle), name + ' – Vorlauf, Quelle oder Stranglänge fehlt.');
        map.set(name,{name,vl_c:k.vl,h_ben_mbar:k.bedarf??null,h_pumpe_mbar:k.pumpe??null,
            laengster_strang_m:k.weg,heizkoerper:[]});
    }
    return map;
}

function geraeteVerteilen(fach, plan, namen, aktiv, hinweise) {
    const partition = new Map();
    const wege = index(plan.rooms, 'id', 'CAB-Raumanschlüsse');
    const stellen = new Set();
    for (const g of liste(fach.geraete, 'CAB-Geräte',1024)) {
        const key = g.raum + '/' + g.stelle;
        fordere(namen.has(g.raum) && Number.isInteger(g.stelle) && g.stelle>=0 && !stellen.has(key),
            'CAB-Gerätezuordnung fehlt oder ist doppelt.');
        stellen.add(key);
        fordere(Number.isFinite(g.ti) && Number.isFinite(g.raumlast) && g.raumlast>=0 &&
            positiv(g.qn) && positiv(g.n) && istText(g.quelle), key + ' – unvollständige Heizkörperdaten.');
        const kreis = wege.get(g.raum)?.wege?.[g.stelle]?.kreis;
        fordere(istText(kreis), key + ' – kein eindeutiger Heizkreis.');
        if (!partition.has(g.raum)) partition.set(g.raum,[]);
        partition.get(g.raum).push({...g, kreis});
    }
    for (const [id,geraete] of partition) {
        const g = geraete[0];
        fordere(geraete.every(h=>h.ti === g.ti && h.raumlast === g.raumlast), id+' – widersprüchliche Raumangaben.');
        if (aktiv.has(id)) hinweise.push(id + ' – mehrere Systeme. Lastanteile vor gemeinsamer Verwendung klären.');
        aktiv.add(id);
    }
    return partition;
}

function zweirohr(plan, namen, aktiv, hinweise) {
    const fach = plan.fach;
    if (!fach) return null;
    fordere(fach.version === 1 && ['optimus','stufen'].includes(fach.modus), 'Unbekannter CAB-Zweirohrstand.');
    if (liste(fach.geraete,'CAB-Geräte').length === 0) return null;
    const zuordnung = kreise(fach);
    const partition = geraeteVerteilen(fach,plan,namen,aktiv,hinweise);
    for (const [id,geraete] of partition) {
        const qn = summe(geraete.map(g=>g.qn));
        for (const g of geraete) {
            const k = zuordnung.get(g.kreis);
            fordere(k, id+' – Heizkreis unbekannt.');
            k.heizkoerper.push({id:id+'/'+g.stelle,ti_c:g.ti,q_w:g.raumlast*g.qn/qn,
                qn20_w:g.qn,n:g.n,klasse:g.klasse,ventil_typ:g.ventil??null,regelabweichung_k:g.abweichung??null});
        }
    }
    const daten = {format:'optimus-eingabe-1',name:'CAB-Vergleich',kreise:[...zuordnung.values()]};
    if (fach.nutzen !== true) hinweise.push('Die Zweirohrdaten sind im CAB nicht zur Übernahme aktiviert.');
    return {art:'abgleich',daten,katalog:fach.katalog??null,stufen:fach.modus==='stufen'};
}

function pruefeFeld(f) {
    fordere(f.art === 'flaeche' && ['boden','wand','decke'].includes(f.system) && positiv(f.last_w)
        && Number.isFinite(f.raum_c) && f.vorlauf_c > f.ruecklauf_c && f.ruecklauf_c > f.raum_c,
        'CAB-Fläche ohne eindeutigen Heizfall.');
    const kreise = index(f.kreise,'id','CAB-Flächenkreise');
    fordere(kreise.size && [...kreise.values()].every(k=>positiv(k.flaeche)), 'Aktive Fläche fehlt.');
}

export function cabLesen(d) {
    const plan = d?.projektangaben?.netzplan;
    fordere(d?.schema==='efd.gebaeude/3' && plan?.version===1, 'EAF-Datei mit Gebäude 3 und Netzplan 1 erforderlich.');
    const namen = index(d.modell?.raeume,'id','CAB-Räume');
    const aktiv = new Set();
    const hinweise = ['Raumlasten sind Eingaben des Abgleichs. Abgleich mit der Gebäudeheizlast bleibt offen.',
        'Aus der Datei folgt kein vollständiger Druckweg. Für ein Netz Rohrwege, Druckquelle und Armaturen ergänzen.'];
    const mix = plan.mix ?? {stand:1,felder:[],ringe:[]};
    fordere(mix.stand === 1, 'Unbekannter Stand der CAB-Mischanlage.');
    const kontrollen = [];
    function aufnehmen(id) {
        fordere(namen.has(id), 'CAB-Raum fehlt – ' + id);
        if (aktiv.has(id)) hinweise.push(id+' – wiederholte Raumzuordnung. Lastanteile prüfen.');
        aktiv.add(id);
    }
    for (const f of liste(mix.felder, 'CAB-Flächen')) {
        pruefeFeld(f);
        aufnehmen(f.raum);
        kontrollen.push(f);
    }
    for (const r of liste(mix.ringe, 'CAB-Ringe')) {
        fordere(r.art === 'ring' && r.anteilsart === 'ventil', 'Örtliche Einrohranteile müssen als Ventilanteile belegt sein.');
        for (const ring of index(r.ringe,'id','CAB-Ringe').values()) {
            for (const h of index(ring.koerper,'id','CAB-Stationen').values()) aufnehmen(h.raum);
        }
        kontrollen.push(r);
    }
    const hk = zweirohr(plan,namen,aktiv,hinweise);
    if (hk) kontrollen.push(hk);
    fordere(aktiv.size && kontrollen.length, 'Keine unterstützten CAB-Heizkreise in der Datei.');
    const raeume = [...aktiv].map(id=>({id,name:namen.get(id).name??id}));
    return {raumzahl:namen.size,raeume,hinweise,kontrollen};
}

// Ein Entwurf ist absichtlich unvollständig. Fehlende Geometrie, Armaturen,
// Schutzgrenzen oder Zusatzleistung bekommen keine typischen Ersatzwerte.
function entwurf(name, tv) {
    return {format:FORMAT,art:'projekt',name,vorlauf_c:tv,quellenmaximum_c:null,cp_wh_kgk:null,
        pumpe:{dp_pa:null,beleg:''},raeume:[],abschnitte:[],kreise:[]};
}

function rohr(ring=false) {
    const r = {di_mm:null,laenge_m:null,rauheit_mm:null,zeta:null,u_w_mk:null,umgebung_c:null};
    if (ring) r.hoehe_m=null;
    return r;
}

function leitung(e,id) {
    const von='Leitung '+id;
    e.abschnitte.push({id:von,von:'Quelle',hoehe_m:null,hin:rohr(),zurueck:'wie_hin',beleg:''});
    return von;
}

function raum(e, id, temperatur_c, last_w, beleg) {
    const r = e.raeume.find(x=>x.id===id);
    if (!r) e.raeume.push({id,temperatur_c,last_w,beleg});
    else {
        fordere(r.temperatur_c===temperatur_c,'Raumtemperaturen widersprechen sich.');
        r.last_w+=last_w;
    }
}

function hkEntwurf(k, namen) {
    const e = entwurf('CAB · Zweirohr '+k.name,k.vl_c);
    const von = leitung(e,k.name);
    for (const h of k.heizkoerper) {
        const id=h.id.slice(0,h.id.lastIndexOf('/'));
        raum(e,id,h.ti_c,h.q_w,'CAB · '+namen.get(id)+' · Lastanteile des gewählten Kreises prüfen');
        e.kreise.push({id:h.id,art:'heizkoerper',von,raum:id,ziel_w:'rest',norm_w:h.qn20_w,n:h.n,
            bezug_c:[75,65,20],ventil_kv:null,beleg:'CAB · '+k.name+' · Ventil ergänzen'});
    }
    return e;
}

function feldEntwurf(f,namen) {
    const e = entwurf('CAB · '+f.system+' · '+namen.get(f.raum),f.vorlauf_c);
    const gesamt = summe(f.kreise.map(k=>k.flaeche));
    raum(e,f.raum,f.raum_c,f.last_w,'CAB · '+namen.get(f.raum));
    e.system_rl_c=f.ruecklauf_c;
    const wege = new Map();
    for (const k of f.kreise) {
        const ziel = f.last_w*k.flaeche/gesamt;
        if (!wege.has(k.verteiler)) wege.set(k.verteiler,leitung(e,k.verteiler));
        e.kreise.push({id:k.id,art:f.system,von:wege.get(k.verteiler),raum:f.raum,ziel_w:ziel,
            aktiv_m2:k.flaeche,q_ref_w_m2:k.leistung??null,dt_ref_k:logMittel(f.vorlauf_c-f.raum_c,f.ruecklauf_c-f.raum_c),
            n:null,zusatz_prozent:k.zusatz==null?null:100*k.zusatz/ziel,
            ventil_kv:null,q_grenz_w_m2:null,vl_max_c:null,grenzbeleg:'',
            kreisrohr:{di_mm:k.durchmesser??null,laenge_m:k.laenge??null,rauheit_mm:k.rauheit??null,zeta:k.widerstand??null},
            beleg:k.quelle?'CAB · '+k.quelle+' · Bezugspunkt, Zusatzanteil und Ventil bestätigen':''});
    }
    return e;
}

function ringEntwurf(r, ring, namen) {
    const e=entwurf('CAB · Einrohr '+ring.id, r.vorlauf);
    const stationen=[];
    e.system_rl_c=r.vorlauf-r.spreizung;
    for (const h of ring.koerper) {
        raum(e,h.raum,h.temperatur,h.last,'CAB · '+namen.get(h.raum));
        const norm = h.normleistung * (logMittel(55,45)/h.uebertemperatur)**h.exponent;
        stationen.push({id:h.id,art:'heizkoerper',raum:h.raum,ziel_w:h.last,norm_w:norm,n:h.exponent,
            bezug_c:[75,65,20],anteil_max:h.anteil,station_kv:null,danach:rohr(true),
            beleg:'CAB · '+h.normleistung+' W bei '+h.uebertemperatur+' K auf logarithmischen Bezug umgerechnet'});
    }
    e.kreise.push({id:ring.id,art:'einrohr',von:'Quelle',davor:rohr(true),stationen,ventil_kv:null,
        beleg:'CAB · angegebener Ringdruck '+ring.druck+' Pa. Druckquelle gesondert angeben.'});
    return e;
}

export function cabEntwuerfe(d) {
    const x = cabLesen(d);
    const namen = new Map(x.raeume.map(r=>[r.id,r.name]));
    const auswahl = [];
    for (const a of x.kontrollen) {
        if (a.art === 'abgleich') {
            for (const k of a.daten.kreise) if (k.heizkoerper.length) auswahl.push(hkEntwurf(k,namen));
        } else if (a.art === 'flaeche') auswahl.push(feldEntwurf(a,namen));
        else for (const ring of a.ringe) auswahl.push(ringEntwurf(a,ring,namen));
    }
    return {auswahl,hinweise:x.hinweise};
}
