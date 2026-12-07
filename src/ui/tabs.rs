use crate::model::{format_bytes, HistoryBuffer, SystemSnapshot};
use crate::ui::widgets::*;
use eframe::egui::{self, RichText};

pub fn render_overview(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    let avail_w = ui.available_width();
    let two_col = avail_w >= 760.0;

    if two_col {
        // Row 1: Temperature + Power
        ui.columns(2, |cols| {
            overview_thermal_card(&mut cols[0], snap, hist);
            overview_power_card(&mut cols[1], snap, hist);
        });
        ui.add_space(10.0);

        // Row 2: CPU + RAM
        ui.columns(2, |cols| {
            overview_cpu_card(&mut cols[0], snap, hist);
            overview_ram_card(&mut cols[1], snap, hist);
        });
        ui.add_space(10.0);

        // Row 3: GPU + Disk
        ui.columns(2, |cols| {
            overview_gpu_card(&mut cols[0], snap, hist);
            overview_disk_card(&mut cols[1], snap, hist);
        });
    } else {
        overview_thermal_card(ui, snap, hist);
        ui.add_space(10.0);
        overview_power_card(ui, snap, hist);
        ui.add_space(10.0);
        overview_cpu_card(ui, snap, hist);
        ui.add_space(10.0);
        overview_ram_card(ui, snap, hist);
        ui.add_space(10.0);
        overview_gpu_card(ui, snap, hist);
        ui.add_space(10.0);
        overview_disk_card(ui, snap, hist);
    }
}

fn overview_thermal_card(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    card_frame().show(ui, |ui| {
        let max_t = snap
            .thermals
            .iter()
            .map(|t| t.current_c)
            .fold(0.0_f32, f32::max);
        let badge = if max_t > 0.0 {
            let status = if max_t >= 80.0 {
                "Nóng"
            } else if max_t >= 65.0 {
                "Ấm"
            } else {
                "Ổn định"
            };
            Some((status, temp_color(max_t)))
        } else {
            Some(("Đang đọc", TEXT_MUTED))
        };

        card_header(ui, "Nhiệt độ hệ thống", badge, ACCENT_TEMP);

        ui.horizontal(|ui| {
            if max_t > 0.0 {
                ui.label(
                    RichText::new(format!("{:.1} °C", max_t))
                        .size(28.0)
                        .strong()
                        .color(temp_color(max_t)),
                );
            } else {
                ui.label(RichText::new("-- °C").size(28.0).strong().color(TEXT_MUTED));
            }
            ui.add_space(12.0);
            ui.vertical(|ui| {
                if let Some(first) = snap.thermals.first() {
                    ui.label(
                        RichText::new(&first.name)
                            .size(12.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Thấp nhất: {:.1}°C  •  Cao nhất: {:.1}°C",
                            first.min_c, first.max_c
                        ))
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                } else {
                    ui.label(
                        RichText::new("Không tìm thấy cảm biến ACPI/SMART")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                }
            });
        });

        ui.add_space(6.0);
        sparkline_chart(ui, &hist.max_temp_c, Some(100.0), 58.0, ACCENT_TEMP, "°C");
        ui.add_space(6.0);

        for t in snap.thermals.iter().take(4) {
            kv_row_colored(
                ui,
                &format!("{} [{}]", t.name, t.source),
                &format!("{:.1} °C", t.current_c),
                temp_color(t.current_c),
            );
        }
    });
}

fn overview_power_card(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    card_frame().show(ui, |ui| {
        let p = &snap.power;
        let badge_color = if p.charging {
            ACCENT_POWER
        } else if p.ac_online {
            ACCENT_CPU
        } else {
            COLOR_WARN
        };
        let badge_text = if p.charging {
            "Đang sạc"
        } else if p.ac_online {
            "Cắm nguồn AC"
        } else {
            "Dùng pin"
        };
        card_header(ui, "Nguồn điện & Công suất", Some((badge_text, badge_color)), ACCENT_POWER);

        // Primary power headline: Power pushed in (charge rate) or system/discharge wattage
        let (big_val, sub_label) = if let Some(cw) = p.charge_rate_w {
            (format!("+{:.2} W", cw), "Công suất sạc đẩy vào pin".to_string())
        } else if let Some(dw) = p.discharge_rate_w {
            (format!("-{:.2} W", dw), "Công suất tiêu thụ từ pin".to_string())
        } else if let Some(mw) = p.system_power_meter_w {
            (format!("{:.2} W", mw), "Công suất nguồn hệ thống".to_string())
        } else if let Some(est) = p.estimated_total_draw_w {
            (format!("{:.2} W", est), "Công suất linh kiện đo được".to_string())
        } else if let Some(v) = p.voltage_v {
            (
                format!("{:.2} V", v),
                if p.ac_online {
                    "Điện áp nguồn (Pin đầy / Duy trì 0W)".to_string()
                } else {
                    "Điện áp pin hiện tại".to_string()
                },
            )
        } else {
            ("-- W".to_string(), p.status_text.clone())
        };

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(big_val)
                    .size(28.0)
                    .strong()
                    .color(ACCENT_POWER),
            );
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(sub_label).size(12.0).color(TEXT_PRIMARY));
                ui.label(RichText::new(&p.status_text).size(11.5).color(TEXT_MUTED));
            });
        });

        ui.add_space(6.0);
        sparkline_chart(ui, &hist.power_w, None, 58.0, ACCENT_POWER, "W");
        ui.add_space(6.0);

        if let Some(v) = p.voltage_v {
            let amp_str = p
                .current_a
                .map(|a| format!("  ({:.2} A)", a))
                .unwrap_or_default();
            kv_row(ui, "Điện áp nguồn / pin", &format!("{:.2} V{}", v, amp_str));
        }
        if let Some(pct) = p.battery_pct {
            let cap_str = match (p.remaining_capacity_wh, p.full_charged_capacity_wh) {
                (Some(r), Some(f)) => format!("{:.1}% ({:.1} / {:.1} Wh)", pct, r, f),
                _ => format!("{:.0}%", pct),
            };
            kv_row(ui, "Mức pin hiện tại", &cap_str);
        }
        if let Some(health) = p.battery_health_pct {
            let cycles = p
                .cycle_count
                .map(|c| format!("  •  {} chu kỳ", c))
                .unwrap_or_default();
            kv_row_colored(
                ui,
                "Sức khỏe pin",
                &format!("{:.1}%{}", health, cycles),
                if health >= 80.0 { COLOR_OK } else { COLOR_WARN },
            );
        } else if let Some(c) = p.cycle_count {
            kv_row(ui, "Số chu kỳ sạc pin", &format!("{} lần", c));
        }
        if let Some(gpu_w) = p.gpu_power_w {
            kv_row(ui, "Công suất GPU", &format!("{:.1} W", gpu_w));
        }
    });
}

