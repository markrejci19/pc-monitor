use serde::Serialize;
use std::collections::VecDeque;

pub const HISTORY_LEN: usize = 90;

#[derive(Debug, Clone, Serialize, Default)]
pub struct SystemSnapshot {
    pub timestamp: String,
    pub hostname: String,
    pub os_name: String,
    pub os_version: String,
    pub manufacturer: String,
    pub model: String,
    pub uptime_secs: u64,
    pub is_admin: bool,
    pub lhm_detected: bool,
    pub cpu: CpuInfo,
    pub ram: RamInfo,
    pub disks_physical: Vec<PhysicalDiskInfo>,
    pub disks_logical: Vec<LogicalDiskInfo>,
    pub gpus: Vec<GpuInfo>,
    pub thermals: Vec<ThermalSensor>,
    pub power: PowerInfo,
    pub extra_sensors: Vec<ExtraSensor>,
    pub top_processes: Vec<ProcessRow>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct CpuInfo {
    pub name: String,
    pub socket: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub base_clock_mhz: u64,
    pub max_clock_mhz: u64,
    pub current_clock_mhz: u64,
    pub l2_cache_kb: u64,
    pub l3_cache_kb: u64,
    pub voltage_v: Option<f32>,
    pub total_usage_pct: f32,
    pub per_core_usage_pct: Vec<f32>,
    pub package_power_w: Option<f32>,
    pub package_temp_c: Option<f32>,
    pub process_count: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RamInfo {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub usage_pct: f32,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub dimms: Vec<DimmInfo>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DimmInfo {
    pub slot: String,
    pub manufacturer: String,
    pub capacity_bytes: u64,
    pub speed_mhz: u64,
    pub voltage_v: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PhysicalDiskInfo {
    pub index_label: String,
    pub model: String,
    pub interface_type: String,
    pub media_type: String,
    pub bus_type: String,
    pub health_status: String,
    pub size_bytes: u64,
    pub read_bytes_per_sec: u64,
    pub write_bytes_per_sec: u64,
    pub active_time_pct: f32,
    pub temperature_c: Option<f32>,
    pub wear_pct: Option<u32>,
    pub power_on_hours: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LogicalDiskInfo {
    pub mount_point: String,
    pub name: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub usage_pct: f32,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub driver_version: String,
    pub luid: String,
    pub dedicated_vram_total_bytes: u64,
    pub dedicated_vram_used_bytes: u64,
    pub shared_mem_total_bytes: u64,
    pub shared_mem_used_bytes: u64,
    pub utilization_total_pct: f32,
    pub utilization_3d_pct: f32,
    pub utilization_copy_pct: f32,
    pub utilization_video_decode_pct: f32,
    pub utilization_video_encode_pct: f32,
    pub temperature_c: Option<f32>,
    pub power_draw_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub fan_speed_pct: Option<u32>,
    pub core_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub refresh_rate_hz: Option<u32>,
    pub resolution: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ThermalSensor {
    pub name: String,
    pub source: String,
    pub current_c: f32,
    pub min_c: f32,
    pub max_c: f32,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PowerInfo {
    pub has_battery: bool,
    pub ac_online: bool,
    pub charging: bool,
    pub discharging: bool,
    pub status_text: String,
    pub battery_pct: Option<f32>,
    pub battery_chemistry: String,
    pub voltage_v: Option<f32>,
    pub current_a: Option<f32>,
    /// Positive when charging (power pushed into battery), negative when discharging
    pub battery_power_w: Option<f32>,
    pub charge_rate_w: Option<f32>,
    pub discharge_rate_w: Option<f32>,
    pub system_power_meter_w: Option<f32>,
    pub system_power_budget_w: Option<f32>,
    pub cpu_package_power_w: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub estimated_total_draw_w: Option<f32>,
    pub remaining_capacity_wh: Option<f32>,
    pub full_charged_capacity_wh: Option<f32>,
    pub design_capacity_wh: Option<f32>,
    pub battery_health_pct: Option<f32>,
    pub cycle_count: Option<u32>,
    pub estimated_runtime_mins: Option<u32>,
    pub battery_temp_c: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ExtraSensor {
    pub category: String,
    pub name: String,
    pub value: f32,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f32,
    pub memory_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct HistoryBuffer {
    pub cpu_pct: VecDeque<f32>,
    pub ram_pct: VecDeque<f32>,
    pub gpu_pct: VecDeque<f32>,
    pub max_temp_c: VecDeque<f32>,
    pub power_w: VecDeque<f32>,
    pub disk_mb_s: VecDeque<f32>,
}

impl HistoryBuffer {
    pub fn push_snapshot(&mut self, snap: &SystemSnapshot) {
        push_capped(&mut self.cpu_pct, snap.cpu.total_usage_pct);
        push_capped(&mut self.ram_pct, snap.ram.usage_pct);

        let max_gpu = snap
            .gpus
            .iter()
            .map(|g| g.utilization_total_pct)
            .fold(0.0_f32, f32::max);
        push_capped(&mut self.gpu_pct, max_gpu);

        let max_temp = snap
            .thermals
            .iter()
            .map(|t| t.current_c)
            .fold(0.0_f32, f32::max);
        push_capped(&mut self.max_temp_c, max_temp);

        let pwr = snap
            .power
            .charge_rate_w
            .filter(|&v| v > 0.01)
            .or_else(|| snap.power.discharge_rate_w.filter(|&v| v > 0.01))
            .or(snap.power.system_power_meter_w)
            .or(snap.power.estimated_total_draw_w)
            .or(snap.power.cpu_package_power_w)
            .or(snap.power.gpu_power_w)
            .unwrap_or(0.0);
        push_capped(&mut self.power_w, pwr);

        let total_disk_mb_s: f32 = snap
            .disks_physical
            .iter()
            .map(|d| (d.read_bytes_per_sec + d.write_bytes_per_sec) as f32 / (1024.0 * 1024.0))
            .sum();
        push_capped(&mut self.disk_mb_s, total_disk_mb_s);
    }
}

fn push_capped(buf: &mut VecDeque<f32>, val: f32) {
    if buf.len() >= HISTORY_LEN {
        buf.pop_front();
    }
    buf.push_back(val);
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    let s = secs % 60;
    if days > 0 {
        format!("{}d {:02}h {:02}m", days, hours, mins)
    } else {
        format!("{:02}h {:02}m {:02}s", hours, mins, s)
    }
}
