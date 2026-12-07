use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::VecDeque;

pub const BG_DARK: Color32 = Color32::from_rgb(15, 17, 23);
pub const BG_CARD: Color32 = Color32::from_rgb(23, 27, 36);
pub const BG_CARD_INNER: Color32 = Color32::from_rgb(30, 35, 48);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(44, 52, 68);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 242, 249);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);

pub const ACCENT_CPU: Color32 = Color32::from_rgb(56, 189, 248); // Sky cyan
pub const ACCENT_RAM: Color32 = Color32::from_rgb(167, 139, 250); // Violet
pub const ACCENT_TEMP: Color32 = Color32::from_rgb(251, 146, 60); // Orange
pub const ACCENT_POWER: Color32 = Color32::from_rgb(52, 211, 153); // Emerald
pub const ACCENT_DISK: Color32 = Color32::from_rgb(96, 165, 250); // Blue
pub const ACCENT_GPU: Color32 = Color32::from_rgb(244, 114, 182); // Pink

pub const COLOR_OK: Color32 = Color32::from_rgb(52, 211, 153);
pub const COLOR_WARN: Color32 = Color32::from_rgb(250, 204, 21);
pub const COLOR_HOT: Color32 = Color32::from_rgb(248, 113, 113);

pub fn temp_color(temp_c: f32) -> Color32 {
    if temp_c >= 80.0 {
        COLOR_HOT
    } else if temp_c >= 65.0 {
        COLOR_WARN
    } else {
        COLOR_OK
    }
}

pub fn usage_color(pct: f32, default_accent: Color32) -> Color32 {
    if pct >= 90.0 {
        COLOR_HOT
    } else if pct >= 75.0 {
        COLOR_WARN
    } else {
        default_accent
    }
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(10.0)
        .inner_margin(egui::Margin::same(14.0))
}

pub fn inner_box_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD_INNER)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 45, 60)))
        .rounding(7.0)
        .inner_margin(egui::Margin::same(10.0))
}

pub fn card_header(ui: &mut egui::Ui, title: &str, badge: Option<(&str, Color32)>, accent: Color32) {
    ui.horizontal(|ui| {
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
        ui.painter()
            .circle_filled(dot_rect.center(), 4.5, accent);
        ui.label(
            RichText::new(title)
                .size(15.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        if let Some((text, color)) = badge {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                pill_badge(ui, text, color);
            });
        }
    });
    ui.add_space(6.0);
}

pub fn pill_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 32);
    let border = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110);
    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(12.0)
        .inner_margin(egui::Margin::symmetric(8.0, 2.5))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).strong().color(color));
        });
}

pub fn kv_row(ui: &mut egui::Ui, key: &str, value: &str) {
    kv_row_colored(ui, key, value, TEXT_PRIMARY);
}

pub fn kv_row_colored(ui: &mut egui::Ui, key: &str, value: &str, val_color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(12.5).color(TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).size(12.5).strong().color(val_color));
        });
    });
}

pub fn sleek_bar(ui: &mut egui::Ui, fraction: f32, height: f32, color: Color32, label: Option<&str>) {
    let frac = fraction.clamp(0.0, 1.0);
    let desired = Vec2::new(ui.available_width(), height);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter();
    let rounding = (height * 0.45).min(6.0);

    painter.rect_filled(rect, rounding, Color32::from_rgb(34, 40, 54));
    if frac > 0.005 {
        let fill_w = (rect.width() * frac).max(height * 0.6);
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w.min(rect.width()), height));
        painter.rect_filled(fill_rect, rounding, color);
    }

    if let Some(txt) = label {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            txt,
            egui::FontId::proportional(11.0),
            TEXT_PRIMARY,
        );
    }
}

pub fn sparkline_chart(
    ui: &mut egui::Ui,
    data: &VecDeque<f32>,
    max_y_opt: Option<f32>,
    height: f32,
    color: Color32,
    unit: &str,
    empty_label: &str,
) {
    let desired = Vec2::new(ui.available_width(), height);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter();

    // Background
    painter.rect_filled(rect, 6.0, Color32::from_rgb(17, 21, 29));
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, Color32::from_rgb(34, 41, 56)));

    // Grid lines
    for i in 1..=3 {
        let y = rect.top() + rect.height() * (i as f32 / 4.0);
        painter.line_segment(
            [Pos2::new(rect.left() + 2.0, y), Pos2::new(rect.right() - 2.0, y)],
            Stroke::new(0.7_f32, Color32::from_rgb(30, 36, 49)),
        );
    }

    if data.len() < 2 {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            empty_label,
            egui::FontId::proportional(11.0),
            TEXT_MUTED,
        );
        return;
    }

    let data_max = data.iter().copied().fold(0.0_f32, f32::max);
    let max_y = max_y_opt.unwrap_or_else(|| (data_max * 1.25).max(10.0));
    let pad = 4.0;
    let inner = rect.shrink(pad);
    let n = data.len();

    let mut points = Vec::with_capacity(n);
    for (i, &val) in data.iter().enumerate() {
        let x = inner.left() + (i as f32 / (n - 1).max(1) as f32) * inner.width();
        let norm = (val / max_y).clamp(0.0, 1.0);
        let y = inner.bottom() - norm * inner.height();
        points.push(Pos2::new(x, y));
    }

    // Subtle shaded vertical fill strips under curve
    let fill_color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36);
    for pair in points.windows(2) {
        let p0 = pair[0];
        let p1 = pair[1];
        let poly = vec![
            p0,
            p1,
            Pos2::new(p1.x, inner.bottom()),
            Pos2::new(p0.x, inner.bottom()),
        ];
        painter.add(egui::Shape::convex_polygon(poly, fill_color, Stroke::NONE));
    }

    // Main polyline
    painter.add(egui::Shape::line(points.clone(), Stroke::new(1.8_f32, color)));

    // Highlight latest point
    if let Some(&last) = points.last() {
        painter.circle_filled(last, 3.0, color);
    }

    // Top-right scale label
    painter.text(
        Pos2::new(rect.right() - 6.0, rect.top() + 5.0),
        egui::Align2::RIGHT_TOP,
        format!("{:.0}{}", max_y, unit),
        egui::FontId::proportional(10.0),
        TEXT_MUTED,
    );
}
