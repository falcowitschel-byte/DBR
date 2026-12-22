// Drei getrennte Prüfkurven mit je drei Betriebspunkten. Keine Katalogfreigabe.
import {flaeche, raum} from './beispiele.mjs';
import {FORMAT} from './eingabe.mjs';

function muster(id, art, punkte, quelle) {
    const ziel = 5 * punkte[1][1];
    const k = flaeche(id, 'Quelle', id, art,
        {ziel_w: ziel, aktiv_m2: 5, q_ref_w_m2: 1, laenge_m: 50, vl_max_c: 35});
    const {q_ref_w_m2, dt_ref_k, n, ...daten} = k;
    return {
        ...daten, kennfeld: {raum_c: 20, vorlauf_c: 35, punkte},
        beleg: 'Variotherm VPLAN9 W0325, ' + quelle + '. Druckpfad und Zusatzwärme angenommen.',
    };
}

export function produktfall() {
    const kreise = [
        muster('Boden mit Fliesen', 'boden', [[25, 53, 25], [28, 61, 25], [30, 67, 26]], 'S. 8, Estrich, 100 mm'),
        muster('Modulwand', 'wand', [[25, 74, 28], [28, 84, 28], [30, 92, 29]], 'S. 2, Wand'),
        muster('Moduldecke', 'decke', [[25, 55, 29], [28, 62, 30], [30, 68, 31]], 'S. 2, 75 mm, Raumhöhe 2,7 m'),
    ];
    return {format: FORMAT, name: 'Kennfelder · feste 35 °C am Verteiler', art: 'beispiel',
        vorlauf_c: 35, quellenmaximum_c: 35, cp_wh_kgk: 1.163,
        pumpe: {dp_pa: 11000, beleg: 'Beispieldruck ab Verteiler'},
        raeume: kreise.map(k => raum(k.id, 20, k.ziel_w)), abschnitte: [], kreise};
}
