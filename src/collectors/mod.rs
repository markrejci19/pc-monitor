pub mod gpu_native;
pub mod win_power;
pub mod wmi_probe;

use crate::model::{
    CpuInfo, GpuInfo, HistoryBuffer, LogicalDiskInfo, PhysicalDiskInfo, PowerInfo, ProcessRow,
    RamInfo, SystemSnapshot, ThermalSensor,
};
use chrono::Local;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;
use sysinfo::{Disks, ProcessesToUpdate, System};

pub struct TelemetryState {
    pub snapshot: RwLock<SystemSnapshot>,
    pub history: RwLock<HistoryBuffer>,
    pub interval_ms: AtomicU64,
    pub paused: AtomicBool,
}

impl TelemetryState {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            snapshot: RwLock::new(SystemSnapshot::default()),
            history: RwLock::new(HistoryBuffer::default()),
            interval_ms: AtomicU64::new(1000),
            paused: AtomicBool::new(false),
        })
    }
}

pub fn spawn_collector_thread(state: Arc<TelemetryState>) {
    thread::spawn(move || {
        let mut collector = HardwareCollector::new();
        // Take first initial warm-up sample for accurate CPU delta
        thread::sleep(Duration::from_millis(250));
        loop {
            if !state.paused.load(Ordering::Relaxed) {
                let snap = collector.sample();
                if let Ok(mut w) = state.snapshot.write() {
                    *w = snap.clone();
                }
                if let Ok(mut h) = state.history.write() {
                    h.push_snapshot(&snap);
                }
            }
            let ms = state.interval_ms.load(Ordering::Relaxed).clamp(500, 5000);
            thread::sleep(Duration::from_millis(ms));
        }
    });
}

pub struct HardwareCollector {
    sys: System,
    disks: Disks,
    conns: wmi_probe::WmiConnections,
    static_wmi: wmi_probe::StaticHardwareWmi,
    dxgi_adapters: Vec<gpu_native::DxgiAdapterInfo>,
    nvml: Option<gpu_native::NvmlHandle>,
    is_admin: bool,
    thermal_minmax: HashMap<String, (f32, f32)>,
    cached_disk_reliability: HashMap<String, (Option<f32>, Option<u32>, Option<u64>)>,
    tick_count: u64,
}

impl HardwareCollector {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        let disks = Disks::new_with_refreshed_list();
        let conns = wmi_probe::WmiConnections::init();
        let static_wmi = wmi_probe::query_static_hardware(&conns);
        let dxgi_adapters = gpu_native::query_dxgi_adapters();
        let nvml = gpu_native::NvmlHandle::try_load();
        let is_admin = win_power::is_elevated();

