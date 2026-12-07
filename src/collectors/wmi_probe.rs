use crate::model::{DimmInfo, ExtraSensor};
use std::collections::HashMap;
use wmi::{COMLibrary, Variant, WMIConnection};

pub struct WmiConnections {
    pub cimv2: Option<WMIConnection>,
    pub wmi: Option<WMIConnection>,
    pub storage: Option<WMIConnection>,
    pub lhm: Option<WMIConnection>,
}

impl WmiConnections {
    pub fn init() -> Self {
        let com = match COMLibrary::new() {
            Ok(c) => c,
            Err(_) => {
                return Self {
                    cimv2: None,
                    wmi: None,
                    storage: None,
                    lhm: None,
                }
            }
        };
        let cimv2 = WMIConnection::new(com).ok();
        let wmi = WMIConnection::with_namespace_path("ROOT\\WMI", com).ok();
        let storage =
            WMIConnection::with_namespace_path("ROOT\\Microsoft\\Windows\\Storage", com).ok();
        let lhm = WMIConnection::with_namespace_path("ROOT\\LibreHardwareMonitor", com)
            .ok()
            .or_else(|| {
                WMIConnection::with_namespace_path("ROOT\\OpenHardwareMonitor", com).ok()
            });

        Self {
            cimv2,
            wmi,
            storage,
            lhm,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct StaticHardwareWmi {
    pub manufacturer: String,
    pub model: String,
    pub cpu_name: String,
    pub cpu_socket: String,
    pub cpu_max_clock_mhz: u64,
    pub cpu_l2_kb: u64,
    pub cpu_l3_kb: u64,
    pub cpu_voltage_v: Option<f32>,
    pub dimms: Vec<DimmInfo>,
    pub video_controllers: Vec<WmiVideoController>,
    pub physical_disks: Vec<WmiDiskStatic>,
}

#[derive(Debug, Clone, Default)]
pub struct WmiVideoController {
    pub name: String,
    pub driver_version: String,
    pub adapter_ram: u64,
    pub refresh_rate_hz: Option<u32>,
    pub resolution: String,
}

#[derive(Debug, Clone, Default)]
pub struct WmiDiskStatic {
    pub index: u32,
    pub model: String,
    pub interface_type: String,
    pub media_type: String,
    pub bus_type: String,
    pub health_status: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct DynamicWmiSample {
    pub thermal_zones: Vec<(String, String, f32)>, // (name, source, temp_c)
    pub cpu_live_clock_mhz: Option<u64>,
    pub power_meter_w: Option<f32>,
    pub power_budget_w: Option<f32>,
    pub battery_wmi_voltage_mv: Option<u32>,
    pub battery_wmi_charge_mw: Option<u32>,
    pub battery_wmi_discharge_mw: Option<u32>,
    pub battery_wmi_remaining_mwh: Option<u32>,
    pub battery_wmi_full_mwh: Option<u32>,
    pub battery_wmi_cycle_count: Option<u32>,
    pub battery_wmi_power_online: Option<bool>,
    pub battery_wmi_charging: Option<bool>,
    pub battery_wmi_discharging: Option<bool>,
    pub battery_wmi_temp_c: Option<f32>,
    /// Keyed by physical disk index ("0", "1", ...) -> (read_B/s, write_B/s, active_pct)
    pub disk_perf: HashMap<String, (u64, u64, f32)>,
    /// Keyed by physical disk DeviceId -> (temp_c, wear_pct, power_on_hours)
    pub disk_reliability: HashMap<String, (Option<f32>, Option<u32>, Option<u64>)>,
    /// Keyed by luid_0xXXXXXXXX_0xXXXXXXXX -> (total, 3d, copy, vid_dec, vid_enc)
    pub gpu_util_by_luid: HashMap<String, (f32, f32, f32, f32, f32)>,
    /// Keyed by luid_0xXXXXXXXX_0xXXXXXXXX -> (dedicated_used, shared_used)
    pub gpu_mem_by_luid: HashMap<String, (u64, u64)>,
    pub lhm_sensors: Vec<ExtraSensor>,
}

type Row = HashMap<String, Variant>;

fn v_str(row: &Row, key: &str) -> String {
    match row.get(key) {
        Some(Variant::String(s)) => s.trim().to_string(),
        Some(Variant::UI1(v)) => v.to_string(),
        Some(Variant::UI2(v)) => v.to_string(),
        Some(Variant::UI4(v)) => v.to_string(),
        Some(Variant::UI8(v)) => v.to_string(),
        Some(Variant::I2(v)) => v.to_string(),
        Some(Variant::I4(v)) => v.to_string(),
        Some(Variant::I8(v)) => v.to_string(),
        _ => String::new(),
    }
}

fn v_u64(row: &Row, key: &str) -> Option<u64> {
    match row.get(key) {
        Some(Variant::UI1(v)) => Some(*v as u64),
        Some(Variant::UI2(v)) => Some(*v as u64),
        Some(Variant::UI4(v)) => Some(*v as u64),
        Some(Variant::UI8(v)) => Some(*v),
        Some(Variant::I1(v)) if *v >= 0 => Some(*v as u64),
        Some(Variant::I2(v)) if *v >= 0 => Some(*v as u64),
        Some(Variant::I4(v)) if *v >= 0 => Some(*v as u64),
        Some(Variant::I8(v)) if *v >= 0 => Some(*v as u64),
        Some(Variant::String(s)) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn v_f64(row: &Row, key: &str) -> Option<f64> {
    match row.get(key) {
        Some(Variant::R4(v)) => Some(*v as f64),
        Some(Variant::R8(v)) => Some(*v),
        Some(Variant::UI1(v)) => Some(*v as f64),
        Some(Variant::UI2(v)) => Some(*v as f64),
        Some(Variant::UI4(v)) => Some(*v as f64),
        Some(Variant::UI8(v)) => Some(*v as f64),
        Some(Variant::I1(v)) => Some(*v as f64),
        Some(Variant::I2(v)) => Some(*v as f64),
        Some(Variant::I4(v)) => Some(*v as f64),
        Some(Variant::I8(v)) => Some(*v as f64),
        Some(Variant::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn v_bool(row: &Row, key: &str) -> Option<bool> {
    match row.get(key) {
        Some(Variant::Bool(b)) => Some(*b),
        _ => None,
    }
}

fn raw_rows(conn: &Option<WMIConnection>, query: &str) -> Vec<Row> {
    match conn {
        Some(c) => c.raw_query(query).unwrap_or_default(),
        None => Vec::new(),
    }
}

pub fn query_static_hardware(conns: &WmiConnections) -> StaticHardwareWmi {
    let mut out = StaticHardwareWmi::default();

    // Computer System
    for r in raw_rows(
        &conns.cimv2,
        "SELECT Manufacturer, Model FROM Win32_ComputerSystem",
    ) {
        out.manufacturer = v_str(&r, "Manufacturer");
        out.model = v_str(&r, "Model");
        break;
    }

    // Processor
    for r in raw_rows(
        &conns.cimv2,
        "SELECT Name, SocketDesignation, MaxClockSpeed, L2CacheSize, L3CacheSize, CurrentVoltage FROM Win32_Processor",
    ) {
        out.cpu_name = v_str(&r, "Name");
        out.cpu_socket = v_str(&r, "SocketDesignation");
        out.cpu_max_clock_mhz = v_u64(&r, "MaxClockSpeed").unwrap_or(0);
        out.cpu_l2_kb = v_u64(&r, "L2CacheSize").unwrap_or(0);
        out.cpu_l3_kb = v_u64(&r, "L3CacheSize").unwrap_or(0);
        if let Some(cv) = v_u64(&r, "CurrentVoltage") {
            if cv > 0 && cv < 50 {
                out.cpu_voltage_v = Some(cv as f32 / 10.0);
            }
        }
        break;
    }

    // Physical Memory DIMMs
    for r in raw_rows(
        &conns.cimv2,
        "SELECT DeviceLocator, Manufacturer, Capacity, Speed, ConfiguredClockSpeed, ConfiguredVoltage FROM Win32_PhysicalMemory",
    ) {
        let cap = v_u64(&r, "Capacity").unwrap_or(0);
        let speed = v_u64(&r, "ConfiguredClockSpeed")
            .filter(|&s| s > 0)
            .or_else(|| v_u64(&r, "Speed"))
            .unwrap_or(0);
        let volt = v_u64(&r, "ConfiguredVoltage")
            .filter(|&v| v > 0)
            .map(|mv| mv as f32 / 1000.0);
        let mfg = v_str(&r, "Manufacturer");
        out.dimms.push(DimmInfo {
            slot: v_str(&r, "DeviceLocator"),
            manufacturer: if mfg.is_empty() {
                "Không rõ".into()
            } else {
                mfg
            },
            capacity_bytes: cap,
            speed_mhz: speed,
            voltage_v: volt,
        });
    }

    // Video Controllers
    for r in raw_rows(
        &conns.cimv2,
        "SELECT Name, DriverVersion, AdapterRAM, CurrentRefreshRate, VideoModeDescription FROM Win32_VideoController",
    ) {
        out.video_controllers.push(WmiVideoController {
            name: v_str(&r, "Name"),
            driver_version: v_str(&r, "DriverVersion"),
            adapter_ram: v_u64(&r, "AdapterRAM").unwrap_or(0),
            refresh_rate_hz: v_u64(&r, "CurrentRefreshRate").map(|v| v as u32),
            resolution: v_str(&r, "VideoModeDescription"),
        });
    }

    // Physical Disks: combine Win32_DiskDrive + MSFT_PhysicalDisk
    let mut msft_by_name: HashMap<String, (String, String, String)> = HashMap::new();
    for r in raw_rows(
        &conns.storage,
        "SELECT FriendlyName, MediaType, BusType, HealthStatus FROM MSFT_PhysicalDisk",
    ) {
        let fname = v_str(&r, "FriendlyName").to_lowercase();
        let media = match v_u64(&r, "MediaType").unwrap_or(0) {
            3 => "HDD",
            4 => "SSD",
            5 => "SCM",
            _ => "Không rõ",
        }
        .to_string();
        let bus = match v_u64(&r, "BusType").unwrap_or(0) {
            1 => "SCSI",
            3 => "ATA",
            7 => "USB",
            8 => "RAID",
            10 => "SAS",
            11 => "SATA",
            17 => "NVMe",
            _ => "Other",
        }
        .to_string();
        let health = match v_u64(&r, "HealthStatus").unwrap_or(99) {
            0 => "Tốt (Healthy)",
            1 => "Cảnh báo (Warning)",
            2 => "Lỗi (Unhealthy)",
            _ => "Không rõ",
        }
        .to_string();
        msft_by_name.insert(fname, (media, bus, health));
    }

    for r in raw_rows(
        &conns.cimv2,
        "SELECT Index, Model, InterfaceType, Size, Status FROM Win32_DiskDrive",
    ) {
        let index = v_u64(&r, "Index").unwrap_or(0) as u32;
        let model = v_str(&r, "Model");
        let iface = v_str(&r, "InterfaceType");
        let size = v_u64(&r, "Size").unwrap_or(0);
        let status = v_str(&r, "Status");
        let (media, bus, health) = msft_by_name
            .get(&model.to_lowercase())
            .cloned()
            .unwrap_or_else(|| {
                (
                    "Ổ đĩa".to_string(),
                    iface.clone(),
                    if status.is_empty() {
                        "OK".to_string()
                    } else {
                        status
                    },
                )
            });

        out.physical_disks.push(WmiDiskStatic {
            index,
            model,
            interface_type: iface,
            media_type: media,
            bus_type: bus,
            health_status: health,
            size_bytes: size,
        });
    }
    out.physical_disks.sort_by_key(|d| d.index);

    out
}

pub fn query_dynamic_wmi(conns: &WmiConnections, poll_smart: bool) -> DynamicWmiSample {
    let mut out = DynamicWmiSample::default();

    // 1. Thermal zones (non-admin friendly first)
    for r in raw_rows(
        &conns.cimv2,
        "SELECT Name, Temperature, HighPrecisionTemperature FROM Win32_PerfFormattedData_Counters_ThermalZoneInformation",
    ) {
        let name = v_str(&r, "Name");
        let temp_c = if let Some(hp) = v_u64(&r, "HighPrecisionTemperature") {
            if hp > 2000 && hp < 4500 {
                Some((hp as f32 / 10.0) - 273.15)
            } else {
                None
            }
        } else {
            None
        }
        .or_else(|| {
            v_u64(&r, "Temperature")
                .filter(|&t| t > 200 && t < 450)
                .map(|t| t as f32 - 273.15)
        });

        if let Some(c) = temp_c {
            if (-10.0..140.0).contains(&c) {
                let clean = if name.is_empty() {
                    "Thermal Zone".to_string()
                } else {
                    format!("Bo mạch / CPU ({})", name)
                };
                out.thermal_zones.push((clean, "ACPI Thermal".into(), c));
            }
        }
    }

    // Also try MSAcpi_ThermalZoneTemperature if elevated (adds extra zones if distinct)
    for r in raw_rows(
        &conns.wmi,
        "SELECT InstanceName, CurrentTemperature FROM MSAcpi_ThermalZoneTemperature",
    ) {
        if let Some(ct) = v_u64(&r, "CurrentTemperature") {
            if ct > 2000 && ct < 4500 {
                let c = (ct as f32 / 10.0) - 273.15;
                let inst = v_str(&r, "InstanceName");
                let already = out
                    .thermal_zones
                    .iter()
                    .any(|(_, _, v)| (*v - c).abs() < 0.25);
                if !already && (-10.0..140.0).contains(&c) {
                    out.thermal_zones
                        .push((format!("ACPI ({})", inst), "MSAcpi".into(), c));
                }
            }
        }
    }

    // 2. CPU Live Frequency
    for r in raw_rows(
        &conns.cimv2,
        "SELECT ProcessorFrequency, PercentProcessorPerformance FROM Win32_PerfFormattedData_Counters_ProcessorInformation WHERE Name = '_Total'",
    ) {
        if let (Some(base), Some(perf)) = (
            v_u64(&r, "ProcessorFrequency"),
            v_u64(&r, "PercentProcessorPerformance"),
        ) {
            if base > 0 && perf > 0 {
                out.cpu_live_clock_mhz = Some((base * perf) / 100);
            }
        }
        break;
    }

    // 3. System Power Meter / Energy Meter (if hardware exposes ACPI power meter)
    for r in raw_rows(
        &conns.cimv2,
        "SELECT Name, Power, PowerBudget FROM Win32_PerfFormattedData_PowerMeterCounter_PowerMeter",
    ) {
        let name = v_str(&r, "Name");
        if let Some(p_mw) = v_u64(&r, "Power") {
            if p_mw > 0 && (name == "_Total" || out.power_meter_w.is_none()) {
                out.power_meter_w = Some(p_mw as f32 / 1000.0);
            }
        }
        if let Some(b_mw) = v_u64(&r, "PowerBudget") {
            if b_mw > 0 && (name == "_Total" || out.power_budget_w.is_none()) {
                out.power_budget_w = Some(b_mw as f32 / 1000.0);
            }
        }
    }

    // 4. BatteryStatus & Extra Battery WMI (root\WMI)
    for r in raw_rows(
        &conns.wmi,
        "SELECT Charging, Discharging, PowerOnline, Voltage, ChargeRate, DischargeRate, RemainingCapacity FROM BatteryStatus",
    ) {
        out.battery_wmi_power_online = v_bool(&r, "PowerOnline");
        out.battery_wmi_charging = v_bool(&r, "Charging");
        out.battery_wmi_discharging = v_bool(&r, "Discharging");
        out.battery_wmi_voltage_mv = v_u64(&r, "Voltage")
            .filter(|&v| v > 0 && v < 100_000)
            .map(|v| v as u32);
        out.battery_wmi_charge_mw = v_u64(&r, "ChargeRate")
            .filter(|&v| v < 1_000_000)
            .map(|v| v as u32);
        out.battery_wmi_discharge_mw = v_u64(&r, "DischargeRate")
            .filter(|&v| v < 1_000_000)
            .map(|v| v as u32);
        out.battery_wmi_remaining_mwh = v_u64(&r, "RemainingCapacity")
            .filter(|&v| v > 0 && v < 1_000_000)
            .map(|v| v as u32);
        break;
    }

    for r in raw_rows(
        &conns.wmi,
        "SELECT FullChargedCapacity FROM BatteryFullChargedCapacity",
    ) {
        out.battery_wmi_full_mwh = v_u64(&r, "FullChargedCapacity")
            .filter(|&v| v > 0 && v < 1_000_000)
            .map(|v| v as u32);
        break;
    }

    for r in raw_rows(&conns.wmi, "SELECT CycleCount FROM BatteryCycleCount") {
        out.battery_wmi_cycle_count = v_u64(&r, "CycleCount")
            .filter(|&v| v > 0)
            .map(|v| v as u32);
        break;
    }

    for r in raw_rows(&conns.wmi, "SELECT Temperature FROM BatteryTemperature") {
        if let Some(t) = v_u64(&r, "Temperature") {
            if t > 2000 && t < 4500 {
                let c = (t as f32 / 10.0) - 273.15;
                if (-10.0..120.0).contains(&c) {
                    out.battery_wmi_temp_c = Some(c);
                }
            }
        }
        break;
    }

    // 5. Physical Disk live read/write & active time
    for r in raw_rows(
        &conns.cimv2,
        "SELECT Name, DiskReadBytesPersec, DiskWriteBytesPersec, PercentDiskTime FROM Win32_PerfFormattedData_PerfDisk_PhysicalDisk",
    ) {
        let name = v_str(&r, "Name");
        if name == "_Total" || name.is_empty() {
            continue;
        }
        let disk_idx = name.split_whitespace().next().unwrap_or(&name).to_string();
        let read_bps = v_u64(&r, "DiskReadBytesPersec").unwrap_or(0);
        let write_bps = v_u64(&r, "DiskWriteBytesPersec").unwrap_or(0);
        let active = (v_u64(&r, "PercentDiskTime").unwrap_or(0) as f32).min(100.0);
        out.disk_perf.insert(disk_idx, (read_bps, write_bps, active));
    }

    // 6. Optional Storage Reliability (NVMe/SSD Temperature & Wear)
    if poll_smart {
        for r in raw_rows(
            &conns.storage,
            "SELECT DeviceId, Temperature, Wear, PowerOnHours FROM MSFT_StorageReliabilityCounter",
        ) {
            let dev_id = v_str(&r, "DeviceId");
            let temp = v_u64(&r, "Temperature")
                .filter(|&t| t > 0 && t < 130)
                .map(|t| t as f32);
            let wear = v_u64(&r, "Wear").filter(|&w| w <= 100).map(|w| w as u32);
            let poh = v_u64(&r, "PowerOnHours").filter(|&h| h > 0);
            if !dev_id.is_empty() {
                out.disk_reliability.insert(dev_id, (temp, wear, poh));
            }
        }
    }

    // 7. GPU Engine Utilization (aggregated per LUID and engine type)
    let mut gpu_eng: HashMap<String, (f32, f32, f32, f32, f32)> = HashMap::new();
    for r in raw_rows(
        &conns.cimv2,
        "SELECT Name, UtilizationPercentage FROM Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine",
    ) {
        let util = v_f64(&r, "UtilizationPercentage").unwrap_or(0.0) as f32;
        if util <= 0.0 {
            continue;
        }
        let name = v_str(&r, "Name").to_lowercase();
        if let Some(luid) = extract_luid(&name) {
            let entry = gpu_eng.entry(luid).or_insert((0.0, 0.0, 0.0, 0.0, 0.0));
            if name.contains("engtype_3d") {
                entry.1 = (entry.1 + util).min(100.0);
            } else if name.contains("engtype_copy") {
                entry.2 = (entry.2 + util).min(100.0);
            } else if name.contains("engtype_videodecode") {
                entry.3 = (entry.3 + util).min(100.0);
            } else if name.contains("engtype_videoencode") {
                entry.4 = (entry.4 + util).min(100.0);
            }
            entry.0 = entry.0.max(entry.1).max(entry.2).max(entry.3).max(entry.4);
            // Also catch compute / other engines
            if !name.contains("engtype_3d")
                && !name.contains("engtype_copy")
                && !name.contains("engtype_videodecode")
                && !name.contains("engtype_videoencode")
            {
                entry.0 = entry.0.max(util.min(100.0));
            }
        }
    }
    out.gpu_util_by_luid = gpu_eng;

    // 8. GPU Adapter Memory
    for r in raw_rows(
        &conns.cimv2,
        "SELECT Name, DedicatedUsage, SharedUsage FROM Win32_PerfFormattedData_GPUPerformanceCounters_GPUAdapterMemory",
    ) {
        let name = v_str(&r, "Name").to_lowercase();
        if let Some(luid) = extract_luid(&name) {
            let ded = v_u64(&r, "DedicatedUsage").unwrap_or(0);
            let sh = v_u64(&r, "SharedUsage").unwrap_or(0);
            let entry = out.gpu_mem_by_luid.entry(luid).or_insert((0, 0));
            entry.0 = entry.0.max(ded);
            entry.1 = entry.1.max(sh);
        }
    }

    // 9. Optional LibreHardwareMonitor / OpenHardwareMonitor sensors
    if conns.lhm.is_some() {
        for r in raw_rows(
            &conns.lhm,
            "SELECT Name, SensorType, Value FROM Sensor",
        ) {
            let stype = v_str(&r, "SensorType");
            let name = v_str(&r, "Name");
            if let Some(val) = v_f64(&r, "Value") {
                let unit = match stype.as_str() {
                    "Temperature" => "°C",
                    "Power" => "W",
                    "Voltage" => "V",
                    "Fan" => "RPM",
                    "Clock" => "MHz",
                    "Load" => "%",
                    _ => continue,
                };
                out.lhm_sensors.push(ExtraSensor {
                    category: stype,
                    name,
                    value: val as f32,
                    unit: unit.to_string(),
                });
            }
        }
    }

    out
}

fn extract_luid(name_lower: &str) -> Option<String> {
    let idx = name_lower.find("luid_0x")?;
    let rest = &name_lower[idx..];
    // format: luid_0x00000000_0x00011c78
    let parts: Vec<&str> = rest.split('_').collect();
    if parts.len() >= 3 {
        Some(format!("{}_{}_{}", parts[0], parts[1], parts[2]))
    } else {
        None
    }
}
