//! Textausgaben und Fehlermeldungen der Forschungsproben. Die JSON-Werte
//! prüft `cli_contract.rs` gegen die hergeleiteten Vektoren.

mod gemeinsam;

use gemeinsam::*;

#[test]
fn alternative_valve_probe_says_why_a_family_is_not_computable() {
    let sta = text(&sta_path());
    let args = [
        "alt-valve-probe",
        "--sta",
        &sta,
        "--v41d-prefix",
        "V41DDAN11A001000015001",
    ];
    let out = run(&args).ok();
    enthaelt(
        &out,
        &[
            "V41D V41DDAN11A001000015001 · 16 Zeilen",
            "Volumenstrom: 61.84 l/h · Limit: 2.0",
            "nicht berechenbar: \"alternative valve legacy/non-type-L branch not ported\" (null)",
        ],
    );
    let json = run(&[&args[..], &["--json"]].concat()).json();
    assert_eq!(json["result"]["ok"], false);
    assert!(json["result"]["error_code"].is_null());
}

#[test]
fn alternative_valve_probe_prints_a_type_l_result() {
    let copy = Kopie::of(&sta_path(), "typl");
    // Zwei Zeilen mit 100 mbar: 80 l/h bei Stellung 4, 40 l/h bei Stellung 3.
    copy.sql("DELETE FROM V41D WHERE KEY NOT LIKE '%001009%' AND KEY NOT LIKE '%001011%'");
    for (key, q, v) in [
        ("V41DDAN11A001000015001009", 0.08, 4.0),
        ("V41DDAN11A001000015001011", 0.04, 3.0),
    ] {
        copy.zahl("V41D", key, 0x78, q)
            .zahl("V41D", key, 0x80, 100.0)
            .zahl("V41D", key, 0x88, v);
    }
    let sta = copy.text();
    let args = [
        "alt-valve-probe",
        "--sta",
        &sta,
        "--v41d-prefix",
        "V41DDAN11A001000015001",
        "--volume-l-h",
        "40",
    ];
    enthaelt(
        &run(&args).ok(),
        &[
            "err=\"0x0\" Preset=\"3.00\" ctrl=2.0 Druck=100.0 mbar bestD=2.0 nextD=null Branch=\"B\" floor=2.0",
        ],
    );
}

#[test]
fn backcalc_probe_names_a_supply_outside_the_scan() {
    let normal = run(&["backcalc-probe"]).ok();
    enthaelt(
        &normal,
        &[
            "90/70-Design: ",
            "Schwelle erreicht: ",
            "Zustand danach: VL ",
        ],
    );
    assert!(!normal.contains("(Override)"));
    let fixed = run(&["backcalc-probe", "--design-mass-kg-h", "50"]).ok();
    enthaelt(&fixed, &["Schwelle 50 kg/h (Override)"]);
    assert!(!fixed.contains("Zustand danach"));
    // Vorlauf unter Raumtemperatur.
    let outside = run(&["backcalc-probe", "--old-flow-c", "10"]).ok();
    enthaelt(
        &outside,
        &["äußere Bereichsprüfung fehlgeschlagen (kein Scan)"],
    );
}

#[test]
fn single_pipe_probe_checks_number_and_kind_of_values() {
    let out = run(&[
        "einrohr-probe",
        "--formula",
        "pressure-loss-corrected",
        "--values",
        "2,4,1000",
    ])
    .ok();
    enthaelt(
        &out,
        &["Formel: pressure-loss-corrected", "Ergebnis: 250\n"],
    );
    for (formula, values, meldung) in [
        ("pump-head", "NaN", "alle Werte müssen endlich sein"),
        ("spread", "1,2", "spread erwartet genau einen Wert"),
        ("pump-head", "1", "pump-head erwartet p1..p6"),
        ("pressure-loss", "1", "pressure-loss erwartet p1,p2,p3,mode"),
        (
            "pressure-loss",
            "1,1,1,1.5,1,1,1",
            "Modus muss ganzzahlig 0..255 sein",
        ),
        ("pressure-loss-corrected", "1", "erwartet q_m3h,kvs,rho"),
        ("sonst", "1", "unbekannte Formel \"sonst\""),
    ] {
        let error = run(&["einrohr-probe", "--formula", formula, "--values", values]).fehler();
        enthaelt(&error, &[meldung]);
    }
}

#[test]
fn vdi_probe_prints_air_and_stages() {
    let air = run(&["vdi-part06-probe", "--formula", "air", "--values", "20,50"]).ok();
    enthaelt(
        &air,
        &[
            "Formel: air",
            "Feuchtegrad: 0.00",
            "feuchte Luftdichte: 1.1",
        ],
    );
    assert!(!air.contains("Stufe"));
    let heating = run(&["vdi-part06-probe", "--values", "75,65,20,0.538"]).ok();
    enthaelt(&heating, &["Formel: heating", "Stufe 1: ", " W · ta "]);
    assert!(!heating.contains("Feuchtegrad"));
    for (formula, values, meldung) in [
        ("air", "NaN,1", "alle Werte müssen endlich sein"),
        ("air", "1", "air erwartet"),
        ("heating", "1", "heating erwartet"),
        ("cooling", "1", "cooling erwartet"),
        ("sonst", "1", "unbekannte Formel \"sonst\""),
        ("heating", "75,65,20,0", "nicht-endliche Ergebnisse"),
    ] {
        let error = run(&["vdi-part06-probe", "--formula", formula, "--values", values]).fehler();
        enthaelt(&error, &[meldung]);
    }
}

