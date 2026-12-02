//! Offscreen driver. Motion is off, and a click is a press frame plus a release frame.

use cpui::accesskit::{Node, NodeId, Role};
use cpui::{App, Context, Key, Offscreen, Theme};

pub struct Driver<A: App> {
    pub target: Offscreen,
    pub ctx: Context,
    pub app: A,
}

impl<A: App> Driver<A> {
    pub fn new(app: A) -> Result<Driver<A>, String> {
        Driver::with_size(app, 480.0, 800.0)
    }

    pub fn with_size(app: A, width: f32, height: f32) -> Result<Driver<A>, String> {
        let theme = Theme {
            motion: 0.0,
            ..Theme::light()
        };
        Driver::with_theme(app, width, height, theme)
    }

    pub fn with_theme(app: A, width: f32, height: f32, theme: Theme) -> Result<Driver<A>, String> {
        let target = Offscreen::new(width, height, 1.0).map_err(|e| e.to_string())?;
        let mut driver = Driver {
            target,
            ctx: Context::new(theme),
            app,
        };
        driver.frame();
        driver.frame();
        Ok(driver)
    }

    pub fn frame(&mut self) {
        self.ctx.frame(&mut self.target, &mut self.app);
    }

    pub fn nodes(&self) -> Vec<(NodeId, Node)> {
        self.ctx.accessibility().nodes
    }

    pub fn node(&self, role: Role, label: &str) -> Result<Node, String> {
        self.nodes()
            .into_iter()
            .find(|(_, node)| node.role() == role && node.label() == Some(label))
            .map(|(_, node)| node)
            .ok_or_else(|| format!("no {role:?} labeled {label}"))
    }

    pub fn first(&self, role: Role) -> Result<Node, String> {
        self.nodes()
            .into_iter()
            .find(|(_, node)| node.role() == role)
            .map(|(_, node)| node)
            .ok_or_else(|| format!("no {role:?}"))
    }

    pub fn has(&self, role: Role, label: &str) -> bool {
        self.node(role, label).is_ok()
    }

    /// Plain text is the node's value; headings and controls use the label.
    pub fn shows(&self, text: &str) -> bool {
        self.nodes().iter().any(|(_, node)| node.label() == Some(text) || node.value() == Some(text))
    }

    pub fn labels(&self, role: Role) -> Vec<String> {
        self.nodes()
            .into_iter()
            .filter(|(_, node)| node.role() == role)
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect()
    }

    pub fn click_at(&mut self, at: (f32, f32)) {
        self.press_at(at);
        self.frame();
    }

    /// Press and release without a following frame. A popover closes again on that extra frame.
    pub fn press_at(&mut self, at: (f32, f32)) {
        self.ctx.input.pointer = Some(at);
        (self.ctx.input.pressed, self.ctx.input.down) = (true, true);
        self.frame();
        (self.ctx.input.released, self.ctx.input.down) = (true, false);
        self.frame();
    }

    pub fn click_node(&mut self, node: &Node) -> Result<(), String> {
        self.click_at(center(node)?);
        Ok(())
    }

    pub fn click(&mut self, role: Role, label: &str) -> Result<(), String> {
        let node = self.node(role, label)?;
        self.click_node(&node)
    }

    pub fn key(&mut self, key: Key) {
        self.ctx.input.keys.push(key);
        self.frame();
    }

    pub fn type_text(&mut self, text: &str) {
        self.ctx.input.text.push_str(text);
        self.frame();
    }
}

pub fn center(node: &Node) -> Result<(f32, f32), String> {
    let bounds = node.bounds().ok_or_else(|| "node has no bounds".to_string())?;
    Ok((((bounds.x0 + bounds.x1) / 2.0) as f32, ((bounds.y0 + bounds.y1) / 2.0) as f32))
}

pub fn exercise<A: App>(
    app: A,
    body: impl FnOnce(&mut Driver<A>) -> Result<(), String>,
) -> super::Outcome {
    match Driver::new(app) {
        Ok(mut driver) => match body(&mut driver) {
            Ok(()) => super::Outcome::pass(),
            Err(error) => super::Outcome::fail(error),
        },
        Err(error) => super::Outcome::fail(error),
    }
}
