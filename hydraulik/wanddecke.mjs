// DIN EN 1264-5:2021-08 Abschnitt 4, Gleichungen (1) bis (3).
// Nur zur Umrechnung zweier belegter Bodenkennlinien desselben eingebetteten
// Aufbaus. Kein offener Luftspalt, keine direkte Rechnungsleistung aus alpha.
export function umrechnen(art,profil) {
    const {kh_null,kh_015,belag_m2k_w}=profil;
    if (art!=='wand' && art!=='decke') throw new RangeError('Umrechnung nur für Wand und Decke.');
    if (profil.einbau!=='eingebettet') throw new RangeError(
        'Identischen eingebetteten Aufbau bestätigen. Systeme mit offenem Luftspalt erfordern eigene Kennlinien.');
    if (![kh_null,kh_015,belag_m2k_w].every(Number.isFinite) || !(kh_null>kh_015 && kh_015>0) ||
        !(belag_m2k_w>=0 && belag_m2k_w<.15)) {
        throw new RangeError('Bodenkennwerte KH(0) > KH(0,15) > 0 und Belag von 0 bis unter 0,15 m²K/W erforderlich.');
    }
    const alpha=art==='wand'?8:6.5;
    const dr=1/alpha-1/10.8;
    const kh=kh_null/(1+(dr+belag_m2k_w)/.15*(kh_null/kh_015-1));
    return {kh_w_m2k:kh,delta_r_m2k_w:dr,norm_w_m2:kh*10};
}
