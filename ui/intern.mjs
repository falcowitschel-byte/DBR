import {$,meldung} from './dom.mjs';
import {katalogLesen} from '../hydraulik/katalog.mjs';
import {ventileLesen} from '../hydraulik/thermostat.mjs';

async function auspacken(daten) {
    const bytes=Uint8Array.from(atob(daten),c=>c.codePointAt(0));
    const strom=new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));
    return new Response(strom).blob();
}

export async function internerStand(s) {
    const t=$('intern');
    if (!t) return;
    try {
        const [h,v]=t.content.textContent.trim().split('.');
        const katalog=await katalogLesen(await auspacken(h));
        const ventile=await ventileLesen(await auspacken(v));
        Object.assign(s,{katalog,ventile});
        $('herkunft').textContent='Intern · '+katalog.length.toLocaleString('de-DE')+' Heizkörpergrößen und '+
            ventile.size.toLocaleString('de-DE')+' Ventilvarianten';
        s.rechnen(true);
    } catch (e) {
        meldung('Interne Kataloge nicht übernommen. Die Dateien können einzeln geladen werden. '+e.message,'abweichung');
    }
}
