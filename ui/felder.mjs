import {el,auswahl,knopf,zwischen,dezimal,info,paar,mehr,block,zeile} from './dom.mjs';

// Alle Rohrstücke eines Bauteils, auch die drei Teilwege am Einrohranschluss.
export const rohrstuecke = a => [a.hin,a.zurueck,a.davor,a.danach,
    a.anschluss?.hin,a.anschluss?.zurueck,a.anschluss?.bypass].filter(r=>r && typeof r==='object');

export function felder(s) {
    function eingabe(o,k,titel,optionen={}) {
        const {art='zahl',faktor=1,optional=false,umbenennen=null} = optionen;
        const t = el('input');
        t.type='text';
        t.autocomplete='off';
        t.dataset.feld=k;
        if (art==='zahl') t.inputMode='decimal';
        if (o[k]!=null) t.value=art==='zahl' ? String(o[k]/faktor).replace('.',',') : String(o[k]);
        const label=el('label','feld',el('span','',titel),t);
        if (!optional && !t.value) t.setAttribute('aria-invalid','true');
        if (optional) t.placeholder='optional';
        if (umbenennen) {
            t.addEventListener('change',()=>{
                if (t.value!==o[k]) umbenennen(t.value.trim(),t);
            });
            return label;
        }
        let bearbeitung;
        t.addEventListener('focus',()=>{bearbeitung={};});
        t.addEventListener('input',()=>{
            const leer=!t.value.trim();
            const wert=art==='zahl'?dezimal(t.value):t.value;
            const ablage=art==='zahl' && wert!==null?wert*faktor:wert;
            const ungueltig = wert===null || leer;
            t.setAttribute('aria-invalid',String(ungueltig && !(leer && optional)));
            s.aendern(()=>{
                if (leer && optional) delete o[k];
                else o[k]=ablage;
            },false,bearbeitung);
        });
        return label;
    }

    function text(o,k,titel,weitere={}) {
        return eingabe(o,k,titel,{art:'text',...weitere});
    }
    const zahl = (o,k,t,optional=false)=>eingabe(o,k,t,{optional});
    const druck = (o,k,t,optional=false)=>eingabe(o,k,t,{faktor:1000,optional});

    function liste(o,k,titel,werte,aktion=null) {
        return auswahl(titel,o[k],werte,v=>s.aendern(()=>{
            if (aktion) aktion(v);
            else if (!v) delete o[k];
            else o[k]=v;
        }));
    }
    function tabelle(o,k,titel,n,faktor=1) {
        const anzeigen=(v,i)=>{
            if (v==null) return '';
            return String(i===1?v/faktor:v).replace('.',',');
        };
        const feld=el('textarea','datenfeld');
        feld.rows=4;
        feld.spellcheck=false;
        feld.value=o[k].map(p=>p.map(anzeigen).join('  ')).join('\n');
        const gruppe={};
        const umrechnen=p=>p.map((v,i)=>i===1 && v!==null?v*faktor:v);
        feld.addEventListener('input',()=>{
            const werte=feld.value.trim().split('\n').map(l=>l.trim().split(/[;\s]+/).map(dezimal));
            const ok=werte.every(p=>p.length===n && p.every(Number.isFinite));
            feld.setAttribute('aria-invalid',String(!ok));
            s.aendern(()=>{o[k]=werte.map(umrechnen);},false,gruppe);
        });
        return el('label','feld',el('span','',titel),feld);
    }

    function anschluss(o,titel='Angeschlossen an') {
        return liste(o,'von',titel,['Quelle',...s.e.abschnitte.filter(a=>a!==o).map(a=>a.id)]);
    }
    function name(o,titel) {
        return text(o,'id',titel,{umbenennen:(wert,t)=>{
            const teile = [...s.e.abschnitte,...s.e.kreise,...s.e.kreise.flatMap(k=>k.stationen??[])];
            const raum = s.e.raeume.includes(o);
            const alle = raum?s.e.raeume:teile;
            const fehler = !wert || wert==='Quelle' || Object.hasOwn(Object.prototype,wert) ||
                alle.some(x=>x!==o && x.id===wert) || wert.length>120;
            if (fehler) {
                t.value=o.id;
                s.melden('Die Bezeichnung ist leer, reserviert oder bereits vergeben.','pruefen');
                return;
            }
            s.aendern(()=>{
                const alt=o.id;
                o.id=wert;
                if (!raum) {
                    for (const a of teile) if (a.von===alt) a.von=wert;
                    return;
                }
                for (const a of teile) {
                    if (a.raum===alt) a.raum=wert;
                    for (const r of rohrstuecke(a)) if (r.in_raum===alt) r.in_raum=wert;
                }
            });
        }});
    }

    function rohrwaerme(r) {
        const a=r.rohrwand;
        const methode=auswahl('Wärmedurchgang',a?'berechnen':'wert',
            [['wert','Kennwert eingeben'],['berechnen','Aus Rohr und Dämmung']],v=>s.aendern(()=>{
                if (v==='wert') {
                    delete r.rohrwand;
                    r.u_w_mk=null;
                } else {
                    delete r.u_w_mk;
                    r.rohrwand={wand_mm:null,lambda_w_mk:null,alpha_i:null,alpha_a:null,beleg:''};
                }
            }));
        const umgebung=zahl(r,'umgebung_c','Umgebung °C',r.u_w_mk===0);
        if (!a) return block(methode,paar(zahl(r,'u_w_mk','Kennwert W/(m·K)'),umgebung));
        return block(methode,umgebung,
            paar(zahl(a,'wand_mm','Rohrwand mm'),zahl(a,'lambda_w_mk','Rohr λ W/(m·K)')),
            paar(zahl(a,'alpha_i','α innen W/(m²·K)'),zahl(a,'alpha_a','α außen W/(m²·K)')),
            paar(zahl(a,'daemm_mm','Dämmstärke mm',true),zahl(a,'daemm_lambda_w_mk','Dämmung λ W/(m·K)',true)),
            info('Für ein blankes Rohr beide Dämmfelder leer lassen. Die Wärmeübergänge gelten für den untersuchten Betrieb.'),
            text(a,'beleg','Quelle der Rohr- und Wärmeübergangsdaten'));
    }

    function rohr(r,art='rohr') {
        const aktiv=art==='aktiv';
        const temp=aktiv?null:rohrwaerme(r);
        return block(paar(zahl(r,'di_mm','Innenmaß mm'),zahl(r,'laenge_m','Länge m')),
            paar(zahl(r,'rauheit_mm','Rauheit mm'),zahl(r,'zeta','Summe ζ')),
            art==='ring'?zahl(r,'hoehe_m','Höhendifferenz m'):null,
            zahl(r,'kv_m3_h','Weitere Armatur kv m³/h',true),temp,
            aktiv?null:liste(r,'in_raum','Rohrwärme anrechnen',[['','Keinem Raum'],...s.e.raeume.map(x=>x.id)],id=>{
                if (id) {
                    r.in_raum=id;
                    r.umgebung_c=s.e.raeume.find(x=>x.id===id).temperatur_c;
                } else delete r.in_raum;
            }));
    }
    return {text,zahl,druck,liste,tabelle,anschluss,name,rohr};
}

