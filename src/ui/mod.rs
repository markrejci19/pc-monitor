pub mod tabs;
pub mod widgets;

use crate::collectors::{win_power, TelemetryState};
use crate::model::{format_uptime, HistoryBuffer, SystemSnapshot};
use crate::ui::widgets::*;
use chrono::Local;
use eframe::egui::{self, Color32, RichText, Stroke};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Overview,
    ThermalPower,
    CpuRam,
    GpuDisk,
    Processes,
}

pub struct MonitorApp {
    state: Arc<TelemetryState>,
    active_tab: Tab,
    sort_proc_by_ram: bool,
    export_status: Option<String>,
}

impl MonitorApp {
    pub fn new(cc: &eframe::CreationContext<'_>, state: Arc<TelemetryState>) -> Self {
        configure_fonts(&cc.egui_ctx);
        configure_theme(&cc.egui_ctx);

        Self {
            state,
            active_tab: Tab::Overview,
            sort_proc_by_ram: false,
            export_status: None,
        }
    }

    fn export_snapshot_json(&mut self, snap: &SystemSnapshot) {
        let filename = format!(
            "pc_monitor_report_{}.json",
            Local::now().format("%Y%m%d_%H%M%S")
        );
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let path = dir.join(&filename);
        match serde_json::to_string_pretty(snap) {
            Ok(json) => match std::fs::write(&path, json) {
                Ok(_) => {
                    self.export_status = Some(format!("Đã lưu báo cáo: {}", path.display()));
                }
                Err(e) => {
                    self.export_status = Some(format!("Lỗi lưu file: {}", e));
                }
            },
            Err(e) => {
                self.export_status = Some(format!("Lỗi JSON: {}", e));
            }
        }
    }
}

impl eframe::App for MonitorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(400));

        let snap: SystemSnapshot = self
            .state
            .snapshot
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();
        let hist: HistoryBuffer = self
            .state
            .history
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();

        // Top Header + Tabs
        egui::TopBottomPanel::top("top_header")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(19, 23, 31))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("PC Monitor")
                                    .size(19.0)
                                    .strong()
                                    .color(ACCENT_CPU),
                            );
                            ui.label(
                                RichText::new("— Nhiệt độ, Nguồn điện & Tài nguyên")
                                    .size(14.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                        let sys_line = format!(
                            "{}  •  {} {}  •  {} {}  •  Uptime: {}",
                            snap.hostname,
                            snap.manufacturer,
                            snap.model,
                            snap.os_name,
                            snap.os_version,
                            format_uptime(snap.uptime_secs)
                        );
                        ui.label(RichText::new(sys_line).size(11.5).color(TEXT_MUTED));
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Export button
                        if ui.button("Xuất JSON").clicked() {
                            self.export_snapshot_json(&snap);
                        }

                        // Admin button / badge
                        if snap.is_admin {
                            pill_badge(ui, "Admin", COLOR_OK);
                        } else if ui
                            .button("Chạy quyền Admin")
                            .on_hover_text("Mở lại với quyền Administrator để đọc thêm cảm biến SMART/ACPI sâu hơn")
                            .clicked()
                        {
                            win_power::relaunch_as_admin();
                        }

                        // Pause/Resume
                        let paused = self.state.paused.load(Ordering::Relaxed);
                        if ui
                            .button(if paused { "Tiếp tục" } else { "Tạm dừng" })
                            .clicked()
                        {
                            self.state.paused.store(!paused, Ordering::Relaxed);
                        }

                        // Refresh interval selector
                        let cur_ms = self.state.interval_ms.load(Ordering::Relaxed);
                        for (ms, lbl) in [(2000u64, "2s"), (1000, "1s"), (500, "0.5s")] {
                            if ui.selectable_label(cur_ms == ms, lbl).clicked() {
                                self.state.interval_ms.store(ms, Ordering::Relaxed);
                            }
                        }
                        ui.label(RichText::new("Cập nhật:").size(11.5).color(TEXT_MUTED));
                    });
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    tab_button(ui, &mut self.active_tab, Tab::Overview, "Tổng quan");
                    tab_button(
                        ui,
                        &mut self.active_tab,
                        Tab::ThermalPower,
                        "Nhiệt độ & Nguồn điện",
                    );
                    tab_button(ui, &mut self.active_tab, Tab::CpuRam, "CPU & RAM");
                    tab_button(ui, &mut self.active_tab, Tab::GpuDisk, "GPU & Ổ đĩa");
                    tab_button(ui, &mut self.active_tab, Tab::Processes, "Tiến trình");
                });
            });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("bottom_bar")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(19, 23, 31))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(16.0, 5.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(msg) = &self.export_status {
                        ui.label(RichText::new(msg).size(11.5).color(ACCENT_POWER));
                    } else {
                        ui.label(
                            RichText::new("Cập nhật trực tiếp từ Windows WMI / DXGI / Battery IOCTL / NVML")
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Lần đo gần nhất: {}", snap.timestamp))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    });
                });
            });

        // Main scrollable content
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_DARK)
                    .inner_margin(egui::Margin::same(14.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.active_tab {
                        Tab::Overview => tabs::render_overview(ui, &snap, &hist),
                        Tab::ThermalPower => tabs::render_thermal_power(ui, &snap, &hist),
                        Tab::CpuRam => tabs::render_cpu_ram(ui, &snap, &hist),
                        Tab::GpuDisk => tabs::render_gpu_disk(ui, &snap, &hist),
                        Tab::Processes => {
                            tabs::render_processes(ui, &snap, &mut self.sort_proc_by_ram)
                        }
                    });
            });
    }
}

fn tab_button(ui: &mut egui::Ui, active: &mut Tab, tab: Tab, label: &str) {
    let selected = *active == tab;
    let fill = if selected {
        Color32::from_rgba_unmultiplied(56, 189, 248, 38)
    } else {
        Color32::TRANSPARENT
    };
    let text_color = if selected { ACCENT_CPU } else { TEXT_MUTED };
    let btn = egui::Button::new(RichText::new(label).size(13.0).strong().color(text_color))
        .fill(fill)
        .stroke(if selected {
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 120))
        } else {
            Stroke::NONE
        })
        .rounding(7.0);
    if ui.add(btn).clicked() {
        *active = tab;
    }
}

fn configure_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_DARK;
    visuals.panel_fill = BG_DARK;
    visuals.faint_bg_color = Color32::from_rgb(28, 33, 44);
    visuals.widgets.noninteractive.fg_stroke.color = TEXT_PRIMARY;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(33, 40, 54);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(45, 55, 74);
    visuals.widgets.active.bg_fill = Color32::from_rgb(56, 70, 96);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(56, 189, 248, 60);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_CPU);
    ctx.set_visuals(visuals);
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let candidates = [
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "C:\\Windows\\Fonts\\tahoma.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_vi".to_owned(), egui::FontData::from_owned(bytes));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "win_vi".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("win_vi".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}
