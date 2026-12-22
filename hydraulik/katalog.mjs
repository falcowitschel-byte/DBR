// Nur das vom lokalen Prüflauf erzeugte, private Datenformat.
// Im Programm selbst liegen weder der Katalog noch Projektdaten.
import {fordere} from './physik.mjs';

export const KATALOG_SHA = 'a8dbaf58c016ad1e5d0853f883e047e2e189ea9561b4a4d226ab32dda9fb6e5a';
const SPALTEN = ['quelle', 'schluessel', 'reihe', 'typ', 'hoehe_mm', 'tiefe_mm',
    'laenge_mm', 'norm_w', 'n', 'min_prozent', 'hinweis'];

export async function katalogLesen(datei) {
    fordere(datei.size === 4782732, 'Dateigröße weicht vom geprüften Katalog ab.');
    const bytes = await datei.arrayBuffer();
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
    const hash = [...digest].map(z => z.toString(16).padStart(2, '0')).join('');
    fordere(hash === KATALOG_SHA, 'Prüfsumme des Produktkatalogs weicht vom Prüfstand ab.');
    const d = JSON.parse(new TextDecoder('utf-8', {fatal: true}).decode(bytes));
    fordere(d?.format === 'eaf.dbr.heizkoerper/1' && d.artikel.length === 38771 &&
        JSON.stringify(d.spalten) === JSON.stringify(SPALTEN), 'Unbekannter Katalogstand.');
    return d.artikel.map(artikel);
}

function artikel(row) {
    const z = Object.fromEntries(SPALTEN.map((k, i) => [k, row[i]]));
    const quelle = z.quelle + ' · ' + z.reihe + ' · ' + z.typ + ' · ' +
        [z.hoehe_mm, z.tiefe_mm, z.laenge_mm].join(' × ') + ' mm';
    return {...z, quelle, suche: (quelle + ' ' + z.schluessel + ' ' + z.hinweis).toLocaleLowerCase('de-DE')};
}

export function zuordnen(h, produkt) {
    fordere(h.art === 'heizkoerper', 'Produktauswahl nur für Heizkörper.');
    const {norm_w, n, min_prozent, quelle, schluessel, hinweis} = produkt;
    h.katalog = {quelle, schluessel, hinweis, norm_w, n, min_prozent};
    h.norm_w = norm_w;
    h.n = n;
    h.bezug_c = [75, 65, 20];
    if (min_prozent === null) delete h.min_prozent;
    else h.min_prozent = min_prozent;
}

export function katalogAbgleich(eingabe, auswahl) {
    const alle = eingabe.kreise.flatMap(k => k.stationen ?? [k]).filter(h => h.katalog);
    if (!alle.length) return [];
    if (!auswahl) return ['Für die Prüfung der Artikel den internen Produktkatalog laden.'];
    const index = new Map(auswahl.map(k => [k.quelle + '/' + k.schluessel, k]));
    const falsch = [];
    for (const h of alle) {
        const k = index.get(h.katalog.quelle + '/' + h.katalog.schluessel);
        if (!k || k.norm_w !== h.norm_w || k.n !== h.n || k.hinweis !== h.katalog.hinweis ||
            k.min_prozent !== (h.min_prozent ?? null)) falsch.push(h.id + ' – Artikel und Katalog weichen ab.');
    }
    return falsch;
}