export function system(s) {
    const {text,zahl,druck,liste,tabelle}=felder(s);
    const e=s.e;
    const dr=e.pumpe;
    const wechsel=auswahl('Druckquelle',dr.kennlinie?'kurve':'fest',
        [['fest','Konstant'],['kurve','Pumpenkennlinie']],v=>s.aendern(()=>{
            if (v==='kurve') {
                dr.kennlinie=[[0,null],[null,0]];
                delete dr.dp_pa;
            } else {
                dr.dp_pa=null;
                delete dr.kennlinie;
            }
        }));
    return block(
        paar(zahl(e,'vorlauf_c','Vorlauf °C'),zahl(e,'quellenmaximum_c','Vorlauf max. °C')),
        dr.kennlinie?wechsel:paar(wechsel,druck(dr,'dp_pa','Differenzdruck kPa')),
        dr.kennlinie?tabelle(dr,'kennlinie','Je Zeile l/h und kPa, von 0 l/h bis 0 kPa',2,1000):null,
        info('Für den Schutz der Flächen zählt der höchste mögliche Vorlauf. Den Druck am Netzanfang angeben.'),
        mehr('Systemrücklauf und Wasserwerte',
            zahl(e,'system_rl_c','Festgelegter Rücklauf °C',true),
            info('Für den VDI-Mindeststrom. Der Betriebsrücklauf wird separat berechnet.'),
            zahl(e,'cp_wh_kgk','Wärmekapazität Wh/(kg·K)'),
            paar(zahl(e,'v_warn_m_s','Warnung ab m/s',true),zahl(e,'r_warn_pa_m','Warnung ab Pa/m',true)),
            info('Die Warnschwellen sind eigene Prüfvorgaben.')),
        mehr('Anlagenname und Herkunft',text(e,'name','Bezeichnung'),
            liste(e,'art','Datenart',[['beispiel','Beispiel'],['projekt','Projekt']]),
            text(dr,'beleg','Druckquelle und Messpunkt')),
        zeile(knopf('Raum bearbeiten',()=>s.wechsel('raum')),knopf('Kreis ergänzen',s.neuerKreis,'','neu')),
    );
}