fn overview_cpu_card(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    card_frame().show(ui, |ui| {
        let c = &snap.cpu;
        let col = usage_color(c.total_usage_pct, ACCENT_CPU);
        card_header(
            ui,
            "CPU",
            Some((&format!("{:.2} GHz", c.current_clock_mhz as f32 / 1000.0), ACCENT_CPU)),
            ACCENT_CPU,
        );

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{:.1}%", c.total_usage_pct))
                    .size(28.0)
                    .strong()
                    .color(col),
            );
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(&c.name).size(12.0).color(TEXT_PRIMARY));
                ui.label(
                    RichText::new(format!(
                        "{} nhân / {} luồng  •  {} tiến trình",
                        c.physical_cores, c.logical_cores, c.process_count
                    ))
                    .size(11.5)
                    .color(TEXT_MUTED),
                );
            });
        });

        ui.add_space(6.0);
        sparkline_chart(ui, &hist.cpu_pct, Some(100.0), 58.0, ACCENT_CPU, "%");
        ui.add_space(6.0);

        kv_row(
            ui,
            "Xung nhịp hiện tại / tối đa",
            &format!(
                "{:.2} GHz / {:.2} GHz",
                c.current_clock_mhz as f32 / 1000.0,
                c.max_clock_mhz as f32 / 1000.0
            ),
        );
        if let Some(v) = c.voltage_v {
            kv_row(ui, "Điện áp CPU (Core)", &format!("{:.2} V", v));
        }
        if let Some(w) = c.package_power_w {
            kv_row(ui, "Công suất CPU Package", &format!("{:.1} W", w));
        }
    });
}

