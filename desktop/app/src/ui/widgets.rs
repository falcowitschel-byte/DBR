//! Bausteine: Zeichen, Logo, Knöpfe, Reiter, Seitenkopf, Tabellen.

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Id, Label, Layout, Margin, Painter, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
    WidgetType, pos2, text::LayoutJob, text::TextFormat, vec2,
};

use super::icons::{self, Zug};
use super::theme::{
    self, CLICK_HEIGHT, FOCUS, LINE, LOGO_SHAPE, LOGO_TILE, RADIUS, SMALL, TEXT, TITLE, bold,
    colors, regular,
};
use crate::report::de_num;

/// Lesbare Zeilenlänge für Sätze.
const TEXT_WIDTH: f32 = 600.0;
const LINE_HEIGHT: f32 = 20.0;
const ICON: f32 = 18.0;
/// Strichstärke im 24er-Raster.
const ICON_LINE: f32 = 1.7;

/// Deutsche Zahl mit Tausenderpunkt und Dezimalkomma, ohne „-0“.
pub fn number(value: f64, decimals: usize) -> String {
    let rounds_to_zero = value.abs() < 0.5 * 10f64.powi(-(decimals as i32));
    de_num(if rounds_to_zero { 0.0 } else { value }, decimals)
}

/// Dezimalkomma in Texten des Rechenkerns („60.9 kg/h“).
pub fn decimal_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let digit = |index: Option<usize>| {
        index
            .and_then(|index| chars.get(index))
            .is_some_and(char::is_ascii_digit)
    };
    chars
        .iter()
        .enumerate()
        .map(|(index, &character)| {
            let decimal = character == '.' && digit(index.checked_sub(1)) && digit(Some(index + 1));
            if decimal { ',' } else { character }
        })
        .collect()
}

/// Eingabe mit Komma oder Punkt als Dezimalzeichen.
pub fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let plain = if text.contains(',') {
        text.replace('.', "").replace(',', ".")
    } else {
        text.to_owned()
    };
    plain.parse().ok().filter(|value: &f64| value.is_finite())
}

/// Zeichnet ein Icon aus dem 24er-Raster mit runden Enden.
pub fn paint_icon(painter: &Painter, rect: Rect, icon: &[Zug], color: Color32) {
    let scale = rect.width() / 24.0;
    let stroke = Stroke::new(ICON_LINE * scale, color);
    for (closed, points) in icon {
        let points: Vec<Pos2> = points
            .iter()
            .map(|[x, y]| rect.min + vec2(*x, *y) * scale)
            .collect();
        if *closed {
            painter.add(Shape::closed_line(points, stroke));
        } else {
            for end in points.first().into_iter().chain(points.last()) {
                painter.circle_filled(*end, stroke.width / 2.0, color);
            }
            painter.add(Shape::line(points, stroke));
        }
    }
}

pub fn icon(ui: &mut Ui, icon: &[Zug], size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
    response
}

/// Gliederheizkörper wie marke/logo (Raster 128), klein mit vier statt fünf
/// Gliedern.
pub fn logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let scale = size / 128.0;
    let block = |x: f32, y: f32, width: f32, height: f32| {
        Rect::from_min_size(rect.min + vec2(x, y) * scale, vec2(width, height) * scale)
    };
    let radius = |units: f32| CornerRadius::same((units * scale).round() as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius(22.0), LOGO_TILE);
    for y in [37.0, 81.0] {
        painter.rect_filled(block(13.0, y, 102.0, 10.0), radius(4.0), LOGO_SHAPE);
    }
    let (count, start, step, width) = if size < 48.0 {
        (4u8, 17.0, 25.0, 19.0)
    } else {
        (5u8, 18.0, 19.0, 16.0)
    };
    for index in 0..count {
        let x = start + f32::from(index) * step;
        painter.rect_filled(block(x, 25.0, width, 78.0), radius(width / 2.0), LOGO_SHAPE);
    }
}

/// Rahmen in der Akzentfarbe, bei randlosen Zeilen innen.
fn focus_ring(ui: &Ui, response: &Response, kind: StrokeKind) {
    if response.has_focus() {
        let line = Stroke::new(FOCUS, colors(ui).accent);
        ui.painter().rect_stroke(response.rect, RADIUS, line, kind);
    }
}

