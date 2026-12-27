//! The window: a bar to ask, the verdict, the route and the report, and the report on a
//! single hop beside them once a hop is clicked.

use crate::config::Config;
use crate::lookup::{Detail, Found, Lookup, View};
use crate::paint::{self, Glyph};
use crate::theme::{self, Theme};
use crate::{report, route};
use eframe::egui::{
    self, Align2, CentralPanel, Frame, Key, Label, Margin, Panel, Rect, RichText, ScrollArea,
    Sense, TextEdit, Ui, pos2, vec2,
};
use hopwho_core::dns::Resolver;
use hopwho_core::trace;
use std::net::IpAddr;
use std::time::Duration;

const BAR: f32 = 52.0;
const CONTROL: f32 = 30.0;
const GAP: f32 = 12.0;
/// How long a copy button shows that it worked, in seconds.
const TICK: f64 = 1.4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Copied {
    Text,
    Markdown,
    Hop,
}

pub struct App {
    lookup: Lookup,
    input: String,
    resolver: Resolver,
    /// The choices with their full labels; the label of "first" names an address, which
    /// takes a system call to find.
    resolvers: Vec<(Resolver, String)>,
    theme: Theme,
    /// The preset that the theme button switches to.
    other: Theme,
    /// The hop whose report is shown.
    picked: Option<IpAddr>,
    copied: Option<(Copied, f64)>,
    problems: Vec<String>,
    /// Puts the keyboard into the input field on the next frame.
    focus: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, config: Config, input: Option<String>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        config.theme.apply(&cc.egui_ctx);
        let other = if config.theme.dark {
            Theme::light()
        } else {
            Theme::dark()
        };
        let app = Self {
            lookup: Lookup::new(cc.egui_ctx.clone()),
            input: input.unwrap_or_default(),
            resolver: config.resolver,
            resolvers: Resolver::all()
                .into_iter()
                .map(|r| {
                    let label = r.label();
                    (r, label)
                })
                .collect(),
            theme: config.theme,
            other,
            picked: None,
            copied: None,
            problems: config.problems,
            focus: true,
        };
        if !app.input.trim().is_empty() {
            app.lookup.start(&app.input, app.resolver.clone());
        }
        app
    }

    fn go(&mut self) {
        if self.input.trim().is_empty() {
            return;
        }
        self.picked = None;
        self.lookup.start(&self.input, self.resolver.clone());
    }

    fn copy(&mut self, ui: &Ui, what: Copied, text: String) {
        ui.ctx().copy_text(text);
        self.copied = Some((what, ui.input(|i| i.time)));
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(TICK));
    }

    /// The glyph of a copy button: a tick for a moment after it was used.
    fn copy_glyph(&self, ui: &Ui, what: Copied) -> Glyph {
        let now = ui.input(|i| i.time);
        match self.copied {
            Some((done, at)) if done == what && now - at < TICK => Glyph::Tick,
            _ => Glyph::Copy,
        }
    }

    fn bar(&mut self, ui: &mut Ui, view: &View) {
        let theme = self.theme.clone();
        let area = ui.max_rect();
        let y = area.center().y - CONTROL / 2.0;
        let slot = |x: f32, width: f32| Rect::from_min_size(pos2(x, y), vec2(width, CONTROL));

        let mark = ui.painter().text(
            pos2(area.left(), area.center().y),
            Align2::LEFT_CENTER,
            hopwho_core::NAME,
            theme::ui_bold(15.0),
            theme.text,
        );

        // From the right: theme, the two copy buttons, the resolvers, the action.
        let mut right = area.right();
        let take = |right: &mut f32, width: f32, gap: f32| {
            *right -= width;
            let rect = slot(*right, width);
            *right -= gap;
            rect
        };
        let rect = take(&mut right, CONTROL, GAP);
        if paint::button(ui, &theme, rect, Glyph::Contrast, "", false, false)
            .on_hover_text(format!("Switch to the {} theme", self.other.name()))
            .clicked()
        {
            std::mem::swap(&mut self.theme, &mut self.other);
            self.theme.apply(ui.ctx());
        }
        for (what, label, hint) in [
            (
                Copied::Markdown,
                "Markdown",
                "Copy the report and the route as Markdown",
            ),
            (
                Copied::Text,
                "Text",
                "Copy the report and the route as plain text",
            ),
        ] {
            let glyph = self.copy_glyph(ui, what);
            let rect = take(&mut right, paint::button_width(ui, Glyph::Copy, label), 6.0);
            let clicked = paint::button(ui, &theme, rect, glyph, label, false, false)
                .on_hover_text(hint)
                .clicked();
            if clicked && let Some(text) = export(view, what == Copied::Markdown) {
                self.copy(ui, what, text);
            }
        }
        right -= GAP;
        let mut chosen = None;
        for (resolver, label) in self.resolvers.iter().rev() {
            let name = match resolver {
                Resolver::System => "System",
                Resolver::First => "First",
                other => other.key(),
            };
            let rect = take(&mut right, paint::button_width(ui, Glyph::None, name), -1.0);
            let on = *resolver == self.resolver;
            let hint = format!("Resolver: {label}");
            if paint::button(ui, &theme, rect, Glyph::None, name, false, on)
                .on_hover_text(hint)
                .clicked()
                && !on
            {
                chosen = Some(resolver.clone());
            }
        }
        right -= GAP;
        let rect = take(
            &mut right,
            paint::button_width(ui, Glyph::None, "Look up"),
            GAP,
        );
        let go = paint::button(ui, &theme, rect, Glyph::None, "Look up", true, false).clicked();

        let left = mark.right() + 16.0;
        let field = slot(left, (right - left).max(120.0));
        let response = ui.put(
            field,
            TextEdit::singleline(&mut self.input)
                .font(theme::data(14.0))
                .hint_text("IP address, domain or URL")
                .margin(Margin::symmetric(10, 6))
                .desired_width(field.width()),
        );
        if std::mem::take(&mut self.focus)
            || ui.input(|i| i.modifiers.command && i.key_pressed(Key::L))
        {
            response.request_focus();
        }
        let entered = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if entered {
            response.request_focus();
        }
        if let Some(resolver) = chosen {
            self.resolver = resolver;
            if view.target.is_some() {
                self.go();
            }
        } else if go || entered {
            self.go();
        }
    }

    /// The target and the one line that answers "what is this".
    fn verdict(&self, ui: &mut Ui, view: &View) {
        let theme = &self.theme;
        let selectable = |text: String, font, color| {
            Label::new(RichText::new(text).font(font).color(color)).wrap()
        };
        if let Some(problem) = &view.problem {
            ui.add(selectable(problem.clone(), theme::ui(14.5), theme.bad));
            return;
        }
        let Some(target) = &view.target else {
            return;
        };
        ui.add(selectable(
            target.to_string(),
            theme::data_bold(18.0),
            theme.text,
        ));
        ui.add_space(5.0);
        match &view.report {
            Some(found) => {
                let color = if found.report.found {
                    theme.text
                } else {
                    theme.warn
                };
                ui.add(selectable(
                    found.report.verdict.clone(),
                    theme::ui(14.5),
                    color,
                ));
                ui.add_space(3.0);
                let asked = format!("resolver: {}", found.report.resolver);
                ui.add(selectable(asked, theme::ui(11.5), theme.text_dim));
            }
            None => {
                let text = "gathering DNS, origin network and registration…".to_owned();
                ui.add(selectable(text, theme::ui(14.5), theme.text_dim));
            }
        }
    }

    fn body(&mut self, ui: &mut Ui, view: &View) {
        if view.target.is_none() {
            let hint = "Type an IP address, a domain or a URL, and press Enter.";
            ui.painter().text(
                ui.max_rect().center(),
                Align2::CENTER_CENTER,
                hint,
                theme::ui(15.0),
                self.theme.text_dim,
            );
            return;
        }
        ScrollArea::vertical()
            .id_salt("body")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let margin = Margin {
                    left: 0,
                    right: 14,
                    top: 0,
                    bottom: 18,
                };
                Frame::new().inner_margin(margin).show(ui, |ui| {
                    match route::show(ui, &self.theme, &view.route, self.picked) {
                        route::Action::None => {}
                        route::Action::Pick(ip) => {
                            self.picked = Some(ip);
                            self.lookup.ask(ip);
                        }
                        route::Action::Pause(paused) => self.lookup.pause(paused),
                    }
                    ui.add_space(14.0);
                    if let Some(found) = &view.report {
                        report::show(ui, &self.theme, &found.sections);
                    }
                });
            });
    }

    /// The report on the hop that was clicked.
    fn hop(&mut self, ui: &mut Ui, view: &View, ip: IpAddr) {
        let theme = self.theme.clone();
        let number = view
            .route
            .hops
            .iter()
            .find(|hop| hop.addr == Some(ip))
            .map_or(String::new(), |hop| format!(" {}", hop.ttl));
        let heading = paint::heading(ui, &theme, &format!("HOP{number}"), &ip.to_string());
        let detail = self.lookup.detail(ip);
        let close = Rect::from_min_size(
            pos2(heading.right() - 24.0, heading.top() + 1.0),
            vec2(24.0, 22.0),
        );
        if paint::button(ui, &theme, close, Glyph::Cross, "", false, false)
            .on_hover_text("Close (Esc)")
            .clicked()
        {
            self.picked = None;
        }
        if let Detail::Found(found) = &detail {
            let glyph = self.copy_glyph(ui, Copied::Hop);
            let width = paint::button_width(ui, Glyph::Copy, "Text");
            let rect = Rect::from_min_size(
                pos2(close.left() - 6.0 - width, close.top()),
                vec2(width, 22.0),
            );
            if paint::button(ui, &theme, rect, glyph, "Text", false, false)
                .on_hover_text("Copy the report on this hop as plain text")
                .clicked()
            {
                self.copy(ui, Copied::Hop, found.report.text());
            }
        }
        ui.add_space(10.0);
        match detail {
            Detail::None | Detail::Gathering => {
                let text = RichText::new("gathering…")
                    .font(theme::ui(theme::UI))
                    .color(theme.text_dim);
                ui.add(Label::new(text));
            }
            Detail::Found(found) => {
                ScrollArea::vertical()
                    .id_salt("hop")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let margin = Margin {
                            left: 0,
                            right: 12,
                            top: 0,
                            bottom: 18,
                        };
                        Frame::new().inner_margin(margin).show(ui, |ui| {
                            let verdict = RichText::new(&found.report.verdict)
                                .font(theme::ui(14.0))
                                .color(theme.text);
                            ui.add(Label::new(verdict).wrap());
                            ui.add_space(8.0);
                            report::show(ui, &theme, &found.sections);
                        });
                    });
            }
        }
    }
}