#[test]
fn sensor_probe_prints_value_or_missing_support_point() {
    let probe = |tr: &str, bereich: &str| {
        run(&[
            "qt-setting-probe",
            "--tr-c",
            tr,
            "--bereich-index",
            bereich,
            "--regler-percent",
            "20",
            "--dn",
            "15",
        ])
    };
    // 40,5 °C ist die zweite Stützstelle der Zeile 20 %: eine Umdrehung.
    enthaelt(
        &probe("40.5", "0").ok(),
        &["QT-Fühlereinstellung: 1 Umdrehungen"],
    );
    enthaelt(
        &probe("10", "0").ok(),
        &["außerhalb der tabellenbasierten Domäne"],
    );
    enthaelt(&probe("NaN", "0").fehler(), &["müssen endlich sein"]);
    enthaelt(
        &probe("40", "2").fehler(),
        &["bereich_index muss 0 oder 1 sein"],
    );
}

/// Reglerprobe mit den Zeilenwerten q, x, a, y oben und q, x, y unten.
fn regler(q: &str, oben: [&str; 4], unten: [&str; 3], extra: &[&str]) -> Lauf {
    let [q_hi, x_hi, a_hi, y_hi] = oben;
    let [q_lo, x_lo, y_lo] = unten;
    let fest = [
        "flow-controller-probe",
        "--q-m3h",
        q,
        "--q-hi",
        q_hi,
        "--x-hi",
        x_hi,
        "--a-hi",
        a_hi,
        "--y-hi",
        y_hi,
        "--q-lo",
        q_lo,
        "--x-lo",
        x_lo,
        "--y-lo",
        y_lo,
    ];
    run(&[&fest, extra].concat())
}

#[test]
fn controller_probe_prints_both_branches_and_their_limits() {
    // Zwei von vier Stufen zu 2,5 % unter 20 %, Druck 100 + 2/2,5 · 100 = 180.
    let a = regler("0.75", ["1", "20", "2.5", "100"], ["0.5", "10", "200"], &[]).ok();
    enthaelt(
        &a,
        &[
            "Branch A",
            "Einstellung: 15 % (\"15.00\") · Stufe: 2",
            "p6: 180",
        ],
    );
    let outside = regler("2", ["1", "20", "2.5", "100"], ["0.5", "10", "200"], &[]).ok();
    enthaelt(&outside, &["außerhalb der Branch-A-Vorbedingungen"]);
    let kvs = ["--branch", "S", "--kvs", "0", "--rho", "1000"];
    let s = regler("1", ["1", "5", "0", "100"], ["0.5", "4", "200"], &kvs).ok();
    enthaelt(
        &s,
        &[
            "Branch S",
            "Einstellung: 5 % (5.00) · Stufe: 0",
            "dp: 0 · p6: 100",
        ],
    );
    let label = regler("1", ["1", "0", "0", "100"], ["0.5", "4", "200"], &kvs).ok();
    enthaelt(&label, &["(<Label-Text nicht portiert>)"]);
    let outside = regler("2", ["1", "5", "0", "100"], ["0.5", "4", "200"], &kvs).ok();
    enthaelt(
        &outside,
        &["außerhalb der Branch-S-In-Bracket-Vorbedingungen"],
    );
}

#[test]
fn controller_probe_rejects_unusable_numbers() {
    let (oben, unten) = (["1", "5", "0", "100"], ["0.5", "4", "200"]);
    let faelle: [(&str, &[&str], &str); 6] = [
        ("NaN", &[], "alle Zahlenwerte müssen endlich sein"),
        (
            "1",
            &["--kvs", "NaN"],
            "--kvs und --rho müssen endlich sein",
        ),
        ("1", &["--branch", "x"], "--branch muss a oder s sein"),
        ("1", &["--branch", "s"], "(--kvs fehlt)"),
        ("1", &["--branch", "s", "--kvs", "1"], "(--rho fehlt)"),
        // Der Druckverlust (1e-3 / 1e-7)² · 1e305 übersteigt den Zahlenbereich.
        (
            "1",
            &["--branch", "s", "--kvs", "1e-7", "--rho", "1e305"],
            "nicht-endliche Ergebnisse",
        ),
    ];
    for (q, extra, meldung) in faelle {
        enthaelt(&regler(q, oben, unten, extra).fehler(), &[meldung]);
    }
    // Der Abstand der Zeilen übersteigt den Zahlenbereich.
    let weit = regler(
        "0",
        ["1e308", "20", "2.5", "100"],
        ["-1e308", "10", "200"],
        &[],
    );
    enthaelt(&weit.fehler(), &["nicht-endliche Ergebnisse"]);
}