fn describe(response: &Response, kind: WidgetType, text: &str) {
    response.widget_info(|| WidgetInfo::labeled(kind, true, text));
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// Der eine nächste Schritt, violett gefüllt.
    Primary,
    /// Alles andere, nur mit Rand.
    Plain,
}

pub fn button(ui: &mut Ui, icon: Option<&[Zug]>, text: &str, kind: ButtonKind) -> Response {
    let colors = colors(ui);
    let primary = kind == ButtonKind::Primary;
    let ink = if primary {
        colors.on_accent
    } else {
        colors.text
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), regular(TEXT), ink);
    let icon_width = if icon.is_some() { ICON + 7.0 } else { 0.0 };
    let size = vec2(galley.size().x + icon_width + 24.0, CLICK_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    describe(&response, WidgetType::Button, text);
    let (fill, line) = match (primary, response.hovered()) {
        (true, false) => (colors.accent, colors.accent),
        (true, true) => (colors.accent_hover, colors.accent_hover),
        (false, false) => (colors.ground, colors.divider),
        (false, true) => (colors.hover, colors.divider),
    };
    let painter = ui.painter();
    let line = Stroke::new(LINE, line);
    painter.rect(rect, RADIUS, fill, line, StrokeKind::Inside);
    let mut x = rect.left() + 12.0;
    if let Some(icon) = icon {
        let center = pos2(x + ICON / 2.0, rect.center().y);
        let place = Rect::from_center_size(center, Vec2::splat(ICON));
        paint_icon(painter, place, icon, ink);
        x += icon_width;
    }
    let text_at = pos2(x, rect.center().y - galley.size().y / 2.0);
    painter.galley(text_at, galley, ink);
    focus_ring(ui, &response, StrokeKind::Outside);
    response
}

/// Zeile der linken Leiste: Name, Wert und Zeichen. Der Name bricht um.
pub struct ListRow<'a> {
    pub id: Id,
    pub name: &'a str,
    pub value: &'a str,
    pub icon: Option<(&'static [Zug], Color32)>,
    pub selected: bool,
}

/// Abstand der linken Leiste zum Fensterrand.
pub const SIDE_MARGIN: f32 = 16.0;

pub fn list_row(ui: &mut Ui, row: &ListRow<'_>) -> Response {
    let colors = colors(ui);
    let width = ui.available_width();
    let (font, value_ink) = if row.selected {
        (bold(TEXT), colors.text)
    } else {
        (regular(TEXT), colors.quiet)
    };
    let painter = ui.painter();
    let value = painter.layout_no_wrap(row.value.to_owned(), font.clone(), value_ink);
    let icon_width = if row.icon.is_some() { ICON + 9.0 } else { 0.0 };
    let name = painter.layout(
        row.name.to_owned(),
        font,
        colors.text,
        width - 2.0 * SIDE_MARGIN - value.size().x - icon_width - 8.0,
    );
    let height = (name.size().y + 12.0).max(CLICK_HEIGHT);
    let (_, rect) = ui.allocate_space(vec2(width, height));
    let response = ui.interact(rect, row.id, Sense::click());
    describe(&response, WidgetType::SelectableLabel, row.name);
    let fill = if row.selected || response.hovered() {
        colors.hover
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0, fill);
    if row.selected {
        let mark = Rect::from_min_size(rect.min, vec2(3.0, height));
        painter.rect_filled(mark, 0, colors.accent);
    }
    let middle = rect.center().y;
    let right = rect.right() - SIDE_MARGIN;
    let name_at = pos2(rect.left() + SIDE_MARGIN, middle - name.size().y / 2.0);
    painter.galley(name_at, name, colors.text);
    let value_at = pos2(
        right - icon_width - value.size().x,
        middle - value.size().y / 2.0,
    );
    painter.galley(value_at, value, value_ink);
    if let Some((icon, color)) = row.icon {
        let center = pos2(right - ICON / 2.0, middle);
        let place = Rect::from_center_size(center, Vec2::splat(ICON));
        paint_icon(painter, place, icon, color);
    }
    focus_ring(ui, &response, StrokeKind::Inside);
    response
}

