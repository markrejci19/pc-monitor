#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod collectors;
mod i18n;
mod model;
mod ui;

use collectors::{spawn_collector_thread, HardwareCollector, TelemetryState};
use eframe::egui;
use std::time::Duration;

fn main() -> eframe::Result<()> {
    // Optional CLI diagnostic mode: PC_Monitor.exe --dump <output.json>
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--dump") {
        let out_path = args
            .get(pos + 1)
            .cloned()
            .unwrap_or_else(|| "snapshot.json".to_string());
        let mut collector = HardwareCollector::new();
        std::thread::sleep(Duration::from_millis(400));
        let snap = collector.sample();
        if let Ok(json) = serde_json::to_string_pretty(&snap) {
            let _ = std::fs::write(&out_path, json);
        }
        return Ok(());
    }

    let initial_lang = i18n::Language::load_saved();
    let state = TelemetryState::new();
    spawn_collector_thread(state.clone());

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(initial_lang.strings().window_title)
            .with_inner_size([1140.0, 760.0])
            .with_min_inner_size([740.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "PC Monitor",
        native_options,
        Box::new(move |cc| Ok(Box::new(ui::MonitorApp::new(cc, state, initial_lang)))),
    )
}