fn overview_ram_card(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    card_frame().show(ui, |ui| {
        let r = &snap.ram;
        let col = usage_color(r.usage_pct, ACCENT_RAM);
        let speed_badge = r
            .dimms
            .first()
            .filter(|d| d.speed_mhz > 0)
            .map(|d| format!("{} MHz", d.speed_mhz));
        card_header(
            ui,
            "RAM (Bộ nhớ)",
            speed_badge.as_deref().map(|s| (s, ACCENT_RAM)),
            ACCENT_RAM,
        );

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{:.1}%", r.usage_pct))
                    .size(28.0)
                    .strong()
                    .color(col),
            );
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} / {}",
                        format_bytes(r.used_bytes),
                        format_bytes(r.total_bytes)
                    ))
                    .size(12.5)
                    .strong()
                    .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(format!(
                        "Còn trống: {}  •  {} khe cắm",
                        format_bytes(r.available_bytes),
                        r.dimms.len()
                    ))
                    .size(11.5)
                    .color(TEXT_MUTED),
                );
            });
        });

        ui.add_space(6.0);
        sparkline_chart(ui, &hist.ram_pct, Some(100.0), 58.0, ACCENT_RAM, "%");
        ui.add_space(6.0);

        sleek_bar(ui, r.usage_pct / 100.0, 10.0, col, None);
        ui.add_space(4.0);
        kv_row(
            ui,
            "Bộ nhớ ảo (Swap / Pagefile)",
            &format!(
                "{} / {}",
                format_bytes(r.swap_used_bytes),
                format_bytes(r.swap_total_bytes)
            ),
        );
        if let Some(v) = r.dimms.first().and_then(|d| d.voltage_v) {
            kv_row(ui, "Điện áp RAM (DIMM)", &format!("{:.2} V", v));
        }
    });
}

fn overview_gpu_card(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    card_frame().show(ui, |ui| {
        let primary = snap.gpus.first();
        let badge = primary.map(|g| (g.vendor.as_str(), ACCENT_GPU));
        card_header(ui, "GPU (Đồ họa)", badge, ACCENT_GPU);

        if let Some(g) = primary {
            let col = usage_color(g.utilization_total_pct, ACCENT_GPU);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{:.1}%", g.utilization_total_pct))
                        .size(28.0)
                        .strong()
                        .color(col),
                );
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&g.name).size(12.0).color(TEXT_PRIMARY));
                    ui.label(
                        RichText::new(format!("Driver: {}", g.driver_version))
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                });
            });

            ui.add_space(6.0);
            sparkline_chart(ui, &hist.gpu_pct, Some(100.0), 54.0, ACCENT_GPU, "%");
            ui.add_space(6.0);

            kv_row(
                ui,
                "VRAM chuyên dụng",
                &format!(
                    "{} / {}",
                    format_bytes(g.dedicated_vram_used_bytes),
                    format_bytes(g.dedicated_vram_total_bytes)
                ),
            );
            kv_row(
                ui,
                "Bộ nhớ GPU chia sẻ",
                &format!(
                    "{} / {}",
                    format_bytes(g.shared_mem_used_bytes),
                    format_bytes(g.shared_mem_total_bytes)
                ),
            );
            if let Some(t) = g.temperature_c {
                kv_row_colored(ui, "Nhiệt độ GPU", &format!("{:.1} °C", t), temp_color(t));
            }
            if let Some(w) = g.power_draw_w {
                kv_row_colored(ui, "Công suất GPU", &format!("{:.1} W", w), ACCENT_POWER);
            }
        } else {
            ui.label(RichText::new("Không phát hiện GPU").color(TEXT_MUTED));
        }
    });
}

fn overview_disk_card(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    card_frame().show(ui, |ui| {
        let total_rw: f64 = snap
            .disks_physical
            .iter()
            .map(|d| (d.read_bytes_per_sec + d.write_bytes_per_sec) as f64 / (1024.0 * 1024.0))
            .sum();
        card_header(
            ui,
            "Ổ đĩa (Storage)",
            Some((&format!("{:.1} MB/s", total_rw), ACCENT_DISK)),
            ACCENT_DISK,
        );

        sparkline_chart(ui, &hist.disk_mb_s, None, 54.0, ACCENT_DISK, " MB/s");
        ui.add_space(6.0);

        for pd in snap.disks_physical.iter().take(2) {
            kv_row(
                ui,
                &format!("{} ({} • {})", pd.model, pd.media_type, pd.bus_type),
                &format!("{} • {}", format_bytes(pd.size_bytes), pd.health_status),
            );
        }
        ui.add_space(4.0);
        for ld in snap.disks_logical.iter().take(4) {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} ({})", ld.mount_point, ld.file_system))
                        .size(12.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} / {} ({:.0}%)",
                            format_bytes(ld.used_bytes),
                            format_bytes(ld.total_bytes),
                            ld.usage_pct
                        ))
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                });
            });
            sleek_bar(
                ui,
                ld.usage_pct / 100.0,
                7.0,
                usage_color(ld.usage_pct, ACCENT_DISK),
                None,
            );
            ui.add_space(3.0);
        }
    });
}