/// Auswertung einer V44D-Familie des synthetischen Reglerstamms.
fn familie(name: &str, q: &str, [kvs, rho]: [&str; 2]) -> Lauf {
    let sta = text(&regler_path());
    run(&[
        "flow-controller-evaluate-probe",
        "--sta",
        &sta,
        "--family",
        name,
        "--q-m3h",
        q,
        "--kvs",
        kvs,
        "--rho",
        rho,
    ])
}

#[test]
fn evaluation_probe_prints_every_outcome() {
    const FAMILIE: &str = "V44DSYN13N001000025001";
    const WASSER: [&str; 2] = ["0", "1000"];
    // Zeilen: q 1,7 / 1,0 / 0,34 mit Einstellung 100 / 50 / 20.
    enthaelt(
        &familie(FAMILIE, "2", WASSER).ok(),
        &["AboveFirst (Originalfehler 0x5a0)"],
    );
    enthaelt(
        &familie(FAMILIE, "0.6", WASSER).ok(),
        &["Bracket(1,2) Branch A: Einstellung"],
    );
    enthaelt(
        &familie(FAMILIE, "0.1", WASSER).ok(),
        &["FallbackLastRow(2): Einstellung 20 (20.00) · Sollstrom 0.34 m³/h · dp 0"],
    );
    let sta = text(&regler_path());
    let key = [
        "flow-controller-evaluate-probe",
        "--sta",
        &sta,
        "--v31d-key",
        "V31DSYN23H023000065001",
        "--q-m3h",
        "20",
        "--rho",
        "1000",
    ];
    enthaelt(
        &run(&key).ok(),
        &[
            "aus V31D V31DSYN23H023000065001 (Kvs 60;",
            "Branch S: Einstellung 5 (5.00)",
        ],
    );
    for (name, q, kvs, meldung) in [
        (
            FAMILIE,
            "NaN",
            WASSER,
            "alle Zahlenwerte müssen endlich sein",
        ),
        (
            FAMILIE,
            "1",
            ["NaN", "1000"],
            "--kvs und --rho müssen endlich sein",
        ),
        (
            "V44DSYN88Z888000088001",
            "1",
            WASSER,
            "keine V44D-Zeilen für Familie",
        ),
        (
            FAMILIE,
            "0.1",
            ["1e-7", "1e305"],
            "nicht-endliche Ergebnisse",
        ),
    ] {
        enthaelt(&familie(name, q, kvs).fehler(), &[meldung]);
    }
}

/// Tag-Kopf: 2 Kennbytes, Ventilschlüssel, acht Gruppen, Restcode, NUL.
fn tag(schluessel: &str, gruppen: &str) -> String {
    let mut bytes = vec![0u8, 1];
    for part in [schluessel, gruppen, "001"] {
        bytes.extend_from_slice(part.as_bytes());
    }
    bytes.push(0);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn tag_probe_prints_keys_selection_and_misses() {
    let sta = text(&regler_path());
    let gut = tag("SYN12B001000015001", "001000000001000001001001");
    let probe = |tag: &str, extra: &[&str]| {
        run(&[&["holevent-tag-probe", "--tag-hex", tag], extra].concat())
    };
    let ohne = probe(&gut, &[]).ok();
    enthaelt(
        &ohne,
        &[
            "V11D: V11DSYN12B00100",
            "KEINE Tag-Auswahl (--sta nicht angegeben)",
        ],
    );
    let mit = probe(&gut, &["--sta", &sta]).ok();
    enthaelt(
        &mit,
        &[
            "holeVent wählt V31D V31DSYN12B001000015001 (V44D-Familie V44DSYN12B001000015001, Kvs Some(12.5); 2 Zeilen im Kopf)",
        ],
    );
    let fremd = tag("SYN12B001000015001", "009000000001000001001001");
    enthaelt(
        &probe(&fremd, &["--sta", &sta]).ok(),
        &["V31X-Key fehlt in der neu gebauten Liste (2 Zeilen im Kopf)"],
    );
    let evaluate = |tag: &str| {
        run(&[
            "flow-controller-evaluate-probe",
            "--sta",
            &sta,
            "--tag-hex",
            tag,
            "--q-m3h",
            "0.6",
            "--rho",
            "1000",
        ])
    };
    enthaelt(
        &evaluate(&gut).ok(),
        &["aus V31D V31DSYN12B001000015001 (Kvs 12.5;"],
    );
    enthaelt(
        &evaluate(&fremd).fehler(),
        &["fehlt in der aus DB8STA neu gebauten Liste"],
    );
    let kaputt = format!("01{}", &gut[2..]);
    enthaelt(&evaluate(&kaputt).fehler(), &["Tag-Kopf ungültig"]);
    enthaelt(&probe(&kaputt, &[]).fehler(), &["Tag-Kopf ungültig"]);
    enthaelt(&probe("00", &[]).fehler(), &["mindestens 48 Bytes"]);
    enthaelt(
        &probe(&"zz".repeat(48), &[]).fehler(),
        &["ungültiges Hex-Zeichen"],
    );
}
