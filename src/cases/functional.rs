//! Behavioral cases. Each one drives a tiny app offscreen and checks the accessibility tree.

use std::sync::Once;

use cpui::accesskit::Role;
use cpui::i18n::Translations;
use cpui::{App, Color, Date, Font, FontWeight, IconName, Key, Rect, Sort, Style, TableColumn, Theme, Ui, t};

use super::driver::{self, Driver};
use super::Outcome;

fn run<A: App>(app: A, body: impl FnOnce(&mut Driver<A>) -> Result<(), String>) -> Outcome {
    driver::exercise(app, body)
}

pub fn startup_font() -> Outcome {
    match cpui::Offscreen::new(120.0, 40.0, 1.0) {
        Ok(_) => Outcome::pass(),
        Err(error) => Outcome::fail(format!("no font: {error}")),
    }
}

pub fn file_dialog() -> Outcome {
    Outcome::skip("show_file_dialog has no Android result yet")
}

struct Measure {
    regular: f32,
    bold: f32,
    widths: [f32; 4],
}

impl App for Measure {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let regular = Font::ui(16.0);
        let bold = regular.weight(FontWeight::BOLD);
        let samples = ["Hello", "汉字", "مرحبا", "שלום"];
        let (regular_w, bold_w, widths, emoji) = {
            let fonts = ui.font_system();
            let widths = [
                fonts.measure(regular, samples[0]),
                fonts.measure(regular, samples[1]),
                fonts.measure(regular, samples[2]),
                fonts.measure(regular, samples[3]),
            ];
            (
                fonts.measure(regular, "Weight"),
                fonts.measure(bold, "Weight"),
                widths,
                fonts.measure(regular, "😀"),
            )
        };
        self.regular = regular_w;
        self.bold = bold_w;
        self.widths = widths;
        let _ = emoji;
        for text in samples {
            ui.text(text);
        }
        ui.text("😀");
    }
}

pub fn text_scripts() -> Outcome {
    run(Measure { regular: 0.0, bold: 0.0, widths: [0.0; 4] }, |d| {
        let names = ["Latin", "Chinese", "Arabic", "Hebrew"];
        let labels = ["Hello", "汉字", "مرحبا", "שלום"];
        for (i, label) in labels.into_iter().enumerate() {
            if d.app.widths[i] <= 0.0 {
                return Err(format!("{name} width is 0", name = names[i]));
            }
            if !d.shows(label) {
                return Err(format!("no text node for {label}"));
            }
        }
        if !d.shows("😀") {
            return Err("emoji text node missing".into());
        }
        if d.app.regular <= 0.0 {
            return Err("regular advance is 0".into());
        }
        if (d.app.bold - d.app.regular).abs() < 0.01 {
            return Err(format!(
                "weight axis not applied: regular {:.2} bold {:.2}",
                d.app.regular, d.app.bold
            ));
        }
        Ok(())
    })
}

struct Display {
    png: cpui::Bitmap,
    jpeg: cpui::Bitmap,
}

impl App for Display {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.text("Hello");
        ui.heading("Title");
        ui.icon(IconName::Info);
        ui.image(&self.png).alt("red-png");
        ui.image(&self.jpeg).alt("red-jpeg");
        ui.avatar("Ada");
        ui.badge("3");
        ui.alert("Saved");
        ui.kbd("Esc");
        ui.skeleton().w(80).h(12);
        ui.spinner();
        ui.progress(0.4);
        ui.empty("No files");
    }
}