// =========================================================================
// TAB 2: THERMAL & POWER DETAIL
// =========================================================================
pub fn render_thermal_power(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    // Thermal section
    card_frame().show(ui, |ui| {
        card_header(
            ui,
            "Chi tiết cảm biến Nhiệt độ",
            Some((&format!("{} cảm biến", snap.thermals.len()), ACCENT_TEMP)),
            ACCENT_TEMP,
        );

        sparkline_chart(ui, &hist.max_temp_c, Some(100.0), 85.0, ACCENT_TEMP, "°C");
        ui.add_space(10.0);

        if snap.thermals.is_empty() {
            ui.label(
                RichText::new(
                    "Chưa đọc được cảm biến nhiệt độ. Hãy thử chạy ứng dụng với quyền Administrator.",
                )
                .color(TEXT_MUTED),
            );
        } else {
            egui::Grid::new("thermal_table")
                .num_columns(5)
                .spacing([16.0, 8.0])
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Cảm biến", "Nguồn", "Hiện tại", "Thấp nhất", "Cao nhất"] {
                        ui.label(RichText::new(h).strong().size(12.5).color(TEXT_MUTED));
                    }
                    ui.end_row();

                    for t in &snap.thermals {
                        ui.label(RichText::new(&t.name).color(TEXT_PRIMARY));
                        ui.label(RichText::new(&t.source).color(TEXT_MUTED));
                        ui.label(
                            RichText::new(format!("{:.1} °C", t.current_c))
                                .strong()
                                .color(temp_color(t.current_c)),
                        );
                        ui.label(RichText::new(format!("{:.1} °C", t.min_c)).color(COLOR_OK));
                        ui.label(
                            RichText::new(format!("{:.1} °C", t.max_c))
                                .color(temp_color(t.max_c)),
                        );
                        ui.end_row();
                    }
                });
        }
    });

    ui.add_space(12.0);

    // Power & Electrical Diagnostics
    card_frame().show(ui, |ui| {
        let p = &snap.power;
        card_header(
            ui,
            "Chi tiết Nguồn điện, Công suất & Pin",
            Some((&p.status_text, ACCENT_POWER)),
            ACCENT_POWER,
        );

        sparkline_chart(ui, &hist.power_w, None, 80.0, ACCENT_POWER, "W");
        ui.add_space(10.0);

        ui.columns(2, |cols| {
            // Left: Power Input / Wattage / Voltages
            inner_box_frame().show(&mut cols[0], |ui| {
                ui.label(
                    RichText::new("Thông số điện năng đẩy vào & tiêu thụ")
                        .strong()
                        .size(13.5)
                        .color(ACCENT_POWER),
                );
                ui.add_space(6.0);

                kv_row(
                    ui,
                    "Nguồn cắm trực tiếp (AC)",
                    if p.ac_online { "Đã kết nối" } else { "Ngắt kết nối" },
                );
                kv_row_colored(
                    ui,
                    "Công suất sạc đẩy vào pin",
                    &p.charge_rate_w
                        .map(|w| format!("{:.2} W ({:.0} mW)", w, w * 1000.0))
                        .unwrap_or_else(|| {
                            if p.ac_online && p.has_battery {
                                "0.00 W (Pin đã đầy / Duy trì)".into()
                            } else {
                                "Không sạc".into()
                            }
                        }),
                    ACCENT_POWER,
                );
                kv_row(
                    ui,
                    "Công suất xả từ pin",
                    &p.discharge_rate_w
                        .map(|w| format!("{:.2} W ({:.0} mW)", w, w * 1000.0))
                        .unwrap_or_else(|| "0.00 W".into()),
                );
                kv_row(
                    ui,
                    "Điện áp nguồn / pin (Voltage)",
                    &p.voltage_v
                        .map(|v| format!("{:.3} V ({:.0} mV)", v, v * 1000.0))
                        .unwrap_or_else(|| "Không hỗ trợ".into()),
                );
                kv_row(
                    ui,
                    "Cường độ dòng điện tức thời",
                    &p.current_a
                        .map(|a| format!("{:.2} A", a))
                        .unwrap_or_else(|| "0.00 A".into()),
                );
                if let Some(pm) = p.system_power_meter_w {
                    kv_row_colored(
                        ui,
                        "ACPI System Power Meter",
                        &format!("{:.2} W", pm),
                        ACCENT_POWER,
                    );
                }
                if let Some(cw) = p.cpu_package_power_w {
                    kv_row(ui, "Công suất CPU Package", &format!("{:.2} W", cw));
                }
                if let Some(gw) = p.gpu_power_w {
                    kv_row(ui, "Công suất GPU", &format!("{:.2} W", gw));
                }
                if let Some(cv) = snap.cpu.voltage_v {
                    kv_row(ui, "Điện áp CPU (Vcore)", &format!("{:.2} V", cv));
                }
                if let Some(rv) = snap.ram.dimms.first().and_then(|d| d.voltage_v) {
                    kv_row(ui, "Điện áp RAM (DIMM)", &format!("{:.2} V", rv));
                }
            });

            // Right: Battery Health & Capacity
            inner_box_frame().show(&mut cols[1], |ui| {
                ui.label(
                    RichText::new("Thông số Pin & Độ bền")
                        .strong()
                        .size(13.5)
                        .color(ACCENT_CPU),
                );
                ui.add_space(6.0);

                if !p.has_battery {
                    ui.label(
                        RichText::new("Máy tính này không có pin (PC để bàn / nguồn AC trực tiếp).")
                            .color(TEXT_MUTED),
                    );
                } else {
                    if let Some(pct) = p.battery_pct {
                        kv_row_colored(
                            ui,
                            "Phần trăm pin",
                            &format!("{:.1}%", pct),
                            if pct > 25.0 { COLOR_OK } else { COLOR_HOT },
                        );
                        sleek_bar(ui, pct / 100.0, 9.0, ACCENT_POWER, None);
                        ui.add_space(4.0);
                    }
                    kv_row(
                        ui,
                        "Dung lượng hiện tại",
                        &p.remaining_capacity_wh
                            .map(|w| format!("{:.2} Wh ({:.0} mWh)", w, w * 1000.0))
                            .unwrap_or_else(|| "--".into()),
                    );
                    kv_row(
                        ui,
                        "Dung lượng sạc đầy thực tế",
                        &p.full_charged_capacity_wh
                            .map(|w| format!("{:.2} Wh ({:.0} mWh)", w, w * 1000.0))
                            .unwrap_or_else(|| "--".into()),
                    );
                    kv_row(
                        ui,
                        "Dung lượng thiết kế (Design)",
                        &p.design_capacity_wh
                            .map(|w| format!("{:.2} Wh ({:.0} mWh)", w, w * 1000.0))
                            .unwrap_or_else(|| "--".into()),
                    );
                    if let Some(health) = p.battery_health_pct {
                        let wear = (100.0 - health).max(0.0);
                        kv_row_colored(
                            ui,
                            "Sức khỏe pin / Độ chai",
                            &format!("{:.1}% (Chai {:.1}%)", health, wear),
                            if health >= 80.0 {
                                COLOR_OK
                            } else if health >= 60.0 {
                                COLOR_WARN
                            } else {
                                COLOR_HOT
                            },
                        );
                    }
                    if let Some(cyc) = p.cycle_count {
                        kv_row(ui, "Số chu kỳ sạc (Cycle Count)", &format!("{} chu kỳ", cyc));
                    }
                    if !p.battery_chemistry.is_empty() {
                        kv_row(ui, "Công nghệ pin", &p.battery_chemistry);
                    }
                    if let Some(mins) = p.estimated_runtime_mins {
                        kv_row(
                            ui,
                            "Thời gian sử dụng ước tính",
                            &format!("{} giờ {} phút", mins / 60, mins % 60),
                        );
                    }
                }
            });
        });

        ui.add_space(10.0);
        if snap.lhm_detected && !snap.extra_sensors.is_empty() {
            inner_box_frame().show(ui, |ui| {
                ui.label(
                    RichText::new("Cảm biến mở rộng từ LibreHardwareMonitor (WMI)")
                        .strong()
                        .color(ACCENT_POWER),
                );
                ui.add_space(4.0);
                egui::Grid::new("lhm_sensors_grid")
                    .num_columns(3)
                    .spacing([18.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for s in snap.extra_sensors.iter().take(30) {
                            ui.label(RichText::new(&s.category).size(11.5).color(TEXT_MUTED));
                            ui.label(RichText::new(&s.name).size(12.0).color(TEXT_PRIMARY));
                            ui.label(
                                RichText::new(format!("{:.2} {}", s.value, s.unit))
                                    .strong()
                                    .size(12.0)
                                    .color(ACCENT_CPU),
                            );
                            ui.end_row();
                        }
                    });
            });
        } else {
            ui.label(
                RichText::new(
                    "Ghi chú: Trên laptop, khi pin đã đầy và cắm sạc, bộ điều khiển sạc duy trì 0W vào pin. Rút sạc hoặc khi pin < 95% cắm sạc sẽ hiển thị chính xác công suất (W) & dòng (A) đi vào/ra pin. Nếu muốn đọc thêm điện áp các đường +12V/+5V/+3.3V & Intel RAPL CPU Watts từng nhân trên mainboard PC, có thể chạy kèm LibreHardwareMonitor (ứng dụng tự động nhận diện).",
                )
                .size(11.5)
                .color(TEXT_MUTED),
            );
        }
    });
}

