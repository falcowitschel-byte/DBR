// Ausschließlich der freigegebene lokale HYNET-Prüfstand vom 21.12.
// Das JavaScript des Übergabepakets wird nicht ausgeführt.
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {fordere} from './hydraulik/physik.mjs';

const wasmSha = '34b662e58284595e33a99d2b367b41efd8106c535c8d0858b8789684b6c710b7';
const digest = daten => createHash('sha256').update(daten).digest('hex');

function laden(pfad) {
    const bytes = readFileSync(pfad);
    fordere(digest(bytes) === wasmSha, 'Unbekannter CAB-Stand');
    return new WebAssembly.Instance(new WebAssembly.Module(bytes), {}).exports;
}

function aufruf(e, daten) {
    const bytes = new TextEncoder().encode(JSON.stringify(daten));
    const eingabe = e.modell_input(bytes.byteLength);
    new Uint8Array(e.memory.buffer, eingabe, bytes.length).set(bytes);
    fordere(e.modell_hydraulik() === 1, 'Hydraulikmodul mit unerwartetem Status');
    const ergebnis = new Uint8Array(e.memory.buffer, e.modell_output_ptr(), e.modell_output_len());
    return JSON.parse(new TextDecoder('utf-8', {fatal:true}).decode(ergebnis));
}

try {
    const e = laden(process.argv[2]);
    const stapel = JSON.parse(readFileSync(0,'utf-8'));
    fordere(Array.isArray(stapel) && stapel.length <= 5000, 'Ungültige Zahl der CAB-Fälle');
    process.stdout.write(JSON.stringify(stapel.map(daten => aufruf(e, daten))));
} catch (e) {
    console.error(e.message);
    process.exitCode = 2;
}