pub const TAB_HEIGHT: f32 = 38.0;

fn draw_tab(ui: &mut Ui, text: &str, chosen: bool) -> Response {
    let colors = colors(ui);
    // Platz immer für die fette Schrift, sonst rücken die Nachbarn.
    let layout = |font, ink| ui.painter().layout_no_wrap(text.to_owned(), font, ink);
    let wide = layout(bold(TEXT), colors.text);
    let size = vec2(wide.size().x, TAB_HEIGHT);
    let narrow = layout(regular(TEXT), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    describe(&response, WidgetType::SelectableLabel, text);
    let galley = if chosen { wide } else { narrow };
    let ink = if chosen || response.hovered() {
        colors.text
    } else {
        colors.quiet
    };
    let painter = ui.painter();
    let text_at = pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    painter.galley(text_at, galley, ink);
    if chosen {
        let mark = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max);
        painter.rect_filled(mark, 0, colors.accent);
    }
    focus_ring(ui, &response, StrokeKind::Outside);
    response
}

/// Textreiter über einer durchgehenden Linie. Liefert den angeklickten Reiter.
pub fn tabs<T: Copy + PartialEq>(ui: &mut Ui, tabs: &[(T, &str)], active: T) -> Option<T> {
    let colors = colors(ui);
    let mut clicked = None;
    let line = ui.painter().add(Shape::Noop);
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 22.0;
        for (tab, text) in tabs {
            let chosen = *tab == active;
            let response = draw_tab(ui, text, chosen);
            if response.clicked() {
                clicked = Some(*tab);
            }
        }
    });
    let stroke = Stroke::new(LINE, colors.divider);
    let y = row.response.rect.bottom() - LINE / 2.0;
    let full = ui.max_rect().x_range();
    ui.painter().set(line, Shape::hline(full, y, stroke));
    clicked
}

/// Inhalt einer Seite oder eines Reiters mit gleichmäßigen Abständen.
pub fn content(ui: &mut Ui, show: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 16.0);
        show(ui);
    });
}

/// Abgesetzte Fläche für Startseite und Meldungen.
pub fn card(ui: &mut Ui, show: impl FnOnce(&mut Ui)) {
    let colors = colors(ui);
    Frame::new()
        .fill(colors.ground)
        .stroke(Stroke::new(LINE, colors.divider))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui, show);
        });
}

/// Seitenkopf: links Titel und Eckdaten, rechts das Urteil zum ganzen Projekt
/// und bei Bedarf ein Knopf. Liefert, ob er angeklickt wurde.
pub fn page_head(
    ui: &mut Ui,
    (title, facts): (&str, &str),
    (verdict, ink, text): (&str, Color32, &str),
    action: Option<&str>,
) -> bool {
    const GAP: f32 = 24.0;
    let quiet_ink = colors(ui).quiet;
    let total = ui.available_width();
    let limit = (total * 0.55).min(460.0);
    let painter = ui.painter();
    let verdict = painter.layout(verdict.to_owned(), bold(TEXT), ink, limit);
    let text = painter.layout(text.to_owned(), regular(TEXT), quiet_ink, limit);
    // Der Block endet am rechten Rand, sein Text beginnt an einer Kante.
    let width = verdict.size().x.max(text.size().x).ceil() + 1.0;
    let mut clicked = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let left = vec2(total - width - GAP, 0.0);
        ui.allocate_ui_with_layout(left, Layout::top_down(Align::Min), |ui| {
            ui.set_width(left.x);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).font(bold(TITLE)));
            ui.label(RichText::new(facts).color(quiet_ink));
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(4.0);
            ui.label(verdict);
            ui.label(text);
            if let Some(action) = action {
                ui.add_space(8.0);
                clicked = button(ui, Some(icons::OEFFNEN), action, ButtonKind::Primary).clicked();
            }
        });
    });
    clicked
}