// =========================================================================
// TAB 3: CPU & RAM DETAIL
// =========================================================================
pub fn render_cpu_ram(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    let c = &snap.cpu;
    card_frame().show(ui, |ui| {
        card_header(
            ui,
            &format!("Bộ vi xử lý — {}", c.name),
            Some((&format!("{:.1}%", c.total_usage_pct), usage_color(c.total_usage_pct, ACCENT_CPU))),
            ACCENT_CPU,
        );

        sparkline_chart(ui, &hist.cpu_pct, Some(100.0), 85.0, ACCENT_CPU, "%");
        ui.add_space(10.0);

        ui.columns(2, |cols| {
            kv_row(&mut cols[0], "Số nhân / Số luồng", &format!("{} nhân / {} luồng", c.physical_cores, c.logical_cores));
            kv_row(&mut cols[0], "Socket", if c.socket.is_empty() { "--" } else { &c.socket });
            kv_row(&mut cols[0], "Xung nhịp hiện tại", &format!("{:.2} GHz ({} MHz)", c.current_clock_mhz as f32 / 1000.0, c.current_clock_mhz));
            kv_row(&mut cols[0], "Xung nhịp cơ bản / tối đa", &format!("{} MHz / {} MHz", c.base_clock_mhz, c.max_clock_mhz));

            kv_row(&mut cols[1], "Bộ nhớ đệm L2 / L3", &format!("{} KB / {} KB", c.l2_cache_kb, c.l3_cache_kb));
            kv_row(
                &mut cols[1],
                "Điện áp lõi (Vcore)",
                &c.voltage_v.map(|v| format!("{:.2} V", v)).unwrap_or_else(|| "--".into()),
            );
            kv_row(&mut cols[1], "Tổng tiến trình đang chạy", &format!("{}", c.process_count));
            if let Some(w) = c.package_power_w {
                kv_row_colored(&mut cols[1], "Công suất CPU Package", &format!("{:.2} W", w), ACCENT_POWER);
            }
        });

        ui.add_space(10.0);
        ui.label(RichText::new("Tải theo từng luồng (Logical Cores)").strong().size(13.0).color(TEXT_PRIMARY));
        ui.add_space(6.0);

        let cols_count = if c.per_core_usage_pct.len() >= 8 { 4 } else { 2 };
        egui::Grid::new("per_core_grid")
            .num_columns(cols_count)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                let cell_w = ((ui.available_width() - 12.0 * (cols_count as f32 - 1.0)) / cols_count as f32).max(120.0);
                for (idx, &pct) in c.per_core_usage_pct.iter().enumerate() {
                    ui.allocate_ui(egui::vec2(cell_w, 34.0), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("Core #{}", idx)).size(11.5).color(TEXT_MUTED));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.0}%", pct))
                                        .size(11.5)
                                        .strong()
                                        .color(usage_color(pct, ACCENT_CPU)),
                                );
                            });
                        });
                        sleek_bar(ui, pct / 100.0, 8.0, usage_color(pct, ACCENT_CPU), None);
                    });
                    if (idx + 1) % cols_count == 0 {
                        ui.end_row();
                    }
                }
            });
    });

    ui.add_space(12.0);

    // RAM Detail
    let r = &snap.ram;
    card_frame().show(ui, |ui| {
        card_header(
            ui,
            "Bộ nhớ RAM chi tiết",
            Some((&format!("{} / {}", format_bytes(r.used_bytes), format_bytes(r.total_bytes)), ACCENT_RAM)),
            ACCENT_RAM,
        );

        sparkline_chart(ui, &hist.ram_pct, Some(100.0), 75.0, ACCENT_RAM, "%");
        ui.add_space(8.0);
        sleek_bar(
            ui,
            r.usage_pct / 100.0,
            16.0,
            usage_color(r.usage_pct, ACCENT_RAM),
            Some(&format!("Đang dùng {:.1}%", r.usage_pct)),
        );
        ui.add_space(8.0);

        ui.columns(2, |cols| {
            kv_row(&mut cols[0], "Tổng dung lượng RAM", &format_bytes(r.total_bytes));
            kv_row(&mut cols[0], "Đang sử dụng", &format_bytes(r.used_bytes));
            kv_row(&mut cols[1], "Còn trống (Available)", &format_bytes(r.available_bytes));
            kv_row(
                &mut cols[1],
                "Swap / Pagefile",
                &format!("{} / {}", format_bytes(r.swap_used_bytes), format_bytes(r.swap_total_bytes)),
            );
        });

        if !r.dimms.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new("Thông tin từng thanh RAM vật lý (DIMM)").strong().size(13.0).color(TEXT_PRIMARY));
            ui.add_space(4.0);
            egui::Grid::new("dimm_table")
                .num_columns(5)
                .spacing([18.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Khe cắm", "Nhà sản xuất", "Dung lượng", "Tốc độ Bus", "Điện áp"] {
                        ui.label(RichText::new(h).strong().size(12.0).color(TEXT_MUTED));
                    }
                    ui.end_row();
                    for d in &r.dimms {
                        ui.label(RichText::new(&d.slot).color(TEXT_PRIMARY));
                        ui.label(RichText::new(&d.manufacturer).color(TEXT_PRIMARY));
                        ui.label(RichText::new(format_bytes(d.capacity_bytes)).strong().color(ACCENT_RAM));
                        ui.label(RichText::new(format!("{} MHz", d.speed_mhz)).color(TEXT_PRIMARY));
                        ui.label(
                            RichText::new(
                                d.voltage_v
                                    .map(|v| format!("{:.2} V", v))
                                    .unwrap_or_else(|| "--".into()),
                            )
                            .color(ACCENT_POWER),
                        );
                        ui.end_row();
                    }
                });
        }
    });
}