export function position(s,gruppe,liste,titel) {
    if (!liste.length) return null;
    s.pos[gruppe]=Math.min(liste.length-1,Math.max(0,s.pos[gruppe]));
    return auswahl(titel,s.pos[gruppe],liste.map((a,i)=>[i,a.id]),v=>s.wechsel(gruppe,Number(v)));
}

export function raum(s) {
    const e=s.e;
    const {name,zahl,text}=felder(s);
    const aus=position(s,'raum',e.raeume,'Raum');
    const r=e.raeume[s.pos.raum];
    const neu=knopf('Neuer Raum',s.neuerRaum,'','neu');
    if (!r) return block(info('Zuerst einen Raum und seine Heizlast anlegen.'),neu);
    const geraete=[];
    for (const [i,k] of e.kreise.entries()) {
        for (const [j,h] of (k.stationen??[k]).entries()) {
            if (h.raum===r.id) geraete.push(knopf(h.id,()=>s.wechsel('kreis',i,j),'textknopf','rechts'));
        }
    }
    return block(aus,name(r,'Raumbezeichnung'),
        paar(zahl(r,'temperatur_c','Raumtemperatur °C'),zahl(r,'last_w','Heizlast W')),
        text(r,'beleg','Quelle der Raumheizlast'),el('h3','','Heizflächen im Raum'),
        ...geraete,zeile(knopf('Kreis ergänzen',s.neuerKreis,'primaer','neu'),neu),
        knopf('Raum entfernen',()=>s.entferneRaum(r),'textknopf','entfernen'));
}

export function abschnitt(s) {
    const e=s.e;
    const {name,anschluss,zahl,rohr,text}=felder(s);
    const aus=position(s,'leitung',e.abschnitte,'Leitungsweg');
    const a=e.abschnitte[s.pos.leitung];
    const neu=knopf('Abschnitt ergänzen',s.neueLeitung,'','neu');
    if (!a) return block(info('Alle Verbraucher beginnen direkt an der Quelle.'),neu);
    const rueck=a.zurueck!=='wie_hin';
    const art=auswahl('Rücklauf',rueck?'eigen':'gleich',[['gleich','Wie Vorlauf'],['eigen','Eigene Rohrdaten']],
        v=>s.aendern(()=>{a.zurueck=v==='eigen'?structuredClone(a.hin):'wie_hin';}));
    return block(aus,name(a,'Bezeichnung'),paar(anschluss(a,'Beginn'),zahl(a,'hoehe_m','Höhenänderung m')),
        el('h3','','Vorlauf'),rohr(a.hin),art,rueck?rohr(a.zurueck):null,
        info('Je Richtung die einfache Länge angeben. Aufwärts ist die Höhe positiv.'),
        text(a,'beleg','Quelle der Rohrdaten'),
        zwischen(neu,knopf('Entfernen',()=>s.entferneLeitung(a),'textknopf','entfernen')));
}