pub fn display_widgets() -> Outcome {
    let png_bytes = encode_png();
    let png = match cpui::Bitmap::from_png(&png_bytes) {
        Ok(bitmap) => bitmap,
        Err(error) => return Outcome::fail(format!("png: {error}")),
    };
    let jpeg = match cpui::Bitmap::from_jpeg(include_bytes!("../../../cpui/crates/cpui/tests/fixtures/red.jpg")) {
        Ok(bitmap) => bitmap,
        Err(error) => return Outcome::fail(format!("jpeg: {error}")),
    };
    run(Display { png, jpeg }, |d| {
        if !d.shows("Hello") {
            return Err("text missing".into());
        }
        d.node(Role::Heading, "Title")?;
        d.node(Role::Image, "red-png")?;
        d.node(Role::Image, "red-jpeg")?;
        d.node(Role::Image, "Ada")?;
        if !d.shows("3") || !d.shows("Esc") || !d.shows("No files") {
            return Err(format!("missing display text {:?}", d.labels(Role::Label)));
        }
        d.first(Role::Alert)?;
        if !d.shows("Saved") {
            return Err("alert text missing".into());
        }
        d.first(Role::ProgressIndicator)?;
        Ok(())
    })
}

fn encode_png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    writer
        .write_image_data(&[255, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255])
        .expect("png data");
    writer.finish().expect("png finish");
    out
}

struct Click {
    n: u32,
}

impl App for Click {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.button("Click").clicked() {
            self.n += 1;
        }
    }
}

pub fn button_click() -> Outcome {
    run(Click { n: 0 }, |d| {
        d.click(Role::Button, "Click")?;
        if d.app.n != 1 {
            return Err(format!("clicks {}", d.app.n));
        }
        Ok(())
    })
}

struct Flag {
    on: bool,
}

impl App for Flag {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.toggle(&mut self.on, "Bold");
    }
}

pub fn toggle_click() -> Outcome {
    run(Flag { on: false }, |d| {
        d.click(Role::Button, "Bold")?;
        if !d.app.on {
            return Err("toggle stayed off".into());
        }
        Ok(())
    })
}

struct Group {
    value: Option<u8>,
}

impl App for Group {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.toggle_group(&mut self.value).children(|group| {
            group.item(1, "One");
            group.item(2, "Two");
        });
    }
}

pub fn toggle_group() -> Outcome {
    run(Group { value: None }, |d| {
        d.click(Role::Button, "Two")?;
        if d.app.value != Some(2) {
            return Err(format!("value {:?}", d.app.value));
        }
        Ok(())
    })
}

struct Check {
    on: bool,
}

impl App for Check {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.checkbox(&mut self.on, "Agree");
    }
}

pub fn checkbox() -> Outcome {
    run(Check { on: false }, |d| {
        d.click(Role::CheckBox, "Agree")?;
        if !d.app.on {
            return Err("checkbox stayed off".into());
        }
        Ok(())
    })
}

struct Choice {
    value: u8,
}

impl App for Choice {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.radio(&mut self.value, 0, "Low");
        ui.radio(&mut self.value, 1, "High");
    }
}

pub fn radio() -> Outcome {
    run(Choice { value: 0 }, |d| {
        d.click(Role::RadioButton, "High")?;
        if d.app.value != 1 {
            return Err(format!("value {}", d.app.value));
        }
        Ok(())
    })
}

struct Switcher {
    on: bool,
}

impl App for Switcher {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.switch(&mut self.on, "Sync");
    }
}

pub fn switch() -> Outcome {
    run(Switcher { on: false }, |d| {
        d.click(Role::Switch, "Sync")?;
        if !d.app.on {
            return Err("switch stayed off".into());
        }
        Ok(())
    })
}

struct Slide {
    value: f64,
    rect: Rect,
}

impl App for Slide {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.rect = ui.slider(&mut self.value, 0.0..=10.0).step(1.0).response().rect();
    }
}

pub fn slider() -> Outcome {
    run(Slide { value: 0.0, rect: Rect::default() }, |d| {
        let rect = d.app.rect;
        if rect.w < 10.0 {
            return Err("slider has no width".into());
        }
        d.click_at((rect.right() - 1.0, rect.y + rect.h / 2.0));
        if d.app.value < 9.0 {
            return Err(format!("value {}", d.app.value));
        }
        Ok(())
    })
}

