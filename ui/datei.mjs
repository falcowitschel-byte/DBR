import {$,el,dialog,info,schliessen,knopf,meldung,datei,block,zeile,auswahl,h3,notiz} from './dom.mjs';
import {ventileLesen} from '../hydraulik/thermostat.mjs';
import {ventilwahl} from './ventile.mjs';
import {waehleArtikel} from './aktionen.mjs';
import {katalogLesen} from '../hydraulik/katalog.mjs';
import {importieren,lesen} from '../hydraulik/import.mjs';
import {csv,tabellen} from '../hydraulik/export.mjs';

export function speichern(s) {
    const name=s.e.name.replace(/[^\p{L}\d._-]+/gu,'-').replace(/^[.-]+/u,'').slice(0,70)||'Heizung';
    const art=s.offen?'offen':'abgeglichen';
    const ausgabe=(typ,d)=>()=>{
        datei(name+'-'+typ+'.json',JSON.stringify(d,null,2)+'\n');
        s.gesichert=JSON.stringify(s.e);
        schliessen();
    };
    const plan=s.z?s.e:{format:'eaf.dbr.entwurf/1',eingabe:s.e};
    const sichern=knopf(s.z?'Eingabe als JSON':'Entwurf als JSON',ausgabe(s.z?'Netz':'Entwurf',plan),'primaer','sichern');
    if (!s.z) {
        dialog('Entwurf speichern',block(info('Die offenen Werte bleiben im Entwurf erhalten. Nach dem Öffnen weiterbearbeiten.'),sichern));
        return;
    }
    const befund={eingabe:s.e,ergebnis:s.z,varianten:s.varianten};
    const teile=Object.entries(tabellen(s.z,s.varianten)).filter(([,t])=>t.length>1).map(([id,t])=>
        knopf(id,()=>datei([name,art,id].join('-')+'.csv',csv(t),'text/csv')));
    dialog('Lokal speichern',block(info('Die Eingabe enthält die Anlage. Der Prüfbericht enthält zusätzlich alle Rechenwerte und Hinweise dieses Betriebszustands.'),
        zeile(sichern,knopf('Prüfbericht als JSON',ausgabe('Befund-'+art,befund),'','sichern')),
        h3('Tabellen als CSV'),zeile(...teile),
        info('Die Tabellen gehören zum vollständigen Prüfbericht. Dateien mit Projekt- oder Artikeldaten intern aufbewahren.')));
}

function uebernehmen(s,inhalt) {
    const {auswahl:anlagen,hinweise}=importieren(inhalt);
    if (anlagen.length===1 && !hinweise.length) {
        s.laden(anlagen[0],inhalt.ergebnis?.offen===true);
        return;
    }
    let i=0;
    dialog('Anlage übernehmen',block(...hinweise.map(x=>info(x)),
        auswahl('Anlage oder Entwurf',0,anlagen.map((a,j)=>[j,a.name]),v=>{i=Number(v);},'importauswahl'),
        knopf('Auswahl öffnen',()=>{schliessen();s.laden(anlagen[i]);},'primaer','oeffnen')));
}
function dateiwahl(id,lesen) {
    const feld=$(id);
    feld.addEventListener('change',async()=>{
        const f=feld.files[0];
        feld.value='';
        if (!f) return;
        try {
            if (f.size>32*1024*1024) throw new RangeError('Datei größer als 32 MiB.');
            await lesen(f);
        } catch (e) {
            meldung('Datei nicht übernommen. '+e.message,'abweichung');
        }
    });
}

export function dateien(s) {
    dateiwahl('datei',async f=>{
        const text=new TextDecoder('utf-8',{fatal:true}).decode(await f.arrayBuffer());
        uebernehmen(s,lesen(text));
    });
    dateiwahl('armaturen',async f=>{
        const ziel=s.ventilziel;
        s.ventilziel=null;
        s.ventile=await ventileLesen(f);
        s.rechnen(true);
        if (ziel && s.e.kreise.includes(ziel)) ventilwahl(s,ziel);
        else meldung('Ventilkatalog geladen. Stufen wurden geprüft.');
    });
    dateiwahl('produkte',async f=>{
        const ziel=s.wartet;
        s.wartet=null;
        s.katalog=await katalogLesen(f);
        s.rechnen(true);
        if (ziel && s.e.kreise.some(k=>k===ziel||k.stationen?.includes(ziel))) waehleArtikel(s,ziel);
        else meldung('Heizkörperkatalog geladen. Artikelangaben wurden geprüft.');
    });
}
export function jsonEditor(s) {
    const t=el('textarea','datenfeld lang');
    t.spellcheck=false;
    t.rows=16;
    t.value=JSON.stringify(s.e,null,2);
    const uebertragen=()=>{
        try {
            const e=lesen(t.value);
            importieren({format:'eaf.dbr.entwurf/1',eingabe:e});
            schliessen();
            s.aendern(()=>{s.e=e;});
        } catch (e) {
            meldung(e.message);
        }
    };
    dialog('Netzdaten bearbeiten',block(notiz('Hier gelten Pa für Druckangaben und der Dezimalpunkt. Die Eingabe wird beim Übernehmen neu geprüft.','hinweis'),
        el('label','feld',el('span','','Anlage als JSON'),t),
        zeile(knopf('Übernehmen',uebertragen,'primaer'),knopf('Abbrechen',schliessen))));
}