/// Zeichen, fetter Anfang, Erklärung in lesbarer Zeilenlänge.
pub fn notice(ui: &mut Ui, shape: &[Zug], color: Color32, title: &str, text: &str) {
    let ink = colors(ui).text;
    ui.horizontal_top(|ui| {
        icon(ui, shape, ICON, color);
        ui.add_space(2.0);
        let format = |font_id| TextFormat {
            font_id,
            color: ink,
            line_height: Some(LINE_HEIGHT),
            ..Default::default()
        };
        let mut job = LayoutJob::default();
        job.append(title, 0.0, format(bold(TEXT)));
        job.append(&format!(" {text}"), 0.0, format(regular(TEXT)));
        let width = ui.available_width().min(TEXT_WIDTH);
        ui.allocate_ui(vec2(width, 0.0), |ui| ui.add(Label::new(job).wrap()));
    });
}

pub fn quiet(ui: &mut Ui, text: impl Into<String>) {
    let color = colors(ui).quiet;
    let width = ui.available_width().min(TEXT_WIDTH);
    ui.allocate_ui(vec2(width, 0.0), |ui| {
        ui.add(
            Label::new(
                RichText::new(text)
                    .color(color)
                    .line_height(Some(LINE_HEIGHT)),
            )
            .wrap(),
        );
    });
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(15.0)));
}

pub const BAR_HEIGHT: f32 = 10.0;

/// Zwei Balken im selben Maßstab: erforderliche und höchstens mögliche Leistung.
pub fn load_bars(ui: &mut Ui, required_w: f64, possible_w: f64) {
    let colors = colors(ui);
    let label_width = 130.0;
    let value_width = 76.0;
    let total = ui.available_width().min(TEXT_WIDTH);
    let full = total - label_width - value_width;
    let share = (possible_w / required_w).clamp(0.0, 1.0) as f32;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for (label, value, share, color) in [
            ("Erforderlich", required_w, 1.0, colors.accent),
            ("Höchstens möglich", possible_w, share, colors.blocked),
        ] {
            let (row, _) = ui.allocate_exact_size(vec2(total, 21.0), Sense::hover());
            let middle = row.center().y;
            let start = pos2(row.left() + label_width, middle - BAR_HEIGHT / 2.0);
            let bar = Rect::from_min_size(start, vec2((full * share).max(4.0), BAR_HEIGHT));
            let painter = ui.painter();
            let write = |x: f32, text: &str, font| {
                let anchor = egui::Align2::LEFT_CENTER;
                painter.text(pos2(x, middle), anchor, text, font, colors.text);
            };
            write(row.left(), label, regular(TEXT));
            painter.rect_filled(bar, 0, color);
            let watts = format!("{} W", number(value, 0));
            write(start.x + full + 12.0, &watts, bold(TEXT));
        }
    });
}

/// Spalte einer Tabelle. Zahlen stehen rechts.
#[derive(Clone, Copy)]
pub struct Column<'a> {
    pub title: &'a str,
    /// Anteil an der Tabellenbreite.
    pub share: f32,
    pub numeric: bool,
}

pub const fn text_column(title: &str, share: f32) -> Column<'_> {
    Column {
        title,
        share,
        numeric: false,
    }
}

pub const fn number_column(title: &str, share: f32) -> Column<'_> {
    Column {
        title,
        share,
        numeric: true,
    }
}

#[derive(Clone)]
pub struct Cell {
    pub text: String,
    pub color: Option<Color32>,
}

impl<T: Into<String>> From<T> for Cell {
    fn from(text: T) -> Self {
        Self {
            text: text.into(),
            color: None,
        }
    }
}