struct Range {
    low: f64,
    high: f64,
}

impl App for Range {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.range_slider(&mut self.low, &mut self.high, 0.0..=10.0).step(1.0);
    }
}

pub fn range_slider() -> Outcome {
    run(Range { low: 2.0, high: 8.0 }, |d| {
        let nodes = d.nodes();
        let sliders: Vec<_> = nodes.into_iter().filter(|(_, n)| n.role() == Role::Slider).collect();
        if sliders.len() < 2 {
            return Err(format!("{} slider nodes", sliders.len()));
        }
        let high = &sliders[1].1;
        let at = driver::center(high)?;
        d.click_at((at.0 - 40.0, at.1));
        if d.app.low > d.app.high {
            return Err(format!("crossed {} {}", d.app.low, d.app.high));
        }
        if d.app.high >= 8.0 && d.app.low <= 2.0 {
            return Err(format!("range did not move {} {}", d.app.low, d.app.high));
        }
        Ok(())
    })
}

struct Number {
    value: u32,
}

impl App for Number {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.number_input(&mut self.value, 0..=10);
    }
}

pub fn number_input() -> Outcome {
    run(Number { value: 1 }, |d| {
        let spin = d.first(Role::SpinButton)?;
        d.click_node(&spin)?;
        d.key(Key::Up);
        if d.app.value < 2 {
            return Err(format!("value {}", d.app.value));
        }
        Ok(())
    })
}

struct FieldText {
    value: String,
    rect: Rect,
}

impl App for FieldText {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.rect = ui.text_input(&mut self.value).response().rect();
    }
}

pub fn text_input() -> Outcome {
    run(FieldText { value: String::new(), rect: Rect::default() }, |d| {
        d.click_at(center_rect(d.app.rect)?);
        d.type_text("ab");
        d.key(Key::Backspace);
        if d.app.value != "a" {
            return Err(format!("value {:?}", d.app.value));
        }
        Ok(())
    })
}

struct Area {
    value: String,
    rect: Rect,
}

impl App for Area {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.rect = ui.textarea(&mut self.value).response().rect();
    }
}

pub fn textarea() -> Outcome {
    run(Area { value: String::new(), rect: Rect::default() }, |d| {
        d.click_at(center_rect(d.app.rect)?);
        d.type_text("a");
        d.key(Key::Enter);
        d.type_text("b");
        if !d.app.value.contains('\n') {
            return Err(format!("value {:?}", d.app.value));
        }
        Ok(())
    })
}

struct Picker {
    value: usize,
    rect: Rect,
}

impl App for Picker {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let options = [(0, "Red"), (1, "Green"), (2, "Blue")];
        self.rect = ui.select(&mut self.value, &options).response().rect();
    }
}

pub fn select() -> Outcome {
    run(Picker { value: 0, rect: Rect::default() }, |d| {
        d.click_at(center_rect(d.app.rect)?);
        d.click(Role::ListBoxOption, "Blue")?;
        if d.app.value != 2 {
            return Err(format!("value {}", d.app.value));
        }
        Ok(())
    })
}

struct Combo {
    value: Option<u8>,
    rect: Rect,
}

impl App for Combo {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let options = [(Some(1u8), "Apple"), (Some(2), "Pear")];
        self.rect = ui.combobox(&mut self.value, &options).placeholder("Pick").response().rect();
    }
}

pub fn combobox() -> Outcome {
    run(Combo { value: None, rect: Rect::default() }, |d| {
        d.click_at(center_rect(d.app.rect)?);
        d.type_text("Pea");
        d.frame();
        let labels = d.labels(Role::ListBoxOption);
        if !labels.iter().any(|label| label == "Pear") || labels.iter().any(|label| label == "Apple") {
            return Err(format!("filter left {labels:?}"));
        }
        d.click(Role::ListBoxOption, "Pear")?;
        if d.app.value != Some(2) {
            return Err(format!("value {:?}", d.app.value));
        }
        Ok(())
    })
}

