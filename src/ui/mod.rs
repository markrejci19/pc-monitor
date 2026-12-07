pub mod tabs;
pub mod widgets;

use crate::collectors::{win_power, TelemetryState};
use crate::i18n::Language;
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

enum ExportStatus {
    Saved(String),
    FileErr(String),
    JsonErr(String),
}

pub struct MonitorApp {
    state: Arc<TelemetryState>,
    active_tab: Tab,
    sort_proc_by_ram: bool,
    export_status: Option<ExportStatus>,
    language: Language,
    fonts_ja_first: bool,
}

impl MonitorApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        state: Arc<TelemetryState>,
        initial_lang: Language,
    ) -> Self {
        configure_fonts(&cc.egui_ctx, initial_lang);
        configure_theme(&cc.egui_ctx);

        Self {
            state,
            active_tab: Tab::Overview,
            sort_proc_by_ram: false,
            export_status: None,
            language: initial_lang,
            fonts_ja_first: initial_lang == Language::Ja,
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
                    self.export_status = Some(ExportStatus::Saved(path.display().to_string()));
                }
                Err(e) => {
                    self.export_status = Some(ExportStatus::FileErr(e.to_string()));
                }
            },
            Err(e) => {
                self.export_status = Some(ExportStatus::JsonErr(e.to_string()));
            }
        }
    }
}

impl eframe::App for MonitorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(400));

        let tr = self.language.strings();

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
                                RichText::new(tr.header_subtitle)
                                    .size(14.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                        let sys_line = format!(
                            "{}  •  {} {}  •  {} {}  •  {}: {}",
                            snap.hostname,
                            snap.manufacturer,
                            snap.model,
                            snap.os_name,
                            snap.os_version,
                            tr.uptime_label,
                            format_uptime(snap.uptime_secs)
                        );
                        ui.label(RichText::new(sys_line).size(11.5).color(TEXT_MUTED));
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Language selector
                        let prev_lang = self.language;
                        egui::ComboBox::from_id_salt("language_selector")
                            .width(66.0)
                            .selected_text(RichText::new(self.language.code()).strong())
                            .show_ui(ui, |ui| {
                                for &lang in Language::ALL {
                                    ui.selectable_value(
                                        &mut self.language,
                                        lang,
                                        lang.display_label(),
                                    );
                                }
                            })
                            .response
                            .on_hover_text(tr.tooltip_language);
                        if self.language != prev_lang {
                            self.language.save();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                                self.language.strings().window_title.to_string(),
                            ));
                            let want_ja_first = self.language == Language::Ja;
                            if want_ja_first != self.fonts_ja_first {
                                configure_fonts(ctx, self.language);
                                self.fonts_ja_first = want_ja_first;
                            }
                        }

                        // Export button
                        if ui.button(tr.btn_export_json).clicked() {
                            self.export_snapshot_json(&snap);
                        }

                        // Admin button / badge
                        if snap.is_admin {
                            pill_badge(ui, tr.badge_admin, COLOR_OK);
                        } else if ui
                            .button(tr.btn_run_admin)
                            .on_hover_text(tr.tooltip_run_admin)
                            .clicked()
                        {
                            win_power::relaunch_as_admin();
                        }

                        // Pause/Resume
                        let paused = self.state.paused.load(Ordering::Relaxed);
                        if ui
                            .button(if paused { tr.btn_resume } else { tr.btn_pause })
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
                        ui.label(RichText::new(tr.label_refresh).size(11.5).color(TEXT_MUTED));
                    });
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    tab_button(ui, &mut self.active_tab, Tab::Overview, tr.tab_overview);
                    tab_button(
                        ui,
                        &mut self.active_tab,
                        Tab::ThermalPower,
                        tr.tab_thermal_power,
                    );
                    tab_button(ui, &mut self.active_tab, Tab::CpuRam, tr.tab_cpu_ram);
                    tab_button(ui, &mut self.active_tab, Tab::GpuDisk, tr.tab_gpu_disk);
                    tab_button(ui, &mut self.active_tab, Tab::Processes, tr.tab_processes);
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
                    if let Some(status) = &self.export_status {
                        let msg = match status {
                            ExportStatus::Saved(p) => format!("{} {}", tr.export_saved_prefix, p),
                            ExportStatus::FileErr(e) => {
                                format!("{} {}", tr.export_file_err_prefix, e)
                            }
                            ExportStatus::JsonErr(e) => {
                                format!("{} {}", tr.export_json_err_prefix, e)
                            }
                        };
                        ui.label(RichText::new(msg).size(11.5).color(ACCENT_POWER));
                    } else {
                        ui.label(
                            RichText::new(tr.status_live_sources)
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                tr.status_last_updated, snap.timestamp
                            ))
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
                        Tab::Overview => tabs::render_overview(ui, &snap, &hist, tr),
                        Tab::ThermalPower => tabs::render_thermal_power(ui, &snap, &hist, tr),
                        Tab::CpuRam => tabs::render_cpu_ram(ui, &snap, &hist, tr),
                        Tab::GpuDisk => tabs::render_gpu_disk(ui, &snap, &hist, tr),
                        Tab::Processes => {
                            tabs::render_processes(ui, &snap, &mut self.sort_proc_by_ram, tr)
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

fn load_first_font(fonts: &mut egui::FontDefinitions, key: &str, paths: &[&str]) -> bool {
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(key.to_owned(), egui::FontData::from_owned(bytes));
            return true;
        }
    }
    false
}

