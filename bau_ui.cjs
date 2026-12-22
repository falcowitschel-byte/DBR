'use strict';
// Kein Netzabruf. Ein einziger Programmstand für Browser und Node.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const {promisify} = require('node:util');
const webpack = require('webpack');
const {Volume,createFsFromVolume} = require('memfs');

const lesen = name => fs.readFileSync(name,'utf8');
const symbol = '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 48 48"><rect width="48" height="48" rx="10" fill="#007357"/><path d="M9 17H39M9 31H39M14 12V36M24 12V36M34 12V36" stroke="white" stroke-width="5" stroke-linecap="round"/></svg>';
const kurz = x => crypto.createHash('sha256').update(x).digest('base64');
const digest = x => crypto.createHash('sha256').update(x).digest('hex');

async function packen(ordner,devtool) {
    const build = webpack({context:ordner,mode:'none',target:'web',devtool,entry:'./ui/app.mjs',
        performance:false,output:{path:'/pack',filename:'heizung.js'}});
    build.outputFileSystem = createFsFromVolume(new Volume());
    const stats = await promisify(build.run.bind(build))();
    await promisify(build.close.bind(build))();
    if (stats.hasErrors() || stats.hasWarnings()) throw new Error(stats.toString({all:false,errors:true,warnings:true}));
    return build.outputFileSystem.readFileSync('/pack/heizung.js','utf8');
}

// Mit Quellzuordnung nur für die Abdeckungsmessung, siehe tests/abdeckung.cjs.
async function bauen(ordner = __dirname,devtool = false) {
    const vorlage = name => lesen(path.join(ordner,'ui',name));
    const js = await packen(ordner,devtool);
    const css = vorlage('farbpalette.css')+'\n'+vorlage('stil.css');
    const skript = js.replaceAll(/<\/script/gi,String.raw`<\/script`);
    const stil = css;
    const werte = {
        HELL:symbol,DUNKEL:symbol,CSS:stil,
        FAV:Buffer.from(symbol).toString('base64'),
        JS:skript,STAND:digest(js+css).slice(0,12),
        CSP:kurz(skript),STILCSP:kurz(stil),
    };
    const html = vorlage('index.html').replace(/%%([A-Z]+)%%/g,(platz,k)=>werte[k]??platz);
    if (/%%[A-Z]+%%/.test(html) || html.includes('/home/') || html.includes('/root/Documents/')) {
        throw new Error('Unvollständige oder pfadabhängige Einzeldatei.');
    }
    return html;
}

async function aufruf(args,ordner = __dirname) {
    if (args.some(a=>a!=='--check')) throw new Error('node bau_ui.cjs [--check]');
    const html = await bauen(ordner);
    const ziel = path.join(ordner,'Heizungspruefer.html');
    if (args.includes('--check')) {
        if (lesen(ziel)!==html) throw new Error('Heizungspruefer.html passt nicht zum Quellstand. Mit node bau_ui.cjs bauen.');
    } else {
        fs.writeFileSync(ziel,html);
    }
    console.log(path.basename(ziel),Buffer.byteLength(html),digest(html));
}

module.exports = {bauen,aufruf};
if (require.main===module) {
    aufruf(process.argv.slice(2)).catch(e=>{console.error(e.message);process.exitCode = 1;});
}