struct Pages {
    tab: usize,
}

impl App for Pages {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let tabs = [(0, "Overview"), (1, "Settings"), (2, "About")];
        ui.tabs(&mut self.tab, &tabs);
    }
}

pub fn tabs() -> Outcome {
    run(Pages { tab: 0 }, |d| {
        d.click(Role::Tab, "About")?;
        if d.app.tab != 2 {
            return Err(format!("tab {}", d.app.tab));
        }
        Ok(())
    })
}

struct Fold {
    built: u32,
}

impl App for Fold {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.collapsible("Details").children(|ui| {
            self.built += 1;
            ui.text("Hidden");
        });
    }
}

pub fn collapsible() -> Outcome {
    run(Fold { built: 0 }, |d| {
        if d.app.built != 0 {
            return Err("body built while closed".into());
        }
        d.click(Role::Button, "Details")?;
        d.frame();
        if d.app.built == 0 || !d.shows("Hidden") {
            return Err(format!("body did not open, built {}", d.app.built));
        }
        Ok(())
    })
}

struct Sections {
    built: u32,
}

impl App for Sections {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.accordion().children(|accordion| {
            accordion.item("Shipping").children(|ui| {
                self.built += 1;
                ui.text("Three days");
            });
        });
    }
}

pub fn accordion() -> Outcome {
    run(Sections { built: 0 }, |d| {
        if d.app.built != 0 {
            return Err("section built while closed".into());
        }
        d.click(Role::Button, "Shipping")?;
        if d.app.built == 0 {
            return Err("section did not open".into());
        }
        Ok(())
    })
}

struct FormPage {
    email: String,
}

impl App for FormPage {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.field("Email").error("Required").children(|ui| {
            ui.text_input(&mut self.email);
        });
    }
}

pub fn form() -> Outcome {
    run(FormPage { email: String::new() }, |d| {
        if !d.shows("Email") || !d.shows("Required") {
            return Err("field label or error missing".into());
        }
        Ok(())
    })
}

struct Day {
    value: Option<Date>,
}

impl App for Day {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.calendar(&mut self.value);
    }
}

pub fn calendar() -> Outcome {
    run(Day { value: None }, |d| {
        let label = d
            .labels(Role::Button)
            .into_iter()
            .find(|label| label.len() == 10 && label.as_bytes()[4] == b'-')
            .ok_or("no day button")?;
        d.click(Role::Button, &label)?;
        if d.app.value.is_none() {
            return Err("calendar did not set a day".into());
        }
        Ok(())
    })
}

struct DateField {
    value: Option<Date>,
    rect: Rect,
}

impl App for DateField {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.rect = ui.date_picker(&mut self.value).response().rect();
    }
}

pub fn date_picker() -> Outcome {
    run(DateField { value: None, rect: Rect::default() }, |d| {
        d.click_at(center_rect(d.app.rect)?);
        let label = d
            .labels(Role::Button)
            .into_iter()
            .find(|label| label.len() == 10 && label.as_bytes().get(4) == Some(&b'-'))
            .ok_or("date picker did not open a day")?;
        let label = label.clone();
        d.click(Role::Button, &label)?;
        if d.app.value.is_none() {
            return Err("date picker value stayed empty".into());
        }
        Ok(())
    })
}

struct Swatch {
    color: Color,
    rect: Rect,
}

impl App for Swatch {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.rect = ui
            .color_picker(&mut self.color)
            .presets(&[Color::hex(0xff0000)])
            .response()
            .rect();
    }
}

pub fn color_picker() -> Outcome {
    run(Swatch { color: Color::hex(0x000000), rect: Rect::default() }, |d| {
        d.click_at(center_rect(d.app.rect)?);
        d.click(Role::Button, "#FF0000")?;
        let color = d.app.color;
        if color.r < 0.9 {
            return Err(format!("red channel {}", color.r));
        }
        Ok(())
    })
}