// =========================================================================
// TAB 4: GPU & STORAGE DETAIL
// =========================================================================
pub fn render_gpu_disk(ui: &mut egui::Ui, snap: &SystemSnapshot, hist: &HistoryBuffer) {
    // GPUs
    card_frame().show(ui, |ui| {
        card_header(
            ui,
            "Card đồ họa (GPU)",
            Some((&format!("{} GPU", snap.gpus.len()), ACCENT_GPU)),
            ACCENT_GPU,
        );

        sparkline_chart(ui, &hist.gpu_pct, Some(100.0), 75.0, ACCENT_GPU, "%");
        ui.add_space(10.0);

        for g in &snap.gpus {
            inner_box_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&g.name).strong().size(14.5).color(TEXT_PRIMARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        pill_badge(ui, &g.vendor, ACCENT_GPU);
                    });
                });
                ui.add_space(6.0);

                ui.columns(2, |cols| {
                    kv_row(&mut cols[0], "Phiên bản Driver", if g.driver_version.is_empty() { "--" } else { &g.driver_version });
                    kv_row(
                        &mut cols[0],
                        "VRAM chuyên dụng",
                        &format!(
                            "{} / {}",
                            format_bytes(g.dedicated_vram_used_bytes),
                            format_bytes(g.dedicated_vram_total_bytes)
                        ),
                    );
                    kv_row(
                        &mut cols[0],
                        "Bộ nhớ chia sẻ (Shared)",
                        &format!(
                            "{} / {}",
                            format_bytes(g.shared_mem_used_bytes),
                            format_bytes(g.shared_mem_total_bytes)
                        ),
                    );
                    if !g.resolution.is_empty() {
                        let hz = g.refresh_rate_hz.map(|r| format!(" @ {} Hz", r)).unwrap_or_default();
                        kv_row(&mut cols[0], "Hiển thị", &format!("{}{}", g.resolution, hz));
                    }

                    kv_row_colored(
                        &mut cols[1],
                        "Tải GPU tổng",
                        &format!("{:.1}%", g.utilization_total_pct),
                        usage_color(g.utilization_total_pct, ACCENT_GPU),
                    );
                    kv_row(
                        &mut cols[1],
                        "3D / Copy / Decode / Encode",
                        &format!(
                            "{:.0}% / {:.0}% / {:.0}% / {:.0}%",
                            g.utilization_3d_pct,
                            g.utilization_copy_pct,
                            g.utilization_video_decode_pct,
                            g.utilization_video_encode_pct
                        ),
                    );
                    if let Some(t) = g.temperature_c {
                        kv_row_colored(&mut cols[1], "Nhiệt độ GPU", &format!("{:.1} °C", t), temp_color(t));
                    }
                    if let Some(w) = g.power_draw_w {
                        let lim = g.power_limit_w.map(|l| format!(" / {:.0} W", l)).unwrap_or_default();
                        kv_row_colored(&mut cols[1], "Công suất GPU", &format!("{:.1} W{}", w, lim), ACCENT_POWER);
                    }
                    if let Some(f) = g.fan_speed_pct {
                        kv_row(&mut cols[1], "Tốc độ quạt GPU", &format!("{}%", f));
                    }
                    if let (Some(cc), Some(mc)) = (g.core_clock_mhz, g.mem_clock_mhz) {
                        kv_row(&mut cols[1], "Xung Core / VRAM", &format!("{} MHz / {} MHz", cc, mc));
                    }
                });
            });
            ui.add_space(8.0);
        }
    });

    ui.add_space(12.0);

    // Physical & Logical Disks
    card_frame().show(ui, |ui| {
        card_header(
            ui,
            "Ổ đĩa vật lý & Phân vùng lưu trữ",
            Some((&format!("{} ổ đĩa", snap.disks_physical.len()), ACCENT_DISK)),
            ACCENT_DISK,
        );

        sparkline_chart(ui, &hist.disk_mb_s, None, 70.0, ACCENT_DISK, " MB/s");
        ui.add_space(10.0);

        for pd in &snap.disks_physical {
            inner_box_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} — {}", pd.index_label, pd.model))
                            .strong()
                            .size(13.5)
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        pill_badge(
                            ui,
                            &format!("{} • {}", pd.media_type, pd.bus_type),
                            ACCENT_DISK,
                        );
                    });
                });
                ui.add_space(4.0);
                ui.columns(2, |cols| {
                    kv_row(&mut cols[0], "Dung lượng", &format_bytes(pd.size_bytes));
                    kv_row_colored(&mut cols[0], "Tình trạng sức khỏe", &pd.health_status, COLOR_OK);
                    if let Some(t) = pd.temperature_c {
                        kv_row_colored(&mut cols[0], "Nhiệt độ ổ đĩa", &format!("{:.1} °C", t), temp_color(t));
                    }
                    kv_row(
                        &mut cols[1],
                        "Tốc độ Đọc / Ghi",
                        &format!(
                            "{:.2} MB/s  /  {:.2} MB/s",
                            pd.read_bytes_per_sec as f64 / (1024.0 * 1024.0),
                            pd.write_bytes_per_sec as f64 / (1024.0 * 1024.0)
                        ),
                    );
                    kv_row(&mut cols[1], "Thời gian hoạt động (Active)", &format!("{:.0}%", pd.active_time_pct));
                    if let Some(w) = pd.wear_pct {
                        kv_row(&mut cols[1], "Độ mòn (Wear)", &format!("{}%", w));
                    }
                });
            });
            ui.add_space(6.0);
        }

        ui.add_space(6.0);
        ui.label(RichText::new("Phân vùng ổ đĩa (Logical Drives)").strong().size(13.0).color(TEXT_PRIMARY));
        ui.add_space(6.0);

        for ld in &snap.disks_logical {
            ui.horizontal(|ui| {
                let lbl = if ld.name.is_empty() {
                    format!("{} [{}]", ld.mount_point, ld.file_system)
                } else {
                    format!("{} ({}) [{}]", ld.mount_point, ld.name, ld.file_system)
                };
                ui.label(RichText::new(lbl).strong().color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Đã dùng {} / {}  (Còn trống {})",
                            format_bytes(ld.used_bytes),
                            format_bytes(ld.total_bytes),
                            format_bytes(ld.available_bytes)
                        ))
                        .size(12.0)
                        .color(TEXT_MUTED),
                    );
                });
            });
            sleek_bar(
                ui,
                ld.usage_pct / 100.0,
                12.0,
                usage_color(ld.usage_pct, ACCENT_DISK),
                Some(&format!("{:.1}%", ld.usage_pct)),
            );
            ui.add_space(6.0);
        }
    });
}