/// Zeichnet eine Zeile und liefert ihre Fläche.
fn table_row(
    ui: &mut Ui,
    columns: &[Column<'_>],
    width: f32,
    cells: Vec<RichText>,
    selectable: bool,
) -> Rect {
    let total: f32 = columns.iter().map(|column| column.share).sum();
    let origin = ui.cursor().min;
    let (gap, pad) = (6.0, 8.0);
    let last = columns.len() - 1;
    let mut x = origin.x;
    let mut height: f32 = 0.0;
    for (index, (column, cell)) in columns.iter().zip(cells).enumerate() {
        let column_width = width * column.share / total;
        // Außen schließt der Text mit den Linien ab.
        let left = if index == 0 { 0.0 } else { gap };
        let right = if index == last { 0.0 } else { gap };
        let rect = Rect::from_min_size(
            pos2(x + left, origin.y + pad),
            vec2(column_width - left - right, 0.0),
        );
        let align = if column.numeric {
            Align::Max
        } else {
            Align::Min
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(index)
                .max_rect(rect)
                .layout(Layout::top_down(align)),
        );
        child.add(Label::new(cell).wrap().selectable(selectable));
        height = height.max(child.min_rect().height());
        x += column_width;
    }
    ui.allocate_space(vec2(width, height + 2.0 * pad)).1
}

fn row_divider(ui: &Ui, rect: Rect) {
    let line = Stroke::new(LINE, colors(ui).divider);
    ui.painter().hline(rect.x_range(), rect.top(), line);
}

fn table_header(ui: &mut Ui, columns: &[Column<'_>], width: f32) {
    let quiet = colors(ui).quiet;
    let titles = columns
        .iter()
        .map(|column| {
            RichText::new(column.title)
                .font(regular(SMALL))
                .color(quiet)
        })
        .collect();
    table_row(ui, columns, width, titles, true);
}

fn cell_texts(row: Vec<Cell>, ink: Color32) -> Vec<RichText> {
    row.into_iter()
        .map(|cell| RichText::new(cell.text).color(cell.color.unwrap_or(ink)))
        .collect()
}

/// Tabelle mit fester Breite. Lange Texte brechen in ihrer Spalte um.
pub fn table(ui: &mut Ui, columns: &[Column<'_>], width: f32, rows: Vec<Vec<Cell>>) {
    let ink = colors(ui).text;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let titled = columns.iter().any(|column| !column.title.is_empty());
        if titled {
            table_header(ui, columns, width);
        }
        for (index, row) in rows.into_iter().enumerate() {
            let rect = table_row(ui, columns, width, cell_texts(row, ink), true);
            if titled || index > 0 {
                row_divider(ui, rect);
            }
        }
    });
}

/// Tabelle, deren Zeilen sich anklicken lassen. Liefert die gewählte Zeile.
pub fn link_table(
    ui: &mut Ui,
    columns: &[Column<'_>],
    width: f32,
    rows: Vec<Vec<Cell>>,
) -> Option<usize> {
    let colors = colors(ui);
    let mut clicked = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        table_header(ui, columns, width);
        for (index, row) in rows.into_iter().enumerate() {
            let name = row[0].text.clone();
            let background = ui.painter().add(Shape::Noop);
            let rect = table_row(ui, columns, width, cell_texts(row, colors.text), false);
            let id = ui.make_persistent_id(("tabellenzeile", index));
            let response = ui.interact(rect, id, Sense::click());
            describe(&response, WidgetType::Link, &name);
            if response.hovered() {
                let fill = Shape::rect_filled(rect.expand2(vec2(6.0, 0.0)), 0, colors.hover);
                ui.painter().set(background, fill);
            }
            row_divider(ui, rect);
            focus_ring(ui, &response, StrokeKind::Inside);
            if response.clicked() {
                clicked = Some(index);
            }
        }
    });
    clicked
}

pub type Pairs = Vec<(String, String)>;

pub fn pair(key: &str, value: impl Into<String>) -> (String, String) {
    (key.to_owned(), value.into())
}

/// Bezeichnung links, Wert rechtsbündig.
pub fn pairs(ui: &mut Ui, pairs: Pairs) {
    pairs_up_to(ui, pairs, 560.0);
}

/// Breiter, für die längeren Werte der technischen Einzelheiten.
pub fn detail_pairs(ui: &mut Ui, pairs: Pairs) {
    pairs_up_to(ui, pairs, 780.0);
}

fn pairs_up_to(ui: &mut Ui, pairs: Pairs, width: f32) {
    let quiet = colors(ui).quiet;
    let width = ui.available_width().min(width);
    let rows = pairs
        .into_iter()
        .map(|(key, value)| {
            let key = Cell {
                text: key,
                color: Some(quiet),
            };
            vec![key, value.into()]
        })
        .collect();
    let columns = [text_column("", 0.55), number_column("", 0.45)];
    table(ui, &columns, width, rows);
}

