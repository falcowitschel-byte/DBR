// VDI 3805 Blatt 6, 710.02, Fußnote a. Beim Vergleich ist die
// festgelegte Systemspreizung zu verwenden. Der Betriebsstrom ist ein eigener Befund.
import {kennwert} from './physik.mjs';

export function mindeststrom(n, h, z) {
    const cp = n.cp_wh_kgk;
    const min = h.min_prozent;
    const norm = h.norm_w / (10 * cp);
    const basis = {
        prozent: min, norm_kg_h: norm, min_kg_h: norm * min / 100,
        betrieb_prozent: 100 * z.kg_h / norm,
        system_vl_c: n.vorlauf_c, system_rl_c: n.system_rl_c ?? null,
    };
    if (n.system_rl_c === undefined || n.system_rl_c <= h.kenn.innen) {
        return {...basis, vergleich: 'offen', system_kg_h: null, system_prozent: null};
    }
    const watt = kennwert(h.kenn, n.vorlauf_c, n.system_rl_c);
    const m = watt / ((n.vorlauf_c - n.system_rl_c) * cp);
    return {
        ...basis, system_w: watt, system_kg_h: m, system_prozent: m * 100 / norm,
        vergleich: m + 1e-8 < basis.min_kg_h ? 'unterschritten' : 'erreicht',
    };
}
