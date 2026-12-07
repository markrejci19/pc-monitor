use std::ffi::{c_char, c_uint, c_void, CStr};
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

#[derive(Debug, Clone, Default)]
pub struct DxgiAdapterInfo {
    pub name: String,
    pub vendor: String,
    pub luid_key: String,
    pub dedicated_vram_bytes: u64,
    pub shared_mem_bytes: u64,
}

pub fn query_dxgi_adapters() -> Vec<DxgiAdapterInfo> {
    let mut list = Vec::new();
    unsafe {
        let factory: IDXGIFactory1 = match CreateDXGIFactory1() {
            Ok(f) => f,
            Err(_) => return list,
        };
        let mut idx = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(idx) {
            idx += 1;
            if let Ok(desc) = adapter.GetDesc1() {
                // Skip Microsoft Basic Render Driver (software adapter)
                if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                    continue;
                }
                let end = desc
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(desc.Description.len());
                let name = String::from_utf16_lossy(&desc.Description[..end])
                    .trim()
                    .to_string();
                let vendor = match desc.VendorId {
                    0x10DE => "NVIDIA",
                    0x1002 | 0x1022 => "AMD",
                    0x8086 => "Intel",
                    0x1414 => "Microsoft",
                    _ => "Other",
                }
                .to_string();

                let luid_key = format!(
                    "luid_0x{:08x}_0x{:08x}",
                    desc.AdapterLuid.HighPart as u32, desc.AdapterLuid.LowPart
                );

                list.push(DxgiAdapterInfo {
                    name,
                    vendor,
                    luid_key,
                    dedicated_vram_bytes: desc.DedicatedVideoMemory as u64,
                    shared_mem_bytes: desc.SharedSystemMemory as u64,
                });
            }
        }
    }
    list
}

// =========================================================================
// Optional Dynamic NVIDIA NVML (loads nvml.dll at runtime if present)
// =========================================================================

#[derive(Debug, Clone, Default)]
pub struct NvmlGpuSample {
    pub name: String,
    pub temperature_c: Option<f32>,
    pub power_draw_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub fan_speed_pct: Option<u32>,
    pub gpu_util_pct: Option<f32>,
    pub mem_used_bytes: Option<u64>,
    pub mem_total_bytes: Option<u64>,
    pub core_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
}

#[repr(C)]
struct NvmlUtilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

type FnInit = unsafe extern "C" fn() -> c_uint;
type FnShutdown = unsafe extern "C" fn() -> c_uint;
type FnDeviceGetCount = unsafe extern "C" fn(*mut c_uint) -> c_uint;
type FnDeviceGetHandle = unsafe extern "C" fn(c_uint, *mut *mut c_void) -> c_uint;
type FnDeviceGetName = unsafe extern "C" fn(*mut c_void, *mut c_char, c_uint) -> c_uint;
type FnDeviceGetTemp = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_uint;
type FnDeviceGetPower = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_uint;
type FnDeviceGetPowerLimit = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_uint;
type FnDeviceGetFan = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_uint;
type FnDeviceGetUtil = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> c_uint;
type FnDeviceGetMem = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> c_uint;
type FnDeviceGetClock = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_uint;

pub struct NvmlHandle {
    _module: HMODULE,
    shutdown: Option<FnShutdown>,
    get_count: FnDeviceGetCount,
    get_handle: FnDeviceGetHandle,
    get_name: Option<FnDeviceGetName>,
    get_temp: Option<FnDeviceGetTemp>,
    get_power: Option<FnDeviceGetPower>,
    get_power_limit: Option<FnDeviceGetPowerLimit>,
    get_fan: Option<FnDeviceGetFan>,
    get_util: Option<FnDeviceGetUtil>,
    get_mem: Option<FnDeviceGetMem>,
    get_clock: Option<FnDeviceGetClock>,
}

unsafe impl Send for NvmlHandle {}

impl Drop for NvmlHandle {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown {
            unsafe {
                let _ = shutdown();
            }
        }
    }
}

unsafe fn load_sym<T>(module: HMODULE, name: &[u8]) -> Option<T> {
    let ptr = GetProcAddress(module, PCSTR(name.as_ptr()))?;
    Some(std::mem::transmute_copy(&ptr))
}

