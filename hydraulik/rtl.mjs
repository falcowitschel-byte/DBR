// AI088586403875de, Danfoss, 08/2020, Seiten 1 und 2. Nur Kvs im offenen Zustand.
// Die Stellkennlinie und eine reale Temperaturabweichung folgen daraus nicht.
import {fordere} from './physik.mjs';

export const FJVR = new Map([
    ['003L1009', ['FJVR 10 Eck', 0.39]],
    ['003L1010', ['FJVR 10 Durchgang', 0.39]],
    ['003L1013', ['FJVR 15 Eck', 0.68]],
    ['003L1014', ['FJVR 15 Durchgang', 0.90]],
]);
export const FUEHLER = new Map([['003L1040', 50], ['003L1072', 50], ['003L1070', 80]]);

export function produkt(rtl, id) {
    if (!('gehaeuse' in rtl || 'fuehler' in rtl)) return rtl;
    fordere(FJVR.has(rtl.gehaeuse) && FUEHLER.has(rtl.fuehler), id + ' – RTL-Gehäuse und Fühler eindeutig auswählen.');
    const [typ, kv] = FJVR.get(rtl.gehaeuse);
    fordere(rtl.kv_m3_h === kv && rtl.max_pa === 100000, id + ' – Kvs oder maximaler Differenzdruck passt nicht zu ' + typ + '.');
    fordere(rtl.soll_c >= 10 && rtl.soll_c <= FUEHLER.get(rtl.fuehler), id + ' – Sollwert außerhalb des Fühlerbereichs.');
    return rtl;
}

export function fjvr(gehaeuse, fuehler, soll_c, umgebung_c) {
    fordere(FJVR.has(gehaeuse), 'RTL-Gehäuse unbekannt.');
    const [typ, kv] = FJVR.get(gehaeuse);
    return produkt({
        gehaeuse, fuehler, soll_c, umgebung_c, kv_m3_h: kv, max_pa: 100000,
        beleg: 'Danfoss ' + typ + ' · ' + gehaeuse + ' · ' + fuehler + ' · AI088586403875de, S. 1–2',
    }, typ);
}