/// Zugeklappter Bereich mit eigener Überschrift.
pub fn fold(ui: &mut Ui, id: impl std::hash::Hash, title: &str, content: impl FnOnce(&mut Ui)) {
    let colors = colors(ui);
    let id = ui.make_persistent_id(id);
    let mut open = ui.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_owned(), regular(TEXT), colors.quiet);
    let size = vec2(galley.size().x + 26.0, CLICK_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    describe(&response, WidgetType::CollapsingHeader, title);
    if response.clicked() {
        open = !open;
        ui.data_mut(|data| data.insert_temp(id, open));
    }
    if response.hovered() {
        ui.painter().rect_filled(rect, RADIUS, colors.hover);
    }
    let center = pos2(rect.left() + 7.0, rect.center().y);
    let arrow = if open {
        [vec2(-4.0, -2.0), vec2(0.0, 2.0), vec2(4.0, -2.0)]
    } else {
        [vec2(-2.0, -4.0), vec2(2.0, 0.0), vec2(-2.0, 4.0)]
    };
    let points = arrow.iter().map(|offset| center + *offset).collect();
    let painter = ui.painter();
    painter.add(Shape::line(points, Stroke::new(1.5_f32, colors.quiet)));
    let text_at = pos2(rect.left() + 20.0, rect.center().y - galley.size().y / 2.0);
    painter.galley(text_at, galley, colors.quiet);
    focus_ring(ui, &response, StrokeKind::Outside);
    if open {
        ui.vertical(content);
    }
}

pub fn technical_details(ui: &mut Ui, id: impl std::hash::Hash, content: impl FnOnce(&mut Ui)) {
    fold(ui, id, "Technische Einzelheiten", content);
}

/// Zahlenfeld mit deutscher Schreibweise. Werte außerhalb des Bereichs bleiben.
pub fn number_field(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    decimals: usize,
    suffix: &str,
) {
    let speed = 0.5 * 10f64.powi(-(decimals as i32));
    ui.add(
        egui::DragValue::new(value)
            .speed(speed.max(0.02))
            .range(range)
            .clamp_existing_to_range(false)
            .suffix(suffix)
            .custom_formatter(move |value, _| number(value, decimals))
            .custom_parser(parse_number),
    );
}

/// Zwei Spalten, solange der Platz reicht, sonst untereinander.
pub fn side_by_side<T>(
    ui: &mut Ui,
    left: impl FnOnce(&mut Ui, &mut T),
    right: impl FnOnce(&mut Ui, &mut T),
    shared: &mut T,
) {
    if ui.available_width() < 900.0 {
        left(ui, shared);
        right(ui, shared);
        return;
    }
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 40.0;
    ui.columns(2, |columns| {
        for column in columns.iter_mut() {
            column.spacing_mut().item_spacing.x = gap;
        }
        left(&mut columns[0], shared);
        right(&mut columns[1], shared);
    });
    ui.spacing_mut().item_spacing.x = gap;
}

/// Fensterdeckende Aufforderung, solange eine Datei über dem Fenster schwebt.
pub fn drop_target(ctx: &egui::Context) {
    let colors = theme::palette(ctx.style().visuals.dark_mode);
    let area = ctx.screen_rect().shrink(24.0);
    let layer = egui::LayerId::new(egui::Order::Tooltip, Id::new("ablegen"));
    let painter = ctx.layer_painter(layer);
    painter.rect(
        area,
        RADIUS,
        colors.ground,
        Stroke::new(FOCUS, colors.accent),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(area.center() - vec2(0.0, 40.0), Vec2::splat(48.0));
    paint_icon(&painter, icon_rect, icons::OEFFNEN, colors.accent);
    painter.text(
        area.center() + vec2(0.0, 12.0),
        egui::Align2::CENTER_CENTER,
        "Projektdatei hier ablegen",
        bold(TITLE),
        colors.text,
    );
}