impl NvmlHandle {
    pub fn try_load() -> Option<Self> {
        unsafe {
            let candidates = [
                "nvml.dll\0",
                "C:\\Windows\\System32\\nvml.dll\0",
                "C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll\0",
            ];
            let mut module = None;
            for path in candidates {
                let wide: Vec<u16> = path.encode_utf16().collect();
                if let Ok(m) = LoadLibraryW(PCWSTR(wide.as_ptr())) {
                    if !m.is_invalid() {
                        module = Some(m);
                        break;
                    }
                }
            }
            let module = module?;

            let init: FnInit = load_sym(module, b"nvmlInit_v2\0")
                .or_else(|| load_sym(module, b"nvmlInit\0"))?;
            if init() != 0 {
                return None;
            }

            let get_count: FnDeviceGetCount = load_sym(module, b"nvmlDeviceGetCount_v2\0")
                .or_else(|| load_sym(module, b"nvmlDeviceGetCount\0"))?;
            let get_handle: FnDeviceGetHandle =
                load_sym(module, b"nvmlDeviceGetHandleByIndex_v2\0")
                    .or_else(|| load_sym(module, b"nvmlDeviceGetHandleByIndex\0"))?;

            Some(Self {
                _module: module,
                shutdown: load_sym(module, b"nvmlShutdown\0"),
                get_count,
                get_handle,
                get_name: load_sym(module, b"nvmlDeviceGetName\0"),
                get_temp: load_sym(module, b"nvmlDeviceGetTemperature\0"),
                get_power: load_sym(module, b"nvmlDeviceGetPowerUsage\0"),
                get_power_limit: load_sym(module, b"nvmlDeviceGetEnforcedPowerLimit\0")
                    .or_else(|| load_sym(module, b"nvmlDeviceGetPowerManagementLimit\0")),
                get_fan: load_sym(module, b"nvmlDeviceGetFanSpeed\0"),
                get_util: load_sym(module, b"nvmlDeviceGetUtilizationRates\0"),
                get_mem: load_sym(module, b"nvmlDeviceGetMemoryInfo\0"),
                get_clock: load_sym(module, b"nvmlDeviceGetClockInfo\0"),
            })
        }
    }

    pub fn sample_all(&self) -> Vec<NvmlGpuSample> {
        let mut out = Vec::new();
        unsafe {
            let mut count: c_uint = 0;
            if (self.get_count)(&mut count) != 0 || count == 0 {
                return out;
            }
            for i in 0..count {
                let mut dev: *mut c_void = std::ptr::null_mut();
                if (self.get_handle)(i, &mut dev) != 0 || dev.is_null() {
                    continue;
                }
                let mut s = NvmlGpuSample::default();
                if let Some(f) = self.get_name {
                    let mut buf = [0u8; 96];
                    if f(dev, buf.as_mut_ptr() as *mut c_char, buf.len() as c_uint) == 0 {
                        if let Ok(cstr) = CStr::from_bytes_until_nul(&buf) {
                            s.name = cstr.to_string_lossy().to_string();
                        }
                    }
                }
                if let Some(f) = self.get_temp {
                    let mut t: c_uint = 0;
                    if f(dev, 0, &mut t) == 0 {
                        s.temperature_c = Some(t as f32);
                    }
                }
                if let Some(f) = self.get_power {
                    let mut mw: c_uint = 0;
                    if f(dev, &mut mw) == 0 {
                        s.power_draw_w = Some(mw as f32 / 1000.0);
                    }
                }
                if let Some(f) = self.get_power_limit {
                    let mut mw: c_uint = 0;
                    if f(dev, &mut mw) == 0 {
                        s.power_limit_w = Some(mw as f32 / 1000.0);
                    }
                }
                if let Some(f) = self.get_fan {
                    let mut pct: c_uint = 0;
                    if f(dev, &mut pct) == 0 {
                        s.fan_speed_pct = Some(pct);
                    }
                }
                if let Some(f) = self.get_util {
                    let mut u = NvmlUtilization { gpu: 0, memory: 0 };
                    if f(dev, &mut u) == 0 {
                        s.gpu_util_pct = Some(u.gpu as f32);
                    }
                }
                if let Some(f) = self.get_mem {
                    let mut m = NvmlMemory {
                        total: 0,
                        free: 0,
                        used: 0,
                    };
                    if f(dev, &mut m) == 0 {
                        s.mem_used_bytes = Some(m.used);
                        s.mem_total_bytes = Some(m.total);
                    }
                }
                if let Some(f) = self.get_clock {
                    let mut c: c_uint = 0;
                    if f(dev, 0, &mut c) == 0 {
                        s.core_clock_mhz = Some(c);
                    }
                    let mut m: c_uint = 0;
                    if f(dev, 2, &mut m) == 0 {
                        s.mem_clock_mhz = Some(m);
                    }
                }
                out.push(s);
            }
        }
        out
    }
}
