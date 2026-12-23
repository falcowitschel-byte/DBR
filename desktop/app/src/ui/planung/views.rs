use super::*;
use egui::{Align, Frame, Layout, Margin, ScrollArea};
use widgets::{heading, number_field, tabs};
fn title(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).font(theme::bold(21.)));
}
pub(super) fn field(ui: &mut Ui, label: &str, value: &mut String, width: f32) {
    ui.vertical(|ui| {
        quiet(ui, label);
        ui.add(
            egui::TextEdit::singleline(value)
                .desired_width(width)
                .margin(Margin::symmetric(8, 7)),
        );
    });
}
pub(super) fn numeric(
    ui: &mut Ui,
    label: &str,
    x: &mut f64,
    min: f64,
    max: f64,
    digits: usize,
    suffix: &str,
) {
    ui.vertical(|ui| {
        quiet(ui, label);
        ui.spacing_mut().interact_size = egui::vec2(98., 32.);
        number_field(ui, x, min..=max, digits, suffix);
    });
}
fn stat(ui: &mut Ui, key: &str, value: String) {
    ui.vertical(|ui| {
        ui.set_min_width(132.);
        quiet(ui, key);
        ui.label(RichText::new(value).font(theme::bold(16.)));
    });
}
fn metrics(ui: &mut Ui, room: &Space, outside: f64) {
    ui.horizontal_wrapped(|ui| {
        stat(ui, "Grundfläche", format!("{} m²", number(room.area(), 2)));
        stat(ui, "Heizlast", watts(room.demand(outside)));
        stat(ui, "Leistung", watts(room.power()));
        stat(ui, "Bilanz", room.balance(outside));
    });
}
impl Editor {
    pub(super) fn header(&mut self, app: &mut DbrApp, ctx: &egui::Context) {
        let colors = theme::palette(ctx.style().visuals.dark_mode);
        egui::TopBottomPanel::top("plan-head")
            .frame(
                Frame::new()
                    .fill(colors.ground)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    widgets::logo(ui, 28.);
                    ui.label(RichText::new("DBR").font(theme::bold(16.)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.toolbar(app, ui);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&self.plan.name).color(colors.quiet),
                                )
                                .truncate(),
                            );
                        });
                    });
                });
            });
    }
    fn toolbar(&mut self, app: &mut DbrApp, ui: &mut Ui) {
        if primary(ui, "Speichern") {
            self.save(app, false);
        }
        if plain(ui, "Speichern unter") {
            self.save(app, true);
        }
        if plain(ui, "Bericht") {
            self.export(app);
        }
        let dark = ui.visuals().dark_mode;
        if plain(ui, if dark { "Hell" } else { "Dunkel" }) {
            app.choose_theme(ui.ctx(), !dark);
        }
        if plain(ui, "Start") {
            self.exit = Some(Exit::Home);
        }
    }
    pub(super) fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("plan-footer").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self
                    .undo
                    .as_ref()
                    .is_some_and(|(_, after)| after == &self.plan)
                    && plain(ui, "Löschen rückgängig")
                {
                    self.restore();
                }
                let path = self
                    .saved
                    .as_ref()
                    .map_or_else(|| "Neues Projekt".into(), |s| s.path.display().to_string());
                let state = if self.dirty() {
                    "Ungespeichert"
                } else {
                    "Gespeichert"
                };
                ui.add(egui::Label::new(format!("{state} · {path}")).truncate())
                    .on_hover_text(path);
            });
        });
    }
    fn restore(&mut self) {
        if let Some((plan, _)) = self.undo.take() {
            self.plan = plan;
            self.building = 0;
            self.room = None;
            self.message = "Löschung rückgängig gemacht.".into();
        }
    }
    fn add_room(&mut self) {
        let b = &mut self.plan.buildings[self.building];
        self.room = Some(b.rooms.len());
        self.page = Page::Room;
        b.rooms.push(Space::new(b.free_no()));
        self.message.clear();
    }
    fn add_building(&mut self) {
        self.building = self.plan.buildings.len();
        self.plan.buildings.push(Building::new(self.building + 1));
        self.room = None;
        self.message.clear();
    }
    pub(super) fn sidebar(&mut self, ctx: &egui::Context) {
        let colors = theme::palette(ctx.style().visuals.dark_mode);
        egui::SidePanel::left("plan-navigation")
            .exact_width(244.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(colors.side)
                    .inner_margin(Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 32.;
                ui.spacing_mut().item_spacing.y = 7.;
                heading(ui, "Gebäude");
                self.buildings(ui);
                ui.separator();
                if ui
                    .selectable_label(self.room.is_none(), "Projekt und Gebäude")
                    .clicked()
                {
                    self.room = None;
                }
                self.rooms(ui);
                if plain(ui, "+ Raum") {
                    self.add_room();
                }
            });
    }
    fn buildings(&mut self, ui: &mut Ui) {
        egui::ComboBox::from_id_salt("building")
            .width(208.)
            .truncate()
            .selected_text(&self.plan.buildings[self.building].name)
            .show_ui(ui, |ui| {
                for (i, b) in self.plan.buildings.iter().enumerate() {
                    if ui
                        .selectable_value(&mut self.building, i, &b.name)
                        .clicked()
                    {
                        self.room = None;
                    }
                }
            });
        if plain(ui, "+ Gebäude") {
            self.add_building();
        }
    }
    fn rooms(&mut self, ui: &mut Ui) {
        let b = &self.plan.buildings[self.building];
        quiet(ui, format!("Räume ({})", b.rooms.len()));
        let mut select = None;
        ScrollArea::vertical()
            .id_salt(("rooms", self.building))
            .max_height((ui.available_height() - 56.).max(40.))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, r) in b.rooms.iter().enumerate() {
                    let name = format!("{}  {}", r.no, r.name);
                    if ui
                        .add_sized(
                            [210., 32.],
                            egui::Button::new(&name)
                                .selected(self.room == Some(i))
                                .truncate(),
                        )
                        .on_hover_text(format!("{} · {}", r.level, r.name))
                        .clicked()
                    {
                        select = Some(i);
                    }
                }
            });
        if let Some(i) = select {
            self.room = Some(i);
            self.page = Page::Room;
        }
    }
    pub(super) fn workspace(&mut self, ctx: &egui::Context, rows: &[VdiRadiatorRow]) {
        let colors = theme::palette(ctx.style().visuals.dark_mode);
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(colors.ground)
                    .inner_margin(Margin::symmetric(24, 18)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(12., 12.);
                ScrollArea::vertical()
                    .id_salt(("editor", self.building, self.room, self.page as u8))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if !self.message.is_empty() {
                            ui.label(&self.message);
                        }
                        ui.push_id((self.building, self.room), |ui| {
                            if let Some(i) = self.room {
                                self.room_page(ui, i, rows);
                            } else {
                                self.building_page(ui);
                            }
                        });
                    });
            });
    }
    fn building_page(&mut self, ui: &mut Ui) {
        title(ui, "Projekt und Gebäude");
        field(ui, "Projektname", &mut self.plan.name, 395.);
        ui.separator();
        let b = &mut self.plan.buildings[self.building];
        ui.horizontal_wrapped(|ui| {
            field(ui, "Gebäudename", &mut b.name, 270.);
            field(ui, "Straße und Hausnummer", &mut b.street, 280.);
        });
        ui.horizontal_wrapped(|ui| {
            field(ui, "PLZ", &mut b.postal, 88.);
            field(ui, "Ort", &mut b.town, 226.);
            if b.proof.climate {
                stat(
                    ui,
                    "Außentemperatur",
                    format!("{} °C", number(b.outside, 2)),
                );
            } else {
                numeric(ui, "Außentemperatur", &mut b.outside, -100., 60., 1, " °C");
            }
        });
        super::eingabe::building(ui, b);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            stat(ui, "Räume", b.rooms.len().to_string());
            stat(
                ui,
                "Fläche",
                format!("{} m²", number(b.rooms.iter().map(Space::area).sum(), 2)),
            );
            stat(ui, "Summe Raumlasten", watts(b.demand()));
        });
        if primary(ui, "Raum anlegen") {
            self.add_room();
            return;
        }
        if !b.rooms.is_empty() {
            ui.label(network_text(b));
            zone_form(ui, b);
            overview(ui, b, &mut self.room);
            if self.room.is_some() {
                self.page = Page::Room;
            }
        }
        quiet(
            ui,
            "Raumlasten sind keine Gebäudeheizlast. Das Rohrnetz steht unter „Netz und Pumpe“.",
        );
        if self.plan.buildings.len() > 1 && plain(ui, "Gebäude entfernen") {
            self.remove_building();
        }
    }
    fn remove_building(&mut self) {
        let previous = self.plan.clone();
        self.plan.buildings.remove(self.building);
        self.undo = Some((previous, self.plan.clone()));
        self.building = 0;
        self.room = None;
    }
    fn room_page(&mut self, ui: &mut Ui, i: usize, rows: &[VdiRadiatorRow]) {
        let b = &self.plan.buildings[self.building];
        let room = &b.rooms[i];
        title(ui, &format!("{} · {}", room.no, room.name));
        metrics(ui, room, b.outside);
        let list = [
            (Page::Room, "Raum"),
            (Page::Parts, "Bauteile"),
            (Page::Load, "Verfahren"),
            (Page::Heat, "Heizflächen"),
            (Page::Select, "Auswahl"),
            (Page::Water, "Hydraulik"),
        ];
        if let Some(tab) = tabs(ui, &list, self.page) {
            self.page = tab;
        }
        let b = &mut self.plan.buildings[self.building];
        let r = &mut b.rooms[i];
        let action = match self.page {
            Page::Room => room_form(ui, r, b.outside),
            Page::Parts => parts_form(ui, r, b.outside),
            Page::Heat => heat_form(ui, r),
            Page::Load => {
                load(ui, r, b.outside);
                None
            }
            Page::Select => {
                select(ui, r, b.outside, rows);
                None
            }
            Page::Water => {
                water(ui, b, i);
                None
            }
        };
        if let Some(action) = action {
            self.apply(i, action);
        }
    }
    fn apply(&mut self, i: usize, action: Action) {
        let previous = self.plan.clone();
        let b = &mut self.plan.buildings[self.building];
        match action {
            Action::Copy => {
                let mut room = b.rooms[i].clone();
                room.no = b.free_no();
                room.name.push_str(" (Kopie)");
                self.room = Some(b.rooms.len());
                b.rooms.push(room);
                self.undo = None;
                return;
            }
            Action::Room => {
                b.rooms.remove(i);
                self.room = None;
            }
            Action::Part(k) => {
                b.rooms[i].parts.remove(k);
            }
            Action::Emitter(k) => {
                b.rooms[i].emitters.remove(k);
            }
        }
        self.undo = Some((previous, self.plan.clone()));
    }
}
enum Action {
    Copy,
    Room,
    Part(usize),
    Emitter(usize),
}
fn overview(ui: &mut Ui, b: &Building, select: &mut Option<usize>) {
    egui::Grid::new("list")
        .num_columns(4)
        .min_col_width(110.)
        .striped(true)
        .show(ui, |ui| {
            for label in ["Raum", "Geschoss", "Heizlast", "Bilanz"] {
                quiet(ui, label);
            }
            ui.end_row();
            for (i, r) in b.rooms.iter().enumerate() {
                if ui
                    .add(
                        egui::Button::new(format!("{} · {}", r.no, r.name))
                            .truncate()
                            .min_size(egui::vec2(195., 28.)),
                    )
                    .clicked()
                {
                    *select = Some(i);
                }
                ui.label(&r.level);
                ui.label(watts(r.demand(b.outside)));
                ui.label(r.balance(b.outside));
                ui.end_row();
            }
        });
}
fn room_form(ui: &mut Ui, r: &mut Space, outside: f64) -> Option<Action> {
    ui.horizontal_wrapped(|ui| {
        field(ui, "Geschoss", &mut r.level, 88.);
        field(ui, "Raum-Nr.", &mut r.no, 80.);
        field(ui, "Raumname", &mut r.name, 300.);
    });
    ui.horizontal_wrapped(|ui| {
        for (name, value) in [
            ("Länge", &mut r.length),
            ("Breite", &mut r.width),
            ("Höhe", &mut r.height),
        ] {
            numeric(ui, name, value, 0., 10000., 2, " m");
        }
        numeric(ui, "Raumtemperatur", &mut r.inside, -100., 100., 1, " °C");
        numeric(ui, "Luftwechsel", &mut r.air, 0., 10000., 2, " 1/h");
    });
    ui.separator();
    let mut manual = r.manual.is_some();
    if ui.checkbox(&mut manual, "Heizlast vorgeben").changed() {
        r.manual = manual.then_some(0.);
    }
    if let Some(q) = &mut r.manual {
        numeric(ui, "Heizlast", &mut *q, 0., 1e9, 0, " W");
        quiet(
            ui,
            "Die Vorgabe hat Vorrang. Änderungen an Bauteilen und Maßen ändern diesen Wert nicht.",
        );
    } else if r.design.method > 0 {
        ui.label(r.design.name());
    } else {
        quiet(
            ui,
            format!(
                "Überschlag bei {} °C außen. Maße und Nettoflächen unter „Bauteile“ ergänzen.",
                number(outside, 1)
            ),
        );
    }
    field(ui, "Nutzungseinheit", &mut r.unit, 240.);
    field(ui, "Notiz", &mut r.note, 545.);
    ui.horizontal(|ui| {
        if plain(ui, "Raum kopieren") {
            return Some(Action::Copy);
        }
        if plain(ui, "Raum entfernen") {
            return Some(Action::Room);
        }
        None
    })
    .inner
}
fn parts_form(ui: &mut Ui, r: &mut Space, outside: f64) -> Option<Action> {
    quiet(
        ui,
        "Nettoflächen eintragen. Fenster und Türen vorab von der Wandfläche abziehen.",
    );
    let mut selected = None;
    ui.horizontal_wrapped(|ui| {
        for label in [
            "Außenwand",
            "Fenster",
            "Tür",
            "Dach",
            "Decke",
            "Boden",
            "Innenwand",
        ] {
            if plain(ui, label) {
                r.parts.push(Part {
                    detail: Default::default(),
                    internal: false,
                    name: label.into(),
                    area: 0.,
                    u: 0.,
                    boundary: Default::default(),
                    adjacent: None,
                });
            }
        }
    });
    if r.manual.is_some() {
        ui.label("Die manuelle Heizlast ist aktiv.");
    }
    for (i, p) in r.parts.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            if part_row(ui, p, r.design.method) {
                selected = Some(Action::Part(i));
            }
        });
    }
    ui.separator();
    ui.horizontal(|ui| {
        stat(ui, "Transmission", watts(Some(r.transmission(outside))));
        stat(ui, "Lüftung", watts(Some(r.ventilation(outside))));
    });
    if r.design.method == 0 {
        quiet(
            ui,
            "Überschlag aus U-Wert, Nettofläche und Temperaturdifferenz plus Luftwechsel. Keine Zuschläge für Wärmebrücken oder Wiederaufheizung.",
        );
    }
    selected
}
fn part_row(ui: &mut Ui, p: &mut Part, mode: u8) -> bool {
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        field(ui, "Bauteil", &mut p.name, 125.);
        numeric(ui, "Nettofläche", &mut p.area, 0., 1e7, 2, " m²");
        numeric(ui, "U-Wert", &mut p.u, 0., 100., 3, " W/(m²·K)");
        if mode > 0 {
            boundary(ui, p, mode);
        } else {
            let mut other = p.adjacent.is_some();
            if ui.checkbox(&mut other, "Nebenraum").changed() {
                p.adjacent = other.then_some(15.);
            }
            if let Some(t) = &mut p.adjacent {
                numeric(ui, "Angrenzend", t, -100., 100., 1, " °C");
            }
        }
        plain(ui, "Entfernen")
    })
    .inner
}
fn heat_form(ui: &mut Ui, r: &mut Space) -> Option<Action> {
    quiet(
        ui,
        "Leistung je Stück bei den angegebenen Temperaturen eintragen. Bei Temperaturänderungen die Leistung selbst anpassen.",
    );
    ui.horizontal_wrapped(|ui| {
        for k in ["Heizkörper", "Fußboden", "Wandheizung", "Deckenheizung"] {
            if plain(ui, k) {
                r.emitters.push(Emitter::new(k));
            }
        }
    });
    let mut selected = None;
    for (i, e) in r.emitters.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            if emitter_row(ui, e, r.inside) {
                selected = Some(Action::Emitter(i));
            }
        });
    }
    selected
}
fn emitter_row(ui: &mut Ui, e: &mut Emitter, inside: f64) -> bool {
    let mut remove = false;
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        if e.design_inside.is_some() {
            ui.label(&e.name);
        } else {
            field(ui, &e.kind, &mut e.name, 180.);
        }
        ui.vertical(|ui| {
            quiet(ui, "Stück");
            ui.add_sized(
                [60., 32.],
                egui::DragValue::new(&mut e.quantity).range(1..=1000),
            );
        });
        if e.design_inside.is_some() {
            stat(ui, "Leistung je Stück", watts(Some(e.watts)));
        } else {
            numeric(ui, "Leistung je Stück", &mut e.watts, 0., 1e9, 1, " W");
        }
        if e.kind != "Heizkörper" {
            numeric(ui, "Fläche", &mut e.area, 0., 1e7, 2, " m²");
            numeric(ui, "Rohrlänge", &mut e.length, 0., 1e6, 1, " m");
        }
        if plain(ui, "Entfernen") {
            remove = true;
        }
    });
    emitter_temperatures(ui, e, inside);
    remove
}
fn emitter_temperatures(ui: &mut Ui, e: &mut Emitter, inside: f64) {
    ui.horizontal_wrapped(|ui| {
        if let Some(t) = e.design_inside {
            ui.label(format!(
                "Auswahl bei {} / {} / {} °C",
                number(e.flow, 1),
                number(e.back, 1),
                number(t, 1)
            ));
        } else {
            numeric(ui, "Vorlauf", &mut e.flow, 0., 150., 1, " °C");
            numeric(ui, "Rücklauf", &mut e.back, 0., 150., 1, " °C");
        }
        if e.usable(inside) {
            stat(
                ui,
                "Leistung gesamt",
                watts((e.watts > 0.).then(|| e.power())),
            );
        } else {
            quiet(
                ui,
                if e.design_inside.is_some() {
                    "Raumtemperatur geändert. Katalogauswahl erneuern."
                } else {
                    "Vorlauf > Rücklauf > Raumtemperatur erforderlich."
                },
            );
        }
    });
}
fn boundary(ui: &mut Ui, p: &mut Part, mode: u8) {
    let b = &mut p.boundary;
    numeric(ui, "ΔU Wärmebrücke", &mut b.bridge, 0., 5., 3, " W/(m²·K)");
    if mode == 1 {
        let labels = [
            "Außenluft",
            "Unbeheizt / andere Einheit",
            "Erdreich",
            "Beheizt",
        ];
        egui::ComboBox::from_id_salt("grenze")
            .selected_text(labels[b.group as usize])
            .show_ui(ui, |ui| {
                for (j, s) in labels.iter().enumerate() {
                    ui.selectable_value(&mut b.group, j as u8, *s);
                }
            });
        if b.group == 3 {
            numeric(
                ui,
                "Angrenzend",
                p.adjacent.get_or_insert(15.),
                -100.,
                100.,
                1,
                " °C",
            );
        }
        ui.checkbox(&mut b.interior, "Innenmaß vertikale Außenwand");
    } else {
        super::eingabe::part(ui, p);
        if p.detail.kind != 0 {
            return;
        }
        let b = &mut p.boundary;
        ui.checkbox(&mut p.internal, "Innerhalb des Gebäudes");
        numeric(ui, "Temperaturfaktor", &mut b.factor, -5., 5., 3, "");
        numeric(ui, "U-Korrekturfaktor", &mut b.correction, 0., 5., 3, "");
    }
}
fn load(ui: &mut Ui, r: &mut Space, outside: f64) {
    if r.manual.is_some() {
        ui.label(
            "Die vorgegebene Heizlast gilt. Zum Rechnen unter „Raum“ die Vorgabe ausschalten.",
        );
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (id, name) in [(0, "Überschlag"), (1, "Vereinfacht"), (2, "Detailliert")] {
            if ui
                .selectable_value(&mut r.design.method, id, name)
                .changed()
            {
                r.design.checked = false;
            }
        }
    });
    let d = &mut r.design;
    match d.method {
        0 => {
            quiet(ui, "Nettoflächen und U-Werte unter „Bauteile“ ergänzen.");
            return;
        }
        1 => quiet(
            ui,
            "DIN EN 12831-1, Abschnitt 7 · Bestandsräume. Außenmaße und angrenzende Bereiche prüfen. Für umfangreiche Maßnahmen ist das Standardverfahren erforderlich.",
        ),
        _ => {
            quiet(
                ui,
                "DIN EN 12831-1, Abschnitt 6 · Raumrechnung mit Lüftungszone oder vorgegebenem Hüllstrom. Unter „Bauteile“ die wirksamen Faktoren einschließlich Erdreich und Nachbarräumen eintragen.",
            );
            room_zone(ui, &mut r.air_data);
            air_inputs(ui, d, r.air_data.zone == 0);
        }
    }
    ui.horizontal_wrapped(|ui| {
        numeric(ui, "Wiederaufheizung", &mut d.boost, 0., 1e6, 0, " W");
        numeric(ui, "Mindestluftwechsel", &mut r.air, 0., 10000., 2, " 1/h");
    });
    ui.checkbox(
        &mut d.checked,
        "Berechnung mit den eingegebenen Randbedingungen aktivieren",
    );
    ui.horizontal_wrapped(|ui| {
        stat(ui, "Transmission", watts(Some(r.transmission(outside))));
        stat(ui, "Lüftung", watts(Some(r.ventilation(outside))));
        stat(ui, "Raumlast", watts(r.demand(outside)));
    });
    if r.demand(outside).is_none() {
        quiet(
            ui,
            "Aktivierung, Raummaße, Außentemperatur und Bauteile prüfen.",
        );
    }
}
fn air_inputs(ui: &mut Ui, d: &mut technik::Design, manual: bool) {
    if manual {
        numeric(ui, "Hülle", &mut d.envelope, 0., 1e6, 2, " m³/h");
    }
    ui.horizontal_wrapped(|ui| {
        for (label, x) in [
            ("Öffnungen", &mut d.openings),
            ("Zuluft", &mut d.supply),
            ("Überströmung", &mut d.transfer),
            ("Abluft", &mut d.exhaust),
            ("Verbrennung", &mut d.combustion),
        ] {
            numeric(ui, label, x, 0., 1e6, 2, " m³/h");
        }
    });
    ui.horizontal_wrapped(|ui| {
        numeric(
            ui,
            "Zulufttemperatur",
            &mut d.supply_c,
            -100.,
            100.,
            1,
            " °C",
        );
        numeric(
            ui,
            "Überströmtemperatur",
            &mut d.transfer_c,
            -100.,
            100.,
            1,
            " °C",
        );
        numeric(
            ui,
            "Lufttemperaturkorrektur",
            &mut d.air_offset,
            -100.,
            100.,
            1,
            " K",
        );
    });
}
fn search_fields(ui: &mut Ui, s: &mut technik::Search) {
    ui.horizontal_wrapped(|ui| {
        numeric(ui, "Vorlauf", &mut s.flow, 0., 150., 1, " °C");
        numeric(ui, "Rücklauf", &mut s.back, 0., 150., 1, " °C");
        numeric(ui, "Reserve", &mut s.margin, 0., 100., 1, " %");
        ui.vertical(|ui| {
            quiet(ui, "Anzahl");
            ui.add(egui::DragValue::new(&mut s.count).range(1..=1000));
        });
    });
    ui.horizontal_wrapped(|ui| {
        for (name, v) in [
            ("Max. Länge", &mut s.width),
            ("Max. Höhe", &mut s.height),
            ("Max. Tiefe", &mut s.depth),
        ] {
            numeric(ui, name, v, 1., 10000., 0, " mm");
        }
        field(ui, "Typ oder Kennung", &mut s.filter, 140.);
    });
}
fn select(ui: &mut Ui, r: &mut Space, outside: f64, rows: &[VdiRadiatorRow]) {
    let Some(load) = r.demand(outside) else {
        quiet(ui, "Zuerst die Raumheizlast ermitteln.");
        return;
    };
    if rows.is_empty() {
        quiet(
            ui,
            "Kein Katalog geladen. Ordner Stamm neben dbr.exe prüfen.",
        );
        return;
    }
    let existing = if r.emitters.is_empty() {
        0.
    } else if let Some(p) = r.power() {
        p
    } else {
        quiet(ui, "Offene Heizflächen ergänzen oder entfernen.");
        return;
    };
    let target = load - existing;
    if target <= 0. {
        quiet(ui, "Die Raumlast ist gedeckt.");
        return;
    }
    heading(ui, "Heizkörper für die Restlast");
    search_fields(ui, &mut r.search);
    let s = &r.search;
    if !(s.flow > s.back && s.back > r.inside) {
        quiet(ui, "Vorlauf > Rücklauf > Raumtemperatur erforderlich.");
        return;
    }
    quiet(
        ui,
        format!(
            "Restlast {} · Kleinste ausreichende Leistung mit gelisteter Baulänge. Anschluss und Verfügbarkeit prüfen.",
            watts(Some(target))
        ),
    );
    let choice = ui.ctx().memory_mut(|mem| {
        let id = ui.id().with("vdi-vorschlag");
        let key = (s.clone(), r.inside, target, rows.len());
        type Cache = ((technik::Search, f64, f64, usize), Option<Emitter>);
        let entry = mem.data.get_temp_mut_or_insert_with::<Cache>(id, || {
            (key.clone(), s.find(rows, r.inside, target))
        });
        if entry.0 != key {
            *entry = (key, s.find(rows, r.inside, target));
        }
        entry.1.clone()
    });
    if let Some(e) = choice {
        ui.label(format!(
            "{} · {} × {}",
            e.name,
            e.quantity,
            watts(Some(e.watts))
        ));
        if primary(ui, "Heizkörper übernehmen") {
            r.emitters.push(e);
        }
    } else {
        ui.label("Kein passender Heizkörper. Maße, Anzahl, Filter und Temperaturen prüfen.");
    }
}
pub(super) fn network_text(b: &Building) -> String {
    if b.mesh.active {
        return super::verbund::summary(b);
    }
    if b.plant.active {
        return super::kreise::summary(b);
    }
    b.calculate()
        .map_or_else(|e| format!("Hydraulik offen · {e}"), |net| net.text())
}
pub(super) fn water(ui: &mut Ui, b: &mut Building, i: usize) {
    if b.mesh.active {
        super::verbund::space(ui, b, i);
        return;
    }
    if b.plant.active {
        super::kreise::station(ui, b, i);
        return;
    }
    quiet(
        ui,
        "Zweirohrnetz · Wasser bei ca. 40 °C. Gemeinsame Druckverluste bei Gesamtstrom eintragen. Je Stück ein eigener Kreis.",
    );
    numeric(
        ui,
        "Gemeinsamer Druckverlust",
        &mut b.common,
        0.,
        1e5,
        2,
        " kPa",
    );
    let r = &mut b.rooms[i];
    let Some(ratio) = r.share(b.outside) else {
        quiet(
            ui,
            "Raumlast und Heizleistungen prüfen. Bei Unterdeckung bleibt die Hydraulik offen.",
        );
        return;
    };
    for (j, e) in r.emitters.iter_mut().enumerate() {
        ui.push_id(j, |ui| {
            ui.separator();
            ui.label(format!("{} × {} {}", e.quantity, e.kind, e.name));
            branch_input(ui, &mut e.branch);
            super::eingabe::link(ui, e);
            if let Some(c) = e.circuit(ratio) {
                ui.label(format!(
                    "Je Kreis {} l/h · Mindestdruck im Zweig {} kPa",
                    number(c.liters, 2),
                    number(c.required(), 2)
                ));
            } else {
                quiet(ui, "Rohrlänge ergänzen.");
            }
        });
    }
    ui.separator();
    ui.label(network_text(b));
    if let Some(net) = b.network() {
        ui.label(net.selection());
        for e in &b.rooms[i].emitters {
            if let Some(c) = e.circuit(ratio) {
                ui.label(format!("{} {} · {}", e.kind, e.name, net.component(e, &c)));
            }
        }
    }
    quiet(
        ui,
        "Sollwerte bei proportionaler Lastaufteilung. Ventilkennlinie, zulässigen Differenzdruck und Pumpenkennlinie separat prüfen.",
    );
}
fn branch_input(ui: &mut Ui, b: &mut technik::Branch) {
    ui.horizontal_wrapped(|ui| {
        numeric(ui, "Anbindung VL + RL", &mut b.pipe, 0., 1e5, 2, " m");
        numeric(ui, "Innen-Ø", &mut b.bore, 1., 1000., 2, " mm");
        numeric(ui, "Rauheit", &mut b.rough, 0., 1., 3, " mm");
        numeric(ui, "Summe ζ", &mut b.zeta, 0., 1e5, 2, "");
        numeric(ui, "Weitere Verluste", &mut b.fixed, 0., 1e5, 2, " kPa");
        numeric(ui, "Ventil mind.", &mut b.valve, 0.1, 1000., 2, " kPa");
    });
}
fn room_zone(ui: &mut Ui, a: &mut zonen::Air) {
    ui.horizontal_wrapped(|ui| {
        quiet(ui, "Lüftungszone (0 = Hüllstrom vorgeben)");
        ui.add(egui::DragValue::new(&mut a.zone));
        if a.zone != 0 {
            numeric(ui, "Hüllfläche", &mut a.surface, 0., 1e7, 2, " m²");
            numeric(ui, "ALD Auslegung", &mut a.vent, 0., 1e6, 2, " m³/h");
            ui.checkbox(&mut a.simultaneous, "Gleichzeitig aufheizen");
        }
    });
    if a.zone != 0 {
        ui.label(a.text());
    }
}
fn zone_form(ui: &mut Ui, b: &mut Building) {
    quiet(ui, b.zone_text());
    let ids: std::collections::BTreeSet<_> = b
        .rooms
        .iter()
        .map(|r| r.air_data.zone)
        .filter(|&id| id != 0)
        .collect();
    for id in ids {
        let z = b.zones.entry(id).or_default();
        ui.push_id(id, |ui| {
            heading(ui, &format!("Lüftungszone {id}"));
            ui.horizontal_wrapped(|ui| {
                numeric(
                    ui,
                    "Luftdurchlässigkeit q50",
                    &mut z.permeability,
                    0.,
                    1000.,
                    3,
                    " m³/(h·m²)",
                );
                numeric(ui, "Volumenstromfaktor", &mut z.coefficient, 0., 1., 3, "");
                numeric(ui, "ALD bei 50 Pa", &mut z.vent50, 0., 1e6, 2, " m³/h");
                ui.checkbox(&mut z.single_face, "Eine Fassade");
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zone_input_and_invalid_selection() {
        let mut b = Building::new(1);
        let mut r = Space::new("1".into());
        r.air_data.zone = 1;
        r.design.method = 2;
        b.rooms.push(r);
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                zone_form(ui, &mut b);
                assert!(b.zones.contains_key(&1));
                let r = &mut b.rooms[0];
                load(ui, r, -10.);
                r.manual = Some(500.);
                select(ui, r, -10., &[]);
                let mut e = Emitter::new("Heizkörper");
                e.design_inside = Some(22.);
                assert!(!e.usable(r.inside));
                emitter_temperatures(ui, &mut e, r.inside);
            });
        });
    }
}