/// The report and the route as one text for the clipboard.
fn export(view: &View, markdown: bool) -> Option<String> {
    let Found { report, .. } = &**view.report.as_ref()?;
    let mut out = if markdown {
        report.markdown()
    } else {
        report.text()
    };
    if let Some(to) = view.route.to
        && !view.route.hops.is_empty()
    {
        if markdown {
            out.push_str(&format!("\n## ROUTE  {to}\n\n"));
            out.push_str(&trace::markdown(&view.route.hops));
        } else {
            out.push_str(&format!("\nROUTE  {to}\n"));
            for line in trace::text(&view.route.hops).lines() {
                out.push_str(&format!("  {line}\n"));
            }
        }
    }
    Some(out)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let view = self.lookup.view();
        let theme = self.theme.clone();
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.picked = None;
        }
        let band = |x: i8, y: i8| {
            Frame::new()
                .fill(theme.band)
                .inner_margin(Margin::symmetric(x, y))
        };

        Panel::top("bar")
            .exact_size(BAR)
            .frame(band(16, 0))
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.allocate_rect(ui.max_rect(), Sense::hover());
                self.bar(ui, &view);
            });
        if !self.problems.is_empty() {
            Panel::bottom("problems")
                .frame(band(16, 5))
                .show_separator_line(false)
                .show(ui, |ui| {
                    for problem in &self.problems {
                        let text = RichText::new(problem)
                            .font(theme::ui(12.0))
                            .color(theme.warn);
                        ui.add(Label::new(text).wrap());
                    }
                });
        }
        if view.target.is_some() || view.problem.is_some() {
            Panel::top("verdict")
                .frame(Frame::new().fill(theme.background).inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 14,
                    bottom: 4,
                }))
                .show_separator_line(false)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    self.verdict(ui, &view);
                });
        }
        if let Some(ip) = self.picked {
            Panel::right("hop")
                .default_size(430.0)
                .size_range(340.0..=720.0)
                .resizable(true)
                .frame(
                    Frame::new()
                        .fill(theme.band)
                        .inner_margin(Margin::symmetric(16, 6)),
                )
                .show(ui, |ui| self.hop(ui, &view, ip));
        }
        CentralPanel::default()
            .frame(Frame::new().fill(theme.background).inner_margin(Margin {
                left: 16,
                right: 2,
                top: 6,
                bottom: 0,
            }))
            .show(ui, |ui| self.body(ui, &view));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.theme.background.to_normalized_gamma_f32()
    }
}
