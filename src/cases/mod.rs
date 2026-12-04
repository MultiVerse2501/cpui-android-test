//! One behavioral case per widget group, plus offscreen probes. Live cases are marked and run
//! by the shell, because they need the activity.

mod driver;
mod functional;
mod probes;

pub use functional::install_translations;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Skip,
}

pub struct Outcome {
    pub status: Status,
    pub detail: String,
}

impl Outcome {
    pub fn pass() -> Outcome {
        Outcome {
            status: Status::Pass,
            detail: String::new(),
        }
    }

    pub fn detail(detail: impl Into<String>) -> Outcome {
        Outcome {
            status: Status::Pass,
            detail: detail.into(),
        }
    }

    pub fn fail(detail: impl Into<String>) -> Outcome {
        Outcome {
            status: Status::Fail,
            detail: detail.into(),
        }
    }

    pub fn skip(detail: impl Into<String>) -> Outcome {
        Outcome {
            status: Status::Skip,
            detail: detail.into(),
        }
    }

    pub fn name(&self) -> &'static str {
        match self.status {
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::Skip => "skip",
        }
    }
}

pub enum Kind {
    Offscreen(fn() -> Outcome),
    Live,
}

pub struct Case {
    pub suite: &'static str,
    pub name: &'static str,
    pub kind: Kind,
}

pub fn catalog() -> &'static [Case] {
    &CASES
}

static CASES: [Case; 66] = [
    Case { suite: "platform", name: "safe_area", kind: Kind::Live },
    Case { suite: "platform", name: "touch", kind: Kind::Live },
    Case { suite: "platform", name: "ui_mode", kind: Kind::Live },
    Case { suite: "probes", name: "live_frame", kind: Kind::Live },
    Case { suite: "platform", name: "surface", kind: Kind::Live },
    Case { suite: "platform", name: "ime", kind: Kind::Live },
    Case { suite: "platform", name: "keyboard", kind: Kind::Live },
    Case { suite: "startup", name: "font", kind: Kind::Offscreen(functional::startup_font) },
    Case { suite: "startup", name: "window", kind: Kind::Live },
    Case { suite: "text", name: "scripts", kind: Kind::Offscreen(functional::text_scripts) },
    Case { suite: "display", name: "widgets", kind: Kind::Offscreen(functional::display_widgets) },
    Case { suite: "inputs", name: "button", kind: Kind::Offscreen(functional::button_click) },
    Case { suite: "inputs", name: "toggle", kind: Kind::Offscreen(functional::toggle_click) },
    Case { suite: "inputs", name: "toggle_group", kind: Kind::Offscreen(functional::toggle_group) },
    Case { suite: "inputs", name: "checkbox", kind: Kind::Offscreen(functional::checkbox) },
    Case { suite: "inputs", name: "radio", kind: Kind::Offscreen(functional::radio) },
    Case { suite: "inputs", name: "switch", kind: Kind::Offscreen(functional::switch) },
    Case { suite: "inputs", name: "slider", kind: Kind::Offscreen(functional::slider) },
    Case { suite: "inputs", name: "range", kind: Kind::Offscreen(functional::range_slider) },
    Case { suite: "inputs", name: "number", kind: Kind::Offscreen(functional::number_input) },
    Case { suite: "inputs", name: "text", kind: Kind::Offscreen(functional::text_input) },
    Case { suite: "inputs", name: "textarea", kind: Kind::Offscreen(functional::textarea) },
    Case { suite: "inputs", name: "select", kind: Kind::Offscreen(functional::select) },
    Case { suite: "inputs", name: "combobox", kind: Kind::Offscreen(functional::combobox) },
    Case { suite: "inputs", name: "tabs", kind: Kind::Offscreen(functional::tabs) },
    Case { suite: "inputs", name: "collapsible", kind: Kind::Offscreen(functional::collapsible) },
    Case { suite: "inputs", name: "accordion", kind: Kind::Offscreen(functional::accordion) },
    Case { suite: "inputs", name: "form", kind: Kind::Offscreen(functional::form) },
    Case { suite: "pickers", name: "calendar", kind: Kind::Offscreen(functional::calendar) },
    Case { suite: "pickers", name: "date", kind: Kind::Offscreen(functional::date_picker) },
    Case { suite: "pickers", name: "color", kind: Kind::Offscreen(functional::color_picker) },
    Case { suite: "data", name: "list", kind: Kind::Offscreen(functional::virtual_list) },
    Case { suite: "data", name: "table", kind: Kind::Offscreen(functional::table) },
    Case { suite: "data", name: "tree", kind: Kind::Offscreen(functional::tree) },
    Case { suite: "popups", name: "popover", kind: Kind::Offscreen(functional::popover) },
    Case { suite: "popups", name: "dialog", kind: Kind::Offscreen(functional::dialog) },
    Case { suite: "popups", name: "alert", kind: Kind::Offscreen(functional::alert_dialog) },
    Case { suite: "popups", name: "sheet", kind: Kind::Offscreen(functional::sheet) },
    Case { suite: "popups", name: "drawer", kind: Kind::Offscreen(functional::drawer) },
    Case { suite: "popups", name: "dropdown", kind: Kind::Offscreen(functional::dropdown) },
    Case { suite: "popups", name: "context", kind: Kind::Offscreen(functional::context_menu) },
    Case { suite: "popups", name: "toast", kind: Kind::Offscreen(functional::toast) },
    Case { suite: "layout", name: "flow", kind: Kind::Offscreen(functional::layout) },
    Case { suite: "theme", name: "tokens", kind: Kind::Offscreen(functional::theme) },
    Case { suite: "i18n", name: "fluent", kind: Kind::Offscreen(functional::i18n) },
    Case { suite: "platform", name: "insets", kind: Kind::Live },
    Case { suite: "platform", name: "night", kind: Kind::Live },
    Case { suite: "platform", name: "clipboard", kind: Kind::Live },
    Case { suite: "platform", name: "file_dialog", kind: Kind::Offscreen(functional::file_dialog) },
    Case { suite: "platform", name: "rotation", kind: Kind::Live },
    Case { suite: "platform", name: "background", kind: Kind::Live },
    Case { suite: "probes", name: "frames", kind: Kind::Offscreen(probes::frames) },
    Case { suite: "probes", name: "fonts", kind: Kind::Offscreen(probes::fonts) },
    Case { suite: "probes", name: "mem", kind: Kind::Live },
    Case { suite: "probes", name: "stress", kind: Kind::Live },
    Case { suite: "probes", name: "idle", kind: Kind::Live },
    Case { suite: "audit", name: "cold_frame", kind: Kind::Live },
    Case { suite: "audit", name: "cold_frame_rate", kind: Kind::Live },
    Case { suite: "audit", name: "small_frame", kind: Kind::Live },
    Case { suite: "audit", name: "small_frame_rate", kind: Kind::Live },
    Case { suite: "audit", name: "frame_overrun", kind: Kind::Live },
    Case { suite: "audit", name: "anim_occluded", kind: Kind::Live },
    Case { suite: "audit", name: "anim_suspend", kind: Kind::Live },
    Case { suite: "audit", name: "bar_appearance", kind: Kind::Live },
    Case { suite: "audit", name: "ime_keys", kind: Kind::Live },
    Case { suite: "audit", name: "fling_catch", kind: Kind::Live },
];
