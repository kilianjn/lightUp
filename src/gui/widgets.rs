//! Kleine Hilfsfunktionen für einheitliche Parameter-Zeilen.

use eframe::egui::{self, Response, Ui};
use std::ops::RangeInclusive;

/// Zweispaltiges Raster (Beschriftung | Regler).
pub fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id).num_columns(2).spacing([10.0, 6.0]).min_col_width(110.0).show(ui, add);
}

/// Schieberegler mit Beschriftung und Tooltip in einer Rasterzeile.
pub fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    suffix: &str,
    decimals: usize,
    tip: &str,
) -> Response {
    let l = ui.label(label);
    let r = ui.add(
        egui::Slider::new(value, range)
            .suffix(suffix)
            .fixed_decimals(decimals)
            .clamping(egui::SliderClamping::Always),
    );
    ui.end_row();
    if tip.is_empty() {
        r
    } else {
        l.on_hover_text(tip);
        r.on_hover_text(tip)
    }
}

/// Logarithmischer Schieberegler (für Gamma, Zoom).
pub fn slider_log(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    decimals: usize,
    tip: &str,
) -> Response {
    let l = ui.label(label);
    let r = ui.add(
        egui::Slider::new(value, range)
            .logarithmic(true)
            .fixed_decimals(decimals)
            .clamping(egui::SliderClamping::Always),
    );
    ui.end_row();
    l.on_hover_text(tip);
    r.on_hover_text(tip)
}

pub fn slider_u32(ui: &mut Ui, label: &str, value: &mut u32, range: RangeInclusive<u32>, tip: &str) -> Response {
    let l = ui.label(label);
    let r = ui.add(egui::Slider::new(value, range).clamping(egui::SliderClamping::Always));
    ui.end_row();
    l.on_hover_text(tip);
    r.on_hover_text(tip)
}

pub fn checkbox(ui: &mut Ui, label: &str, value: &mut bool, text: &str, tip: &str) -> Response {
    let l = ui.label(label);
    let r = ui.checkbox(value, text);
    ui.end_row();
    l.on_hover_text(tip);
    r.on_hover_text(tip)
}

/// Überschrift einer aufklappbaren Gruppe.
pub fn section(ui: &mut Ui, title: &str, open: bool, add: impl FnOnce(&mut Ui)) {
    egui::CollapsingHeader::new(egui::RichText::new(title).strong().size(15.0))
        .default_open(open)
        .show(ui, |ui| {
            ui.add_space(2.0);
            add(ui);
            ui.add_space(4.0);
        });
}