struct Rows {
    built: Vec<usize>,
}

impl App for Rows {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.built.clear();
        ui.list(100).row_height(20.0).h(100).show(|ui, row| {
            self.built.push(row);
            ui.text(format_args!("row {row}"));
        });
    }
}

pub fn virtual_list() -> Outcome {
    run(Rows { built: Vec::new() }, |d| {
        let built = &d.app.built;
        if built.is_empty() || built.len() >= 20 {
            return Err(format!("built {} rows", built.len()));
        }
        if built.iter().any(|row| *row > 30) {
            return Err(format!("built far rows {built:?}"));
        }
        Ok(())
    })
}

struct Grid {
    picked: Option<usize>,
    sort: Option<Sort>,
}

impl App for Grid {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let columns = [TableColumn::new("Name").sortable(), TableColumn::new("N")];
        ui.table(&columns, 3).h(120).sort(&mut self.sort).selected(&mut self.picked).show(|row, i| {
            row.text(format_args!("item {i}"));
            row.text(format_args!("{i}"));
        });
    }
}

pub fn table() -> Outcome {
    run(Grid { picked: None, sort: None }, |d| {
        d.click(Role::ColumnHeader, "Name")?;
        if d.app.sort.is_none() {
            return Err("header click did not sort".into());
        }
        if d.click(Role::Row, "item 1").is_err() {
            let row = d.first(Role::Row)?;
            d.click_node(&row)?;
        }
        if d.app.picked.is_none() {
            return Err("row click did not select".into());
        }
        Ok(())
    })
}

struct TreePage {
    selected: Option<i32>,
}

impl App for TreePage {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.tree(&mut self.selected).children(|tree| {
            tree.item(1, "Inbox").show();
            tree.item(2, "Projects").children(|tree| {
                tree.item(3, "Child").show();
            });
        });
    }
}

pub fn tree() -> Outcome {
    run(TreePage { selected: None }, |d| {
        if d.has(Role::TreeItem, "Child") {
            return Err("child was built while collapsed".into());
        }
        let node = d.node(Role::TreeItem, "Projects")?;
        let bounds = node.bounds().ok_or("projects has no bounds")?;
        let y = ((bounds.y0 + bounds.y1) / 2.0) as f32;
        d.click_at((bounds.x0 as f32 + 8.0, y));
        if !d.has(Role::TreeItem, "Child") {
            return Err("arrow click did not expand".into());
        }
        Ok(())
    })
}

struct Pop {
    open: bool,
}

impl App for Pop {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let trigger = ui.button("Open").response();
        self.open = ui.popover(&trigger).children(|ui| {
            ui.text("Inside");
        }).is_some();
    }
}

pub fn popover() -> Outcome {
    run(Pop { open: false }, |d| {
        if d.app.open {
            return Err("popover started open".into());
        }
        let node = d.node(Role::Button, "Open")?;
        d.press_at(driver::center(&node)?);
        if !d.app.open || !d.shows("Inside") {
            return Err("popover did not open".into());
        }
        d.click_at((4.0, 4.0));
        if d.app.open {
            return Err("outside click left the popover open".into());
        }
        Ok(())
    })
}

fn dialog_case(kind: DialogKind) -> Outcome {
    run(DialogPage { arm: false, kind }, |d| {
        d.app.arm = true;
        d.frame();
        d.frame();
        d.first(Role::Dialog)?;
        d.click(Role::Button, "Close")?;
        if d.first(Role::Dialog).is_ok() {
            return Err("dismiss left the dialog open".into());
        }
        Ok(())
    })
}

#[derive(Clone, Copy)]
enum DialogKind {
    Dialog,
    Sheet,
    Drawer,
    Alert,
}

struct DialogPage {
    /// Opens the dialog on the next frame, then stays false so a dismiss is not undone.
    arm: bool,
    kind: DialogKind,
}

