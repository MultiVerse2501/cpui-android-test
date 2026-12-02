//! Screens a person can open from the shell, or with `adb shell am broadcast ... screen`.

use cpui::{Appearance, IconName, Ui};

pub struct Manual {
    pub bold: bool,
    pub agreed: bool,
    pub sync: bool,
    pub volume: f64,
    pub name: String,
    pub note: String,
    pub dark: bool,
}

impl Default for Manual {
    fn default() -> Manual {
        Manual {
            bold: false,
            agreed: false,
            sync: true,
            volume: 40.0,
            name: String::new(),
            note: String::new(),
            dark: false,
        }
    }
}

pub fn controls(ui: &mut Ui<'_>, manual: &mut Manual) {
    ui.heading("Controls");
    ui.toggle(&mut manual.bold, "Bold");
    ui.checkbox(&mut manual.agreed, "Agree");
    ui.switch(&mut manual.sync, "Sync");
    ui.slider(&mut manual.volume, 0.0..=100.0);
    ui.text(format_args!("Volume {:.0}", manual.volume));
}

pub fn list(ui: &mut Ui<'_>, scroll_end: bool) {
    ui.heading("100,000 rows");
    let list = ui.list(100_000).row_height(28.0).fill().show(|ui, row| {
        ui.text(format_args!("Row {row}"));
    });
    if scroll_end {
        ui.scroll_to_row(&list, 99_999);
    }
}

pub fn popups(ui: &mut Ui<'_>) {
    ui.heading("Popups");
    if ui.button("Dialog").clicked() {
        ui.open_dialog("manual-dialog");
    }
    ui.dialog("manual-dialog").title("Dialog").children(|ui| {
        ui.text("Dialog body");
        if ui.button("Close").clicked() {
            ui.close_dialog("manual-dialog");
        }
    });
    if ui.button("Sheet").clicked() {
        ui.open_dialog("manual-sheet");
    }
    ui.sheet("manual-sheet").title("Sheet").children(|ui| {
        ui.text("Sheet body");
        if ui.button("Close").clicked() {
            ui.close_dialog("manual-sheet");
        }
    });
    let menu = ui.button("Menu").response();
    ui.dropdown_menu(&menu).children(|ui| {
        ui.menu_item("One");
        ui.menu_item("Two");
    });
    if ui.button("Toast").clicked() {
        ui.toast("Saved");
    }
}

pub fn text_page(ui: &mut Ui<'_>, manual: &mut Manual, autofocus: bool) -> (bool, cpui::Rect) {
    ui.heading("Text");
    let field = ui.text_input(&mut manual.name).placeholder("Name");
    let field = if autofocus { field.autofocus() } else { field };
    let field = field.response();
    let submitted = field.submitted();
    let rect = field.rect();
    ui.textarea(&mut manual.note).placeholder("Note");
    ui.text("Hello 汉字 مرحبا שלום 😀");
    ui.icon(IconName::Globe);
    (submitted, rect)
}

pub struct GestureHits {
    pub tap: cpui::Rect,
    pub slider: cpui::Rect,
    pub list: cpui::Rect,
    pub hold: cpui::Rect,
    pub field: cpui::Rect,
    pub row: usize,
    pub menu: bool,
}

impl GestureHits {
    pub fn empty() -> GestureHits {
        GestureHits {
            tap: cpui::Rect::default(),
            slider: cpui::Rect::default(),
            list: cpui::Rect::default(),
            hold: cpui::Rect::default(),
            field: cpui::Rect::default(),
            row: 0,
            menu: false,
        }
    }
}

/// Targets for live touch. The word field is first so its edit menu stays above the keyboard.
pub fn gestures(
    ui: &mut Ui<'_>,
    taps: &mut u32,
    volume: &mut f64,
    text: &mut String,
) -> GestureHits {
    // The edit menu is centered on the word. A field at the left edge puts Copy off screen.
    let (field, _) = ui.row().children_with_response(|ui| {
        ui.canvas(120.0, 1.0).paint(|_| {});
        ui.text_input(text).w(180).response()
    });
    let tap = ui.button("Tap").response();
    if tap.clicked() {
        *taps += 1;
    }
    let slider = ui.slider(volume, 0.0..=100.0).response();
    let mut first = usize::MAX;
    let list = ui.list(5_000).row_height(48.0).h(160.0).show(|ui, row| {
        first = first.min(row);
        ui.text(format_args!("Row {row}"));
    });
    let hold = ui.button("Hold").response();
    let menu = ui.context_menu(&hold).children(|ui| {
        ui.menu_item("Picked");
    });
    GestureHits {
        tap: tap.rect(),
        slider: slider.rect(),
        list: list.rect(),
        hold: hold.rect(),
        field: field.rect(),
        row: if first == usize::MAX { 0 } else { first },
        menu: menu.is_some(),
    }
}

pub fn theme(ui: &mut Ui<'_>, manual: &mut Manual) {
    ui.heading("Theme");
    if ui.button(if manual.dark { "Use light" } else { "Use dark" }).clicked() {
        manual.dark = !manual.dark;
        ui.set_appearance(if manual.dark { Appearance::Dark } else { Appearance::Light });
    }
    ui.text(if ui.theme().is_dark() { "Dark theme" } else { "Light theme" });
}
