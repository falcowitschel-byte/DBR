import {el,auswahl,knopf,info,block,zeile,dialog,schliessen,dezimal,meldung,typen,deutsch,$} from './dom.mjs';
import {panel,flaeche,leitung,raum,abschnitt,rtlKreis,einrohrBeispiel} from '../hydraulik/beispiele.mjs';
import {zuordnen} from '../hydraulik/katalog.mjs';
import {leeresRtl} from './heizflaechen.mjs';
import {rohrstuecke} from './felder.mjs';

export function freierName(basis,liste) {
    const vergeben = new Set(liste.map(z=>z.id));
    if (!vergeben.has(basis)) return basis;
    let i=2;
    while (vergeben.has(basis+' '+i)) i++;
    return basis+' '+i;
}
// Ein Entwurf kann auf einen fehlenden Raum verweisen. Dann gilt die Auswahl in der Raumliste.
const aktuellerRaum=s=>s.e.raeume.find(r=>r.id===s.raum)??s.e.raeume[s.pos.raum];
const alle=e=>[...e.abschnitte,...e.kreise,...e.kreise.flatMap(k=>k.stationen??[])];

function feld(titel,wert='',zahl=false) {
    const t=el('input');
    t.value=wert;
    if (zahl) t.inputMode='decimal';
    return [el('label','feld',el('span','',titel),t),()=>zahl?dezimal(t.value):t.value.trim()];
}

function neuRaum(s) {
    const e=s.e;
    const [name,id]=feld('Raumname',freierName('Raum',e.raeume));
    const [ziel,last]=feld('Raumheizlast W','',true);
    const [temp,ti]=feld('Raumtemperatur °C','',true);
    const [nachweis,quelle]=feld('Quelle der Heizlast',e.art==='beispiel'?'Beispielannahme':'');
    const anlegen=()=>{
        if (!id() || e.raeume.some(r=>r.id===id()) || id()==='Quelle') return meldung('Bitte einen eindeutigen Namen angeben.');
        if (last()==null || last()<0 || !(ti()>=5 && ti()<=40) || !quelle()) {
            return meldung('Heizlast, Temperatur von 5 bis 40 °C und Beleg sind erforderlich.');
        }
        schliessen();
        s.aendern(()=>{
            e.raeume.push({...raum(id(),ti(),last()),beleg:quelle()});
            s.pos.raum=e.raeume.length-1;
            s.eingabe='raum';
            s.raum=id();
        });
        neuKreis(s);
    };
    dialog('Raum anlegen',block(name,ziel,temp,nachweis,zeile(knopf('Weiter zur Heizfläche',anlegen,'primaer','rechts'))));
    name.querySelector('input').focus();
}

function neuLeitung(s) {
    const e=s.e;
    const ziele=[...e.kreise,...e.abschnitte];
    if (!ziele.length) return meldung('Zuerst einen Verbraucher anlegen.','pruefen');
    let index=Math.min(s.pos.kreis,ziele.length-1);
    const [bezeichnung,id]=feld('Bezeichnung',freierName('Zuleitung',alle(e)));
    const teil=auswahl('Abschnitt einfügen vor',index,ziele.map((k,i)=>[i,k.id]),v=>{index=Number(v);});
    const neu=()=>{
        if (!id() || alle(e).some(h=>h.id===id()) || id()==='Quelle') return meldung('Eindeutigen Namen wählen.');
        const ziel=ziele[index];
        const beispiel=e.art==='beispiel';
        const r=beispiel?leitung(15,5,3):leitung(null,null,null,null,null);
        if (!beispiel) r.rauheit_mm=null;
        const a=abschnitt(id(),ziel.von,beispiel?0:null,r);
        if (!beispiel) a.beleg='';
        schliessen();
        s.aendern(()=>{
            ziel.von=a.id;
            e.abschnitte.push(a);
            s.eingabe='leitung';
            s.pos.leitung=e.abschnitte.length-1;
        });
    };
    dialog('Vor- und Rücklauf ergänzen',block(bezeichnung,teil,
        info('Der Abschnitt wird vor dem gewählten Verbraucher oder Leitungsstück eingesetzt. Weitere Abzweige lassen sich anschließend anschließen.'),
        zeile(knopf('Abschnitt einfügen',neu,'primaer','neu'))));
}