impl App for DialogPage {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.arm {
            ui.open_dialog("box");
            self.arm = false;
        }
        match self.kind {
            DialogKind::Dialog => {
                ui.dialog("box").title("Hello").children(|ui| {
                    if ui.button("Close").clicked() {
                        ui.close_dialog("box");
                    }
                });
            }
            DialogKind::Sheet => {
                ui.sheet("box").title("Hello").children(|ui| {
                    if ui.button("Close").clicked() {
                        ui.close_dialog("box");
                    }
                });
            }
            DialogKind::Drawer => {
                ui.drawer("box").title("Hello").children(|ui| {
                    if ui.button("Close").clicked() {
                        ui.close_dialog("box");
                    }
                });
            }
            DialogKind::Alert => {
                ui.alert_dialog("box", "Hello").cancel("Close").confirm("OK");
            }
        }
    }
}

pub fn dialog() -> Outcome {
    dialog_case(DialogKind::Dialog)
}

pub fn alert_dialog() -> Outcome {
    dialog_case(DialogKind::Alert)
}

pub fn sheet() -> Outcome {
    dialog_case(DialogKind::Sheet)
}

pub fn drawer() -> Outcome {
    dialog_case(DialogKind::Drawer)
}

struct MenuPage {
    hit: u32,
}

impl App for MenuPage {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let more = ui.button("More").response();
        ui.dropdown_menu(&more).children(|ui| {
            if ui.menu_item("Rename").clicked() {
                self.hit += 1;
            }
        });
    }
}

pub fn dropdown() -> Outcome {
    run(MenuPage { hit: 0 }, |d| {
        d.click(Role::Button, "More")?;
        if d.first(Role::Menu).is_err() {
            return Err("menu did not open".into());
        }
        d.click(Role::MenuItem, "Rename")?;
        if d.app.hit != 1 {
            return Err(format!("hits {}", d.app.hit));
        }
        if d.first(Role::Menu).is_ok() {
            return Err("choice left the menu open".into());
        }
        Ok(())
    })
}

struct ContextPage {
    rect: Rect,
}

impl App for ContextPage {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let file = ui.button("report.txt").response();
        self.rect = file.rect();
        ui.context_menu(&file).children(|ui| {
            ui.menu_item("Open");
        });
    }
}

pub fn context_menu() -> Outcome {
    run(ContextPage { rect: Rect::default() }, |d| {
        let at = center_rect(d.app.rect)?;
        d.ctx.input.pointer = Some(at);
        d.ctx.input.secondary = true;
        d.frame();
        d.frame();
        if d.first(Role::Menu).is_err() {
            return Err("secondary press did not open the menu".into());
        }
        d.key(Key::Escape);
        d.frame();
        if d.first(Role::Menu).is_ok() {
            return Err("escape left the menu open".into());
        }
        Ok(())
    })
}

struct ToastPage {
    phase: u8,
}

impl App for ToastPage {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.phase == 0 {
            ui.toast("Saved").key("saved");
        } else {
            ui.close_toast("saved");
        }
    }
}

pub fn toast() -> Outcome {
    run(ToastPage { phase: 0 }, |d| {
        if d.first(Role::Status).is_err() {
            return Err("toast missing".into());
        }
        d.app.phase = 1;
        d.frame();
        d.frame();
        if d.first(Role::Status).is_ok() {
            return Err("close_toast left the toast up".into());
        }
        Ok(())
    })
}

struct Boxes {
    row: [Rect; 2],
    column: [Rect; 2],
    narrow: [Rect; 2],
    wide: [Rect; 2],
    grid: [Rect; 3],
}