        Self {
            sys,
            disks,
            conns,
            static_wmi,
            dxgi_adapters,
            nvml,
            is_admin,
            thermal_minmax: HashMap::new(),
            cached_disk_reliability: HashMap::new(),
            tick_count: 0,
        }
    }

    pub fn sample(&mut self) -> SystemSnapshot {
        self.tick_count += 1;

        // Refresh sysinfo
        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.sys.refresh_processes(ProcessesToUpdate::All, true);
        self.disks.refresh_list();
        self.disks.refresh();

        // Refresh native power & WMI & NVML
        let native_pwr = win_power::query_native_power();
        let poll_smart = self.tick_count == 1 || self.tick_count % 10 == 0;
        let dyn_wmi = wmi_probe::query_dynamic_wmi(&self.conns, poll_smart);
        if poll_smart && !dyn_wmi.disk_reliability.is_empty() {
            self.cached_disk_reliability = dyn_wmi.disk_reliability.clone();
        }
        let nvml_samples = self
            .nvml
            .as_ref()
            .map(|n| n.sample_all())
            .unwrap_or_default();

        // Build CPU info
        let cpus = self.sys.cpus();
        let cpu_name = if !self.static_wmi.cpu_name.is_empty() {
            self.static_wmi.cpu_name.clone()
        } else {
            cpus.first()
                .map(|c| c.brand().trim().to_string())
                .unwrap_or_else(|| "Unknown CPU".into())
        };
        let per_core: Vec<f32> = cpus.iter().map(|c| c.cpu_usage()).collect();
        let total_cpu = self.sys.global_cpu_usage();
        let base_clock = cpus.first().map(|c| c.frequency()).unwrap_or(0);
        let max_clock = self.static_wmi.cpu_max_clock_mhz.max(base_clock);
        let live_clock = dyn_wmi.cpu_live_clock_mhz.unwrap_or(base_clock);

        // Extract optional LHM CPU temp/power
        let lhm_cpu_pkg_power = dyn_wmi
            .lhm_sensors
            .iter()
            .find(|s| s.category == "Power" && s.name.to_lowercase().contains("package"))
            .map(|s| s.value);
        let lhm_cpu_pkg_temp = dyn_wmi
            .lhm_sensors
            .iter()
            .find(|s| {
                s.category == "Temperature"
                    && (s.name.to_lowercase().contains("package")
                        || s.name.to_lowercase().contains("core max"))
            })
            .map(|s| s.value);

        let cpu_info = CpuInfo {
            name: cpu_name,
            socket: self.static_wmi.cpu_socket.clone(),
            physical_cores: self.sys.physical_core_count().unwrap_or(per_core.len()),
            logical_cores: per_core.len(),
            base_clock_mhz: base_clock,
            max_clock_mhz: max_clock,
            current_clock_mhz: live_clock,
            l2_cache_kb: self.static_wmi.cpu_l2_kb,
            l3_cache_kb: self.static_wmi.cpu_l3_kb,
            voltage_v: self.static_wmi.cpu_voltage_v,
            total_usage_pct: total_cpu,
            per_core_usage_pct: per_core,
            package_power_w: lhm_cpu_pkg_power,
            package_temp_c: lhm_cpu_pkg_temp,
            process_count: self.sys.processes().len(),
        };

        // Build RAM info
        let total_mem = self.sys.total_memory();
        let used_mem = self.sys.used_memory();
        let avail_mem = self.sys.available_memory();
        let ram_pct = if total_mem > 0 {
            (used_mem as f64 / total_mem as f64 * 100.0) as f32
        } else {
            0.0
        };
        let ram_info = RamInfo {
            total_bytes: total_mem,
            used_bytes: used_mem,
            available_bytes: avail_mem,
            usage_pct: ram_pct,
            swap_total_bytes: self.sys.total_swap(),
            swap_used_bytes: self.sys.used_swap(),
            dimms: self.static_wmi.dimms.clone(),
        };

        // Build Physical Disks
        let mut disks_physical = Vec::new();
        for d in &self.static_wmi.physical_disks {
            let idx_str = d.index.to_string();
            let (r_bps, w_bps, active) = dyn_wmi
                .disk_perf
                .get(&idx_str)
                .copied()
                .unwrap_or((0, 0, 0.0));
            let (temp, wear, poh) = self
                .cached_disk_reliability
                .get(&idx_str)
                .copied()
                .unwrap_or((None, None, None));

            disks_physical.push(PhysicalDiskInfo {
                index_label: format!("Disk {}", d.index),
                model: d.model.clone(),
                interface_type: d.interface_type.clone(),
                media_type: d.media_type.clone(),
                bus_type: d.bus_type.clone(),
                health_status: d.health_status.clone(),
                size_bytes: d.size_bytes,
                read_bytes_per_sec: r_bps,
                write_bytes_per_sec: w_bps,
                active_time_pct: active,
                temperature_c: temp,
                wear_pct: wear,
                power_on_hours: poh,
            });
        }

        // Build Logical Disks
        let mut disks_logical = Vec::new();
        for d in self.disks.list() {
            let total = d.total_space();
            let avail = d.available_space();
            let used = total.saturating_sub(avail);
            let pct = if total > 0 {
                (used as f64 / total as f64 * 100.0) as f32
            } else {
                0.0
            };
            disks_logical.push(LogicalDiskInfo {
                mount_point: d.mount_point().to_string_lossy().to_string(),
                name: d.name().to_string_lossy().to_string(),
                file_system: d.file_system().to_string_lossy().to_string(),
                total_bytes: total,
                available_bytes: avail,
                used_bytes: used,
                usage_pct: pct,
            });
        }
        disks_logical.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));

        // Build GPUs (DXGI + WMI + Performance Counters + Optional NVML)
        let mut gpus = Vec::new();
        if !self.dxgi_adapters.is_empty() {
            for adapter in &self.dxgi_adapters {
                let wmi_match = self.static_wmi.video_controllers.iter().find(|vc| {
                    vc.name.eq_ignore_ascii_case(&adapter.name)
                        || vc
                            .name
                            .to_lowercase()
                            .contains(&adapter.name.to_lowercase())
                        || adapter
                            .name
                            .to_lowercase()
                            .contains(&vc.name.to_lowercase())
                });
                let (util_tot, util_3d, util_copy, util_dec, util_enc) = dyn_wmi
                    .gpu_util_by_luid
                    .get(&adapter.luid_key)
                    .copied()
                    .unwrap_or((0.0, 0.0, 0.0, 0.0, 0.0));
                let (ded_used, sh_used) = dyn_wmi
                    .gpu_mem_by_luid
                    .get(&adapter.luid_key)
                    .copied()
                    .unwrap_or((0, 0));

                let nvml_match = nvml_samples.iter().find(|n| {
                    adapter.vendor == "NVIDIA"
                        && (n.name.to_lowercase().contains(&adapter.name.to_lowercase())
                            || adapter.name.to_lowercase().contains(&n.name.to_lowercase())
                            || nvml_samples.len() == 1)
                });

                let ded_total = nvml_match
                    .and_then(|n| n.mem_total_bytes)
                    .unwrap_or(adapter.dedicated_vram_bytes);
                let ded_used_final = nvml_match
                    .and_then(|n| n.mem_used_bytes)
                    .filter(|&v| v > 0)
                    .unwrap_or(ded_used);
                let util_final = nvml_match
                    .and_then(|n| n.gpu_util_pct)
                    .unwrap_or(util_tot);

                gpus.push(GpuInfo {
                    name: adapter.name.clone(),
                    vendor: adapter.vendor.clone(),
                    driver_version: wmi_match
                        .map(|w| w.driver_version.clone())
                        .unwrap_or_default(),
                    luid: adapter.luid_key.clone(),
                    dedicated_vram_total_bytes: ded_total,
                    dedicated_vram_used_bytes: ded_used_final,
                    shared_mem_total_bytes: adapter.shared_mem_bytes,
                    shared_mem_used_bytes: sh_used,
                    utilization_total_pct: util_final,
                    utilization_3d_pct: util_3d,
                    utilization_copy_pct: util_copy,
                    utilization_video_decode_pct: util_dec,
                    utilization_video_encode_pct: util_enc,
                    temperature_c: nvml_match.and_then(|n| n.temperature_c),
                    power_draw_w: nvml_match.and_then(|n| n.power_draw_w),
                    power_limit_w: nvml_match.and_then(|n| n.power_limit_w),
                    fan_speed_pct: nvml_match.and_then(|n| n.fan_speed_pct),
                    core_clock_mhz: nvml_match.and_then(|n| n.core_clock_mhz),
                    mem_clock_mhz: nvml_match.and_then(|n| n.mem_clock_mhz),
                    refresh_rate_hz: wmi_match.and_then(|w| w.refresh_rate_hz),
                    resolution: wmi_match.map(|w| w.resolution.clone()).unwrap_or_default(),
                });
            }
        } else {
            // Fallback to WMI video controllers if DXGI fails
            for vc in &self.static_wmi.video_controllers {
                gpus.push(GpuInfo {
                    name: vc.name.clone(),
                    vendor: "Unknown".into(),
                    driver_version: vc.driver_version.clone(),
                    dedicated_vram_total_bytes: vc.adapter_ram,
                    refresh_rate_hz: vc.refresh_rate_hz,
                    resolution: vc.resolution.clone(),
                    ..Default::default()
                });
            }
        }

        // Build Power Info (merging Native IOCTL/PowrProf + WMI Battery + PowerMeter + LHM + NVML)
        let has_battery = native_pwr.has_battery
            || dyn_wmi.battery_wmi_voltage_mv.is_some()
            || dyn_wmi.battery_wmi_full_mwh.is_some();
        let ac_online = dyn_wmi
            .battery_wmi_power_online
            .unwrap_or(native_pwr.ac_online);
        let charging = dyn_wmi
            .battery_wmi_charging
            .unwrap_or(native_pwr.charging);
        let discharging = dyn_wmi
            .battery_wmi_discharging
            .unwrap_or(native_pwr.discharging);

        let voltage_v = native_pwr
            .voltage_mv
            .or(dyn_wmi.battery_wmi_voltage_mv)
            .map(|mv| mv as f32 / 1000.0);

        let charge_rate_w = dyn_wmi
            .battery_wmi_charge_mw
            .filter(|&v| v > 0)
            .map(|mw| mw as f32 / 1000.0)
            .or_else(|| {
                native_pwr
                    .rate_mw
                    .filter(|&r| r > 0)
                    .map(|mw| mw as f32 / 1000.0)
            });

        let discharge_rate_w = dyn_wmi
            .battery_wmi_discharge_mw
            .filter(|&v| v > 0)
            .map(|mw| mw as f32 / 1000.0)
            .or_else(|| {
                native_pwr
                    .rate_mw
                    .filter(|&r| r < 0)
                    .map(|mw| (-mw) as f32 / 1000.0)
            });

        let battery_power_w = if let Some(cw) = charge_rate_w {
            Some(cw)
        } else if let Some(dw) = discharge_rate_w {
            Some(-dw)
        } else if has_battery {
            Some(0.0)
        } else {
            None
        };

        let current_a = match (battery_power_w, voltage_v) {
            (Some(w), Some(v)) if v > 0.1 => Some(w.abs() / v),
            _ => None,
        };

        let rem_wh = native_pwr
            .remaining_capacity_mwh
            .or(dyn_wmi.battery_wmi_remaining_mwh)
            .map(|m| m as f32 / 1000.0);
        let full_wh = native_pwr
            .full_charged_capacity_mwh
            .or(dyn_wmi.battery_wmi_full_mwh)
            .map(|m| m as f32 / 1000.0);
        let design_wh = native_pwr.design_capacity_mwh.map(|m| m as f32 / 1000.0);

        let battery_pct = match (rem_wh, full_wh) {
            (Some(r), Some(f)) if f > 0.0 => Some((r / f * 100.0).clamp(0.0, 100.0)),
            _ => native_pwr.battery_pct,
        };
        let battery_health_pct = match (full_wh, design_wh) {
            (Some(f), Some(d)) if d > 0.0 => Some((f / d * 100.0).clamp(0.0, 100.0)),
            _ => None,
        };

        let gpu_power_total_w: f32 = gpus.iter().filter_map(|g| g.power_draw_w).sum();
        let gpu_power_w = if gpu_power_total_w > 0.01 {
            Some(gpu_power_total_w)
        } else {
            None
        };

        let estimated_total_draw_w = dyn_wmi
            .power_meter_w
            .or(discharge_rate_w)
            .or_else(|| match (lhm_cpu_pkg_power, gpu_power_w) {
                (Some(c), Some(g)) => Some(c + g),
                (Some(c), None) => Some(c),
                (None, Some(g)) => Some(g),
                _ => None,
            });

        let status_text = if !has_battery {
            "Nguồn trực tiếp AC (PC để bàn)".to_string()
        } else if charging {
            "Đang cắm sạc (Nạp pin)".to_string()
        } else if discharging {
            "Đang dùng pin (Xả pin)".to_string()
        } else if ac_online {
            "Đang cắm sạc (Pin đầy / Duy trì)".to_string()
        } else {
            "Không xác định".to_string()
        };

        let battery_temp_c = native_pwr.battery_temp_c.or(dyn_wmi.battery_wmi_temp_c);

        let power_info = PowerInfo {
            has_battery,
            ac_online,
            charging,
            discharging,
            status_text,
            battery_pct,
            battery_chemistry: native_pwr.chemistry,
            voltage_v,
            current_a,
            battery_power_w,
            charge_rate_w,
            discharge_rate_w,
            system_power_meter_w: dyn_wmi.power_meter_w,
            system_power_budget_w: dyn_wmi.power_budget_w,
            cpu_package_power_w: lhm_cpu_pkg_power,
            gpu_power_w,
            estimated_total_draw_w,
            remaining_capacity_wh: rem_wh,
            full_charged_capacity_wh: full_wh,
            design_capacity_wh: design_wh,
            battery_health_pct,
            cycle_count: native_pwr.cycle_count.or(dyn_wmi.battery_wmi_cycle_count),
            estimated_runtime_mins: native_pwr.estimated_runtime_secs.map(|s| s / 60),
            battery_temp_c,
        };

        // Aggregate all thermal sensors + track min/max
        let mut raw_thermals: Vec<(String, String, f32)> = dyn_wmi.thermal_zones;
        if let Some(bt) = battery_temp_c {
            raw_thermals.push(("Pin (Battery)".into(), "Battery IOCTL".into(), bt));
        }
        for d in &disks_physical {
            if let Some(dt) = d.temperature_c {
                raw_thermals.push((
                    format!("Ổ đĩa {}", d.model),
                    "SMART".into(),
                    dt,
                ));
            }
        }
        for g in &gpus {
            if let Some(gt) = g.temperature_c {
                raw_thermals.push((format!("GPU {}", g.name), "NVML".into(), gt));
            }
        }
        for s in &dyn_wmi.lhm_sensors {
            if s.category == "Temperature" && s.value > 0.0 && s.value < 130.0 {
                raw_thermals.push((s.name.clone(), "LHM".into(), s.value));
            }
        }

        let mut thermals = Vec::new();
        for (name, source, val) in raw_thermals {
            let key = format!("{}|{}", source, name);
            let entry = self.thermal_minmax.entry(key).or_insert((val, val));
            entry.0 = entry.0.min(val);
            entry.1 = entry.1.max(val);
            thermals.push(ThermalSensor {
                name,
                source,
                current_c: val,
                min_c: entry.0,
                max_c: entry.1,
            });
        }

        // Build Top Processes (top 25 by CPU + memory tiebreaker)
        let num_cpus = cpu_info.logical_cores.max(1) as f32;
        let mut procs: Vec<ProcessRow> = self
            .sys
            .processes()
            .iter()
            .map(|(pid, p)| ProcessRow {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().to_string(),
                cpu_pct: (p.cpu_usage() / num_cpus).clamp(0.0, 100.0),
                memory_bytes: p.memory(),
            })
            .collect();
        procs.sort_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
        });
        procs.truncate(25);

        SystemSnapshot {
            timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            hostname: System::host_name().unwrap_or_else(|| "Windows-PC".into()),
            os_name: System::name().unwrap_or_else(|| "Windows".into()),
            os_version: System::os_version().unwrap_or_default(),
            manufacturer: self.static_wmi.manufacturer.clone(),
            model: self.static_wmi.model.clone(),
            uptime_secs: System::uptime(),
            is_admin: self.is_admin,
            lhm_detected: self.conns.lhm.is_some(),
            cpu: cpu_info,
            ram: ram_info,
            disks_physical,
            disks_logical,
            gpus,
            thermals,
            power: power_info,
            extra_sensors: dyn_wmi.lhm_sensors,
            top_processes: procs,
        }
    }
}
