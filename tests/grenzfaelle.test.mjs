import test from 'node:test';
import assert from 'node:assert/strict';
import {pruefen} from '../hydraulik/befund.mjs';
import {anlagen,pruefwerte} from './stichproben.mjs';

test('Langsame Kopplung im Bad und im Mischhaus stimmt mit unbeschleunigter Lösung überein',()=>{
    const erwartung=new Map([[535,[667.3865796670543,23.407489068762484]],[689,[4131.46280396042,20.63638226666178]]]);
    let index=0,geprueft=0;
    for (const e of anlagen(690)) {
        const werte=erwartung.get(index++);
        if (!werte) continue;
        const z=pruefen(e);
        pruefwerte(z);
        const b=z.betrieb;
        const kreis=b.kreise.find(k=>k.id==='Fußboden Bad');
        const bad=b.raeume.find(r=>r.id==='Bad');
        assert.ok(Math.abs(bad.gedeckt_w-1007)<.00001);
        assert.ok(Math.abs(b.gesamt.fehlend_w-werte[0])<.00001);
        assert.ok(Math.abs(kreis.kg_h-werte[1])<.00001);
        assert.ok(b.schritte<200);
        geprueft++;
    }
    assert.equal(geprueft,2);
});

import {eingebettet} from '../hydraulik/beispiele.mjs';
import {umrechnen} from '../hydraulik/wanddecke.mjs';

test('DIN EN 1264-5 Gl. 1 bis 3 · Umrechnung nur aus den beiden KH-Werten desselben Aufbaus',()=>{
    const e=eingebettet();
    const z=pruefen(e);
    const [wand,decke]=z.betrieb.kreise.slice(-2).map(k=>k.koerper[0]);
    assert.equal(wand.umrechnung.delta_r_m2k_w.toFixed(4),'0.0324');
    assert.equal(decke.umrechnung.delta_r_m2k_w.toFixed(4),'0.0613');
    assert.equal(wand.umrechnung.norm_w_m2.toFixed(2),'45.18');
    assert.equal(decke.umrechnung.norm_w_m2.toFixed(2),'40.19');
    assert.equal(wand.oberflaeche_mittel_c,null);
    assert.ok(wand.kg_h>65 && wand.kg_h<66 && decke.kg_h>40 && decke.kg_h<41);
    assert.ok(z.hinweise.some(a=>a.code==='UMRECHNUNG' && a.stufe==='pruefen' && a.ort==='Decke'));
    const a=e.kreise.at(-1).umrechnung;
    assert.throws(()=>umrechnen('boden',a),/nur für/);
    a.einbau='abgehängt';
    assert.throws(()=>pruefen(e),/Luftspalt/);
    a.einbau='eingebettet';
    a.belag_m2k_w=.15;
    assert.throws(()=>pruefen(e),/Bodenkennwerte/);
    a.belag_m2k_w=0;
    a.kh_015=a.kh_null;
    assert.throws(()=>pruefen(e),/Bodenkennwerte/);
});