fn configure_fonts(ctx: &egui::Context, initial_lang: Language) {
    let mut fonts = egui::FontDefinitions::default();
    let mut ordered_keys: Vec<String> = Vec::new();

    // Primary Latin + Vietnamese + European diacritics
    if load_first_font(
        &mut fonts,
        "win_latin",
        &[
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "C:\\Windows\\Fonts\\tahoma.ttf",
        ],
    ) {
        ordered_keys.push("win_latin".to_owned());
    }

    // CJK fallbacks (order Japanese before Chinese if initial language is Japanese)
    let cjk_groups: &[(&str, &[&str])] = if initial_lang == Language::Ja {
        &[
            (
                "win_ja",
                &[
                    "C:\\Windows\\Fonts\\YuGothR.ttc",
                    "C:\\Windows\\Fonts\\meiryo.ttc",
                    "C:\\Windows\\Fonts\\msgothic.ttc",
                ],
            ),
            (
                "win_zh",
                &[
                    "C:\\Windows\\Fonts\\msyh.ttc",
                    "C:\\Windows\\Fonts\\simhei.ttf",
                    "C:\\Windows\\Fonts\\simsun.ttc",
                ],
            ),
            ("win_ko", &["C:\\Windows\\Fonts\\malgun.ttf"]),
        ]
    } else {
        &[
            (
                "win_zh",
                &[
                    "C:\\Windows\\Fonts\\msyh.ttc",
                    "C:\\Windows\\Fonts\\simhei.ttf",
                    "C:\\Windows\\Fonts\\simsun.ttc",
                ],
            ),
            (
                "win_ja",
                &[
                    "C:\\Windows\\Fonts\\YuGothR.ttc",
                    "C:\\Windows\\Fonts\\meiryo.ttc",
                    "C:\\Windows\\Fonts\\msgothic.ttc",
                ],
            ),
            ("win_ko", &["C:\\Windows\\Fonts\\malgun.ttf"]),
        ]
    };

    for (key, paths) in cjk_groups {
        if load_first_font(&mut fonts, key, paths) {
            ordered_keys.push((*key).to_owned());
        }
    }

    if !ordered_keys.is_empty() {
        let prop = fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default();
        for (idx, key) in ordered_keys.iter().enumerate() {
            prop.insert(idx, key.clone());
        }

        let mono = fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default();
        for key in &ordered_keys {
            mono.push(key.clone());
        }
    }

    ctx.set_fonts(fonts);
}