// =========================================================================
// TAB 5: TOP PROCESSES
// =========================================================================
pub fn render_processes(ui: &mut egui::Ui, snap: &SystemSnapshot, sort_by_ram: &mut bool) {
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            card_header(ui, "Top tiến trình tiêu thụ tài nguyên", None, ACCENT_CPU);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .selectable_label(*sort_by_ram, "Sắp xếp theo RAM")
                    .clicked()
                {
                    *sort_by_ram = true;
                }
                if ui
                    .selectable_label(!*sort_by_ram, "Sắp xếp theo CPU")
                    .clicked()
                {
                    *sort_by_ram = false;
                }
            });
        });

        let mut rows = snap.top_processes.clone();
        if *sort_by_ram {
            rows.sort_by(|a, b| b.memory_bytes.cmp(&a.memory_bytes));
        }

        egui::Grid::new("proc_table")
            .num_columns(4)
            .spacing([20.0, 7.0])
            .striped(true)
            .show(ui, |ui| {
                for h in ["PID", "Tên tiến trình", "CPU (%)", "Bộ nhớ RAM"] {
                    ui.label(RichText::new(h).strong().size(12.5).color(TEXT_MUTED));
                }
                ui.end_row();

                for p in &rows {
                    ui.label(RichText::new(format!("{}", p.pid)).color(TEXT_MUTED));
                    ui.label(RichText::new(&p.name).color(TEXT_PRIMARY));
                    ui.label(
                        RichText::new(format!("{:.1}%", p.cpu_pct))
                            .strong()
                            .color(usage_color(p.cpu_pct, ACCENT_CPU)),
                    );
                    ui.label(
                        RichText::new(format_bytes(p.memory_bytes))
                            .strong()
                            .color(ACCENT_RAM),
                    );
                    ui.end_row();
                }
            });
    });
}
