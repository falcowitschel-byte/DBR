//! HTML-, CSV- und Listenausgaben bei Abweichungen und Sonderzeichen.

mod gemeinsam;

use danbasic8::report::{
    home_summary, html_report, room_component_rows, rooms_csv, write_html_report,
};
use gemeinsam::*;

#[test]
fn clean_project_is_reported_as_consistent() {
    let html = html_report(&sample(1));
    enthaelt(
        &html,
        &[
            "HKD-Invarianten (innere Stimmigkeit)",
            "Für alle Räume stimmt",
            "-10,0&nbsp;°C",
            "11.681&nbsp;W",
            "102&nbsp;×&nbsp;600&nbsp;×&nbsp;1800",
            "1,5&nbsp;mbar/m",
            "Raum‑Nr.",
            "<th>Heizlast<br>W/m²</th>",
            "@page{size:A4 landscape",
            "<td>1.291</td>",
        ],
    );
    assert!(!html.contains("<h2>Fußbodenheizkreise</h2>"));
}

#[test]
fn deviations_are_counted_by_kind() {
    let mut project = sample(5);
    let radiator = &mut project.radiators[0];
    radiator.oversizing_factor = 9.0;
    radiator.density_kg_per_m3 = 1.0;
    project.floor_circuits[0].pressure_loss_mbar = 9999.0;
    project.rooms[0].transmission_loss_w += 1.0;
    let html = html_report(&project);
    // Mit falscher Dichte passen Basis- und optimierter Volumenstrom nicht mehr.
    enthaelt(
        &html,
        &[
            "1 Überdimensionierungs-Abweichung(en), 2 Volumenstrom-Abweichung(en), 0 Basis-Massenstrom-Abweichung(en), 0 optimierte Massenstrom-Abweichung(en), 1 FHK-Druckverlust-Abweichung(en), 1 Dichte-Abweichung(en), 0 nicht prüfbare",
            "Abweichung erkannt:",
            "<td>9.999,00</td>",
        ],
    );
    assert!(!html.contains("HKD-Invarianten (innere Stimmigkeit)"));
    enthaelt(&home_summary(&project), &["deckt alle Räume: nein"]);
}

#[test]
fn project_without_radiators_claims_no_check() {
    let mut project = sample(1);
    project.radiators.clear();
    enthaelt(
        &html_report(&project),
        &[
            "Keine Datensätze vorhanden, nichts geprüft",
            "Keine Heizkörper-Datensätze im Projekt.",
        ],
    );
}

#[test]
fn warnings_and_foreign_text_are_escaped() {
    let mut project = sample(1);
    project.warnings = vec!["<b>Achtung</b> & \"Vorsicht\"".into()];
    project.radiators[0].room_index = None;
    project.rooms[0].name = "Bad; \"Gäste\"".into();
    let html = html_report(&project);
    enthaelt(
        &html,
        &[
            "<li>&lt;b&gt;Achtung&lt;/b&gt; &amp; &quot;Vorsicht&quot;</li>",
            "<tr><td>–</td>",
        ],
    );
    enthaelt(
        &home_summary(&project),
        &["Hinweis: <b>Achtung</b> & \"Vorsicht\"\n"],
    );
    enthaelt(
        &rooms_csv(&project),
        &["01;101;\"Bad; \"\"Gäste\"\"\";20,0;"],
    );
}

#[test]
fn component_rows_list_all_ten_slots() {
    let mut room = sample(1).rooms[0].clone();
    room.u_values[0] = 2.6;
    room.component_areas_m2[0] = 1.25;
    room.component_losses_w[0] = 101.256;
    let rows = room_component_rows(&room);
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[0], ["Außenfenster", "2.60", "1.25", "101.26"]);
    assert_eq!(rows[9][0], "Boden an Erdreich");
}

#[test]
fn report_into_a_missing_folder_fails_with_its_path() {
    let copy = Kopie::sample(1, "berichtordner");
    let target = copy.file("fehlt/bericht.html");
    let error = write_html_report(&sample(1), &target).unwrap_err();
    enthaelt(&format!("{error:#}"), &["cannot write", "bericht.html"]);
}
