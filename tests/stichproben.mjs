import {bad,dach,flaechen,einrohrBeispiel,mischhaus} from '../hydraulik/beispiele.mjs';
import {pruefen} from '../hydraulik/befund.mjs';
import assert from 'node:assert/strict';
import {pathToFileURL} from 'node:url';

let n=437562;
function r(a,b){n=(n*16807)%2147483647;return a+(b-a)*n/2147483647;}
function versuch(i){
 let e=[bad,dach,flaechen,einrohrBeispiel,mischhaus][i%5]();
 e.vorlauf_c=e.quellenmaximum_c=r(i%5===3?55:33,i%5===3?80:60);
 if(i%3===0) e.pumpe={beleg:'Versuch',kennlinie:[[0,r(8000,40000)],[r(600,1800),0]]};
 else e.pumpe={beleg:'Versuch',dp_pa:r(1000,35000)};
 for (const a of e.abschnitte) {
    a.hin.di_mm=r(7,25);
    a.hin.laenge_m=Math.max(Math.abs(a.hoehe_m),r(2,35));
    a.hin.u_w_mk=r(0,.35);
 }
 for (const k of e.kreise) {
   k.ventil_kv=r(.05,1.8);
   if(k.art==='heizkoerper') k.norm_w=r(1000,6000);
   if (k.rtl) k.rtl.soll_c=r(26,41);
 }
 return e;
}

// Deterministische Streuung. Kein Grenznachweis. Bei jedem Fall werden die
// lokalen Knotenbilanzen aus den veröffentlichten Ergebnisfeldern geprüft.
export function* anlagen(anzahl) {
    n=437562;
    for(let i=0;i<anzahl;i++) yield versuch(i);
}

export function pruefwerte(z) {
    const {gesamt:g,kreise,abschnitte}=z.betrieb;
    for (const k of kreise) {
        const d=k.weg;
        assert.ok(k.kg_h>=0 && k.kg_h<= (k.deckel_kg_h??Infinity)+1e-5);
        const fehler=g.pumpe_pa+d.auftrieb_pa-d.reibung_pa-d.drossel_pa;
        if(k.kg_h>0) assert.ok(Math.abs(fehler)<.021);
        if(k.art==='einrohr') for (const h of k.koerper) assert.ok(Math.abs(h.kg_h+h.bypass_kg_h-k.kg_h)<1e-6);
    }
    for (const a of abschnitte) {
        const m=kreise.filter(k=>k.weg.pfad.includes(a.id)).reduce((s,k)=>s+k.kg_h,0);
        assert.ok(Math.abs(a.hin.kg_h-m)<1e-6 && Math.abs(a.zurueck.kg_h-m)<1e-6);
    }
    const raum=z.betrieb.raeume.reduce((s,r)=>s+r.gedeckt_w,0);
    const zu=g.rohr_w-g.davon_im_raum_w+g.zusatz_w;
    assert.ok(Math.abs(g.waerme_w-raum-zu)<1e-5);
    assert.ok(Math.abs(g.bilanzfehler_kg_h)<1e-6);
}

function stichprobe(anzahl) {
    let schritte=0,fehler=0,pa=0,faelle=0;
    for(const e of anlagen(anzahl)) {
        for(const offen of [false,true]) {
            const z=pruefen(e,offen);
            pruefwerte(z);
            schritte=Math.max(schritte,z.betrieb.schritte);
            fehler=Math.max(fehler,Math.abs(z.betrieb.gesamt.bilanzfehler_w));
            pa=Math.max(pa,z.betrieb.restfehler_pa);
            faelle++;
        }
    }
    return {faelle,schritte,waermefehler_w:fehler,druckrest_pa:pa};
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href===import.meta.url) {
    const anzahl=Number(process.argv[2]??2000);
    assert.ok(Number.isInteger(anzahl) && anzahl>0 && anzahl<=100000);
    console.log(stichprobe(anzahl));
}
