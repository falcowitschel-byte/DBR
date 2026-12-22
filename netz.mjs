// Kommandozeilenadapter. Keine Schreibzugriffe. Der Browser nutzt denselben Kern.
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {katalogLesen} from './hydraulik/katalog.mjs';
import {ventileLesen} from './hydraulik/thermostat.mjs';
import {pruefen} from './hydraulik/befund.mjs';
import {beispiele, dach, einrohrRohre, estrich, eingebettet} from './hydraulik/beispiele.mjs';
import {referenzen} from './hydraulik/referenzen.mjs';
import {produktfall} from './hydraulik/produktfall.mjs';
import {cabLesen} from './hydraulik/cabdaten.mjs';
import {lesen} from './hydraulik/import.mjs';

// Einzelne Rechenbeispiele neben den gemeinsamen Netzen.
const zusatz = {eingebettet, rohre: einrohrRohre, produkt: produktfall, eng: () => dach(6), estrich};

function beispiel(id) {
    if (Object.hasOwn(zusatz, id)) return zusatz[id]();
    const netze = beispiele();
    return Object.hasOwn(netze, id) ? netze[id] : null;
}

function lauf(e, offen, quellen) {
    return {eingabe: e, ergebnis: pruefen(e, offen, quellen)};
}

async function kataloge(ordner) {
    if (!ordner) return {};
    const datei=name=>new Blob([readFileSync(join(ordner,name))]);
    return {katalog:await katalogLesen(datei('Heizkoerper-Katalog.json')),
        ventile:await ventileLesen(datei('Ventil-Katalog.json'))};
}

async function auftrag(args) {
    const offen = args.includes('--offen');
    const [option, id, ...mehr] = args.filter(a => a !== '--offen');
    const muster = !mehr.length && option === '--beispiel' ? beispiel(id) : null;
    if (muster) return lauf(muster, offen);
    if (!id && option === '--alle') {
        return {referenzen: referenzen(), netze: Object.values(beispiele()).map(e => lauf(e, offen))};
    }
    if (!id && option === '--cab' && !offen) return cabLesen(lesen(readFileSync(0,'utf8')));
    if (option === '--eingabe' && (!id || (id==='--kataloge' && mehr.length===1))) {
        return lauf(lesen(readFileSync(0, 'utf8')), offen, await kataloge(mehr[0]));
    }
    throw new RangeError('node netz.mjs --alle | --cab < fall.eafb | --eingabe [--kataloge ORDNER] < anlage.json | --beispiel ' +
        Object.keys(beispiele()).join(' / ') + ' / eng / estrich / produkt / eingebettet / rohre [--offen]');
}

try {
    const ausgabe = await auftrag(process.argv.slice(2));
    process.stdout.write(JSON.stringify(ausgabe, (feld, z) => {
        if (typeof z === 'number' && !Number.isFinite(z)) throw new RangeError('Nicht endlicher Wert in ' + feld);
        return z;
    }) + '\n');
} catch (e) {
    console.error(e.message);
    process.exitCode = 2;
}
