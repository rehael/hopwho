//! A report as headed sections of rows. All of its text can be selected and copied.

use crate::paint;
use crate::theme::{self, Theme};
use eframe::egui::{Align, Label, Layout, RichText, Ui, vec2};
use hopwho_core::report::{Row, Section};

/// The widest a label column gets; longer labels are cut.
const LABELS: f32 = 190.0;
const LABEL_GAP: f32 = 16.0;
const ROW_GAP: f32 = 4.0;

pub fn show(ui: &mut Ui, theme: &Theme, sections: &[Section]) {
    for section in sections {
        // A title such as `ADDRESS  85.128.178.193`: the kind and the thing.
        let (title, detail) = section
            .title
            .split_once("  ")
            .unwrap_or((section.title.as_str(), ""));
        paint::heading(ui, theme, title, detail);
        ui.add_space(6.0);
        let notes = title == "NOTES";
        let labels = section
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Pair(label, _) => Some(paint::text_width(ui, label, theme::ui(12.5))),
                Row::Line(_) => None,
            })
            .fold(0.0, f32::max)
            .min(LABELS)
            + LABEL_GAP;
        for row in &section.rows {
            match row {
                Row::Pair(label, value) => {
                    ui.horizontal_top(|ui| {
                        let cell = vec2(labels, 0.0);
                        ui.allocate_ui_with_layout(cell, Layout::left_to_right(Align::TOP), |ui| {
                            ui.set_min_width(labels);
                            let label = RichText::new(label)
                                .font(theme::ui(12.5))
                                .color(theme.text_dim);
                            ui.add(Label::new(label).truncate());
                        });
                        let value = RichText::new(value)
                            .font(theme::data(theme::DATA))
                            .color(theme.text);
                        ui.add(Label::new(value).wrap());
                    });
                }
                Row::Line(line) if notes => {
                    let line = RichText::new(line)
                        .font(theme::ui(theme::UI))
                        .color(theme.text_soft);
                    ui.add(Label::new(line).wrap());
                    ui.add_space(ROW_GAP);
                }
                // Lines of a registry answer keep their own layout: a fixed pitch shows it.
                Row::Line(line) => {
                    let line = RichText::new(line)
                        .font(theme::data(theme::DATA))
                        .color(theme.text_soft);
                    ui.add(Label::new(line).wrap());
                }
            }
            ui.add_space(ROW_GAP);
        }
        ui.add_space(10.0);
    }
}