function station(s,id,r) {
    const basis=einrohrBeispiel().kreise[0].stationen[0];
    const beispiel=s.e.art==='beispiel';
    const danach={...basis.danach,hoehe_m:0};
    delete danach.in_raum;
    const h={...basis,id,raum:r.id,ziel_w:r.last_w,danach,beleg:'Beispielannahme'};
    if (!beispiel) {
        Object.assign(h,{norm_w:null,n:null,station_kv:null,anteil_max:null,beleg:'',bezug_c:[75,65,20]});
        for (const k of Object.keys(danach)) danach[k]=null;
    }
    return h;
}

function neuStation(s,k) {
    if (!s.e.raeume.length) return meldung('Zuerst einen Raum anlegen.','pruefen');
    let r=aktuellerRaum(s);
    const ziele=auswahl('Raum',r.id,s.e.raeume.map(z=>z.id),v=>{r=s.e.raeume.find(z=>z.id===v);});
    const neu=()=>{
        schliessen();
        s.aendern(()=>{
            k.stationen.push(station(s,freierName('Station',alle(s.e)),r));
            s.pos.station=k.stationen.length-1;
        });
    };
    dialog('Station hinzufügen',block(ziele,info('Die Station wird am Ringende eingefügt. Danach Reihenfolge und Lastanteil prüfen.'),
        zeile(knopf('Station hinzufügen',neu,'primaer','neu'))));
}

function leererKreis(k) {
    k.ventil_kv=null;
    k.beleg='';
    if (k.art==='heizkoerper') Object.assign(k,{norm_w:null,n:null});
    if (k.kreisrohr) {
        for (const f of ['aktiv_m2','n','q_ref_w_m2','dt_ref_k','vl_max_c','zusatz_prozent','q_grenz_w_m2']) k[f]=null;
        for (const f of Object.keys(k.kreisrohr)) k.kreisrohr[f]=null;
        k.grenzbeleg='';
        if (k.rtl) k.rtl=leeresRtl();
    }
}

function neuKreis(s) {
    const e=s.e;
    if (!e.raeume.length) return neuRaum(s);
    const beispiel=e.art==='beispiel';
    let art='heizkoerper';
    let r=aktuellerRaum(s);
    let von='Quelle';
    const anschluss=el('div');
    const anteil=el('div');
    const [feldZiel,ziel]=feld('Gewünschter Anteil W','',true);
    const vorschlag=()=>{
        const hk=e.kreise.find(k=>k.art==='heizkoerper' && k.raum===r.id);
        von=hk?.von??'Quelle';
        anschluss.replaceChildren(auswahl('Angeschlossen an',von,['Quelle',...e.abschnitte.map(a=>a.id)],v=>{von=v;}));
        if (art==='heizkoerper') anteil.replaceChildren(info('Der Heizkörper übernimmt den offenen Anteil im Raum.'));
        else {
            feldZiel.querySelector('input').value=hk?'':r.last_w;
            anteil.replaceChildren(feldZiel,info('Raumlast '+deutsch(r.last_w,2)+' W. Ein einzelner Heizkörper mit der vollen Raumlast wird auf Restlast umgestellt.'));
        }
    };
    const typwahl=auswahl('Heizfläche','heizkoerper',[
        ['heizkoerper','Zweirohr · Heizkörper'],['rtl','Fußboden mit RTL'],['boden','Fußboden'],
        ['wand','Wand'],['decke','Decke'],['einrohr','Einrohrring']],v=>{art=v;vorschlag();},'neueart');
    const raumwahl=auswahl('Raum',r.id,e.raeume.map(x=>x.id),v=>{r=e.raeume.find(x=>x.id===v);vorschlag();});
    vorschlag();
    const erstellen=()=>{
        if (art!=='heizkoerper' && (ziel()==null || ziel()<0 || ziel()>r.last_w)) {
            return meldung('Einen Lastanteil in Watt bis zur Raumheizlast eingeben.');
        }
        const id=freierName((typen[art]??'Boden RTL')+' '+r.id,alle(e));
        let k;
        if (art==='heizkoerper') k=panel(id,von,r.id,2000,'rest');
        else if (art==='rtl') k=rtlKreis(id,von,r.id,ziel());
        else if (art==='einrohr') {
            const h=station(s,freierName('Station',alle(e)),r);
            h.ziel_w=ziel();
            k={id,von,art,stationen:[h],ventil_kv:1.7,beleg:'Beispielannahme'};
        } else k=flaeche(id,von,r.id,art,{ziel_w:ziel(),aktiv_m2:8,q_ref_w_m2:50,laenge_m:60,vl_max_c:40});
        if (!beispiel) leererKreis(k);
        schliessen();
        s.aendern(()=>{
            const hk=e.kreise.filter(x=>x.raum===r.id && x.art==='heizkoerper');
            if (hk.length===1 && hk[0].ziel_w===r.last_w) hk[0].ziel_w='rest';
            e.kreise.push(k);
            s.eingabe='kreis';
            s.pos.kreis=e.kreise.length-1;
            s.pos.station=0;
            s.pos.raum=e.raeume.indexOf(r);
            s.raum=r.id;
        });
    };
    dialog('Heizkreis ergänzen',block(raumwahl,typwahl,anschluss,anteil,info(beispiel?
        'Neue Bauteile im Beispiel erhalten veränderbare Musterwerte.':'Fehlende Leistungs-, Rohr- und Armaturenwerte anschließend ergänzen.'),
        zeile(knopf('Heizkreis einfügen',erstellen,'primaer','neu'))));
}