impl App for Boxes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.row().gap(8).children(|ui| {
            self.row[0] = box_rect(ui);
            self.row[1] = box_rect(ui);
        });
        ui.column().gap(8).children(|ui| {
            self.column[0] = box_rect(ui);
            self.column[1] = box_rect(ui);
        });
        ui.flow().w(80).children(|ui| {
            self.narrow[0] = box_rect(ui);
            self.narrow[1] = box_rect(ui);
        });
        ui.flow().w(400).children(|ui| {
            self.wide[0] = box_rect(ui);
            self.wide[1] = box_rect(ui);
        });
        ui.grid(150).w(400).gap(8).children(|ui| {
            for rect in &mut self.grid {
                *rect = box_rect(ui);
            }
        });
    }
}

fn box_rect(ui: &mut Ui<'_>) -> Rect {
    let (_, response) = ui.container(Style::default().w(120).h(16)).children_with_response(|_| ());
    response.rect()
}

pub fn layout() -> Outcome {
    run(
        Boxes {
            row: [Rect::default(); 2],
            column: [Rect::default(); 2],
            narrow: [Rect::default(); 2],
            wide: [Rect::default(); 2],
            grid: [Rect::default(); 3],
        },
        |d| {
            let b = &d.app;
            if b.row[1].x <= b.row[0].x {
                return Err(format!("row {:?} {:?}", b.row[0], b.row[1]));
            }
            if b.column[1].y <= b.column[0].y {
                return Err("column did not place the second item below".into());
            }
            if b.narrow[1].y <= b.narrow[0].y {
                return Err("narrow flow did not wrap".into());
            }
            if (b.wide[1].y - b.wide[0].y).abs() > 2.0 || b.wide[1].x <= b.wide[0].x {
                return Err("wide flow did not keep one row".into());
            }
            if (b.grid[1].y - b.grid[0].y).abs() > 2.0 {
                return Err("grid put the second cell on the next row".into());
            }
            if b.grid[2].y <= b.grid[0].y {
                return Err("grid did not wrap the third cell".into());
            }
            Ok(())
        },
    )
}

struct Themed {
    height: f32,
}

impl App for Themed {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.height = ui.button("Save").response().rect().h;
    }
}

pub fn theme() -> Outcome {
    let light = Theme::light();
    let dark = Theme::dark();
    if light.accent == dark.accent {
        return Outcome::fail("light and dark accents match");
    }
    let light_height = match height_of(light) {
        Ok(height) => height,
        Err(error) => return Outcome::fail(error),
    };
    let dense = match height_of(light.compact()) {
        Ok(height) => height,
        Err(error) => return Outcome::fail(error),
    };
    if dense >= light_height {
        return Outcome::fail(format!("compact height {dense} is not below {light_height}"));
    }
    Outcome::detail(format!("accent differs, compact {dense} < {light_height}"))
}

fn height_of(theme: Theme) -> Result<f32, String> {
    let mut theme = theme;
    theme.motion = 0.0;
    let mut driver = Driver::with_theme(Themed { height: 0.0 }, 320.0, 200.0, theme)?;
    driver.frame();
    if driver.app.height <= 0.0 {
        return Err("button height is 0".into());
    }
    Ok(driver.app.height)
}

pub fn install_translations() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        Translations::new()
            .add("en-US", "hello = Hello\n")
            .add("zh-CN", "hello = 你好\n")
            .install();
    });
}

struct Hello {
    lang: &'static str,
}

impl App for Hello {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.set_language(self.lang);
        ui.text(t!("hello"));
    }
}

pub fn i18n() -> Outcome {
    install_translations();
    run(Hello { lang: "en-US" }, |d| {
        d.frame();
        if !d.shows("Hello") {
            return Err(format!("en-US missing, values {:?}", d.labels(Role::Label)));
        }
        d.app.lang = "zh-CN";
        d.frame();
        d.frame();
        if !d.shows("你好") {
            return Err("zh-CN text missing".into());
        }
        Ok(())
    })
}

fn center_rect(rect: Rect) -> Result<(f32, f32), String> {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return Err("widget has no rect yet".into());
    }
    Ok((rect.x + rect.w / 2.0, rect.y + rect.h / 2.0))
}