export function waehleArtikel(s,h) {
    if (!s.katalog) {
        s.wartet=h;
        $('produkte').click();
        return;
    }
    const [suche,begriff]=feld('Suche nach Reihe, Typ, Maßen oder Schlüssel');
    const fund=el('div','artikel');
    const anzeigen=()=>{
        const filter=begriff().toLocaleLowerCase('de-DE').split(/\s+/).filter(Boolean);
        const treffer=filter.length?s.katalog.filter(a=>filter.every(v=>a.suche.includes(v))):s.katalog;
        const liste=treffer.slice(0,40).map(a=>{
            const t=a.quelle+' · '+deutsch(a.norm_w,2)+' W · n '+deutsch(a.n,4)+' · '+a.schluessel+
                (a.hinweis==='Korrekturprobe'?' · Korrekturprobe':'');
            return knopf(t,()=>{
                schliessen();
                s.aendern(()=>zuordnen(h,a));
            });
        });
        fund.replaceChildren(info(deutsch(treffer.length)+' Treffer. Bis zu 40 werden angezeigt.'),...liste);
    };
    suche.querySelector('input').addEventListener('input',anzeigen);
    anzeigen();
    dialog('Heizkörper übernehmen',block(
        info('Maße in mm als Höhe × Tiefe × Länge. Nur die Heizkennlinie und der belegte Mindestanteil werden übernommen.'),
        suche,fund));
    suche.querySelector('input').focus();
}

function entferneRaum(s,r) {
    const zugeordnet=alle(s.e).some(a=>a.raum===r.id || rohrstuecke(a).some(p=>p.in_raum===r.id));
    if (zugeordnet) return meldung('Vor dem Entfernen die Heizflächen und Rohrwärme dieses Raums umhängen oder löschen.','pruefen');
    s.aendern(()=>s.e.raeume.splice(s.e.raeume.indexOf(r),1));
}

function entferneLeitung(s,a) {
    s.aendern(()=>{
        for (const b of [...s.e.kreise,...s.e.abschnitte]) if (b.von===a.id) b.von=a.von;
        s.e.abschnitte.splice(s.e.abschnitte.indexOf(a),1);
    });
}

export function aktionen(s) {
    return {
        neuerRaum:()=>neuRaum(s),neuerKreis:()=>neuKreis(s),neueStation:k=>neuStation(s,k),
        neueLeitung:()=>neuLeitung(s),entferneRaum:r=>entferneRaum(s,r),entferneLeitung:a=>entferneLeitung(s,a),
        artikel:h=>waehleArtikel(s,h),melden:meldung,
    };
}
