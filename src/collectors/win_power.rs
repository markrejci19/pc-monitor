use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::{
    CallNtPowerInformation, GetSystemPowerStatus, SystemBatteryState, BATTERY_INFORMATION,
    BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_WAIT_STATUS, BatteryInformation,
    BatteryTemperature, IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS,
    IOCTL_BATTERY_QUERY_TAG, SYSTEM_BATTERY_STATE, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

// GUID_DEVCLASS_BATTERY / GUID_DEVICE_BATTERY = {72631e54-78a4-11d0-bcf7-00aa00b7b32a}
const GUID_DEVICE_BATTERY: GUID = GUID::from_u128(0x72631e54_78a4_11d0_bcf7_00aa00b7b32a);

#[derive(Debug, Clone, Default)]
pub struct NativePowerSample {
    pub has_battery: bool,
    pub ac_online: bool,
    pub charging: bool,
    pub discharging: bool,
    pub battery_pct: Option<f32>,
    pub chemistry: String,
    pub design_capacity_mwh: Option<u32>,
    pub full_charged_capacity_mwh: Option<u32>,
    pub remaining_capacity_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
    pub voltage_mv: Option<u32>,
    /// Signed rate in mW: >0 charging, <0 discharging
    pub rate_mw: Option<i32>,
    pub estimated_runtime_secs: Option<u32>,
    pub battery_temp_c: Option<f32>,
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_as_admin() {
    if let Ok(exe_path) = std::env::current_exe() {
        let exe_wide: Vec<u16> = exe_path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let verb_wide: Vec<u16> = "runas\0".encode_utf16().collect();
        unsafe {
            let res = ShellExecuteW(
                None,
                PCWSTR(verb_wide.as_ptr()),
                PCWSTR(exe_wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if res.0 as isize > 32 {
                std::process::exit(0);
            }
        }
    }
}

pub fn query_native_power() -> NativePowerSample {
    let mut out = NativePowerSample::default();

    // 1. GetSystemPowerStatus
    unsafe {
        let mut sps = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut sps).is_ok() {
            out.ac_online = sps.ACLineStatus == 1;
            if sps.BatteryFlag != 128 && sps.BatteryFlag != 255 {
                out.has_battery = true;
            }
            if sps.BatteryLifePercent <= 100 {
                out.battery_pct = Some(sps.BatteryLifePercent as f32);
            }
            if sps.BatteryFlag & 8 != 0 {
                out.charging = true;
            }
            if sps.BatteryLifeTime != u32::MAX && sps.BatteryLifeTime > 0 {
                out.estimated_runtime_secs = Some(sps.BatteryLifeTime);
            }
        }
    }

    // 2. CallNtPowerInformation(SystemBatteryState)
    unsafe {
        let mut sbs: SYSTEM_BATTERY_STATE = zeroed();
        let status = CallNtPowerInformation(
            SystemBatteryState,
            None,
            0,
            Some(&mut sbs as *mut _ as *mut c_void),
            size_of::<SYSTEM_BATTERY_STATE>() as u32,
        );
        if status.0 == 0 {
            out.ac_online = sbs.AcOnLine.as_bool();
            if sbs.BatteryPresent.as_bool() {
                out.has_battery = true;
            }
            out.charging = sbs.Charging.as_bool();
            out.discharging = sbs.Discharging.as_bool();
            if sbs.MaxCapacity > 0 {
                out.full_charged_capacity_mwh = Some(sbs.MaxCapacity);
            }
            if sbs.RemainingCapacity > 0 {
                out.remaining_capacity_mwh = Some(sbs.RemainingCapacity);
            }
            // Rate is signed i32 cast as u32; 0x80000000 means unknown
            let signed_rate = sbs.Rate as i32;
            if signed_rate != i32::MIN {
                out.rate_mw = Some(signed_rate);
            }
            if sbs.EstimatedTime != u32::MAX && sbs.EstimatedTime > 0 {
                out.estimated_runtime_secs = Some(sbs.EstimatedTime);
            }
        }
    }

    // 3. Direct Battery IOCTL (gives Design Capacity, Chemistry, Voltage, CycleCount, Battery Temp)
    query_battery_ioctl(&mut out);

    out
}

fn query_battery_ioctl(out: &mut NativePowerSample) {
    unsafe {
        let hdev = match SetupDiGetClassDevsW(
            Some(&GUID_DEVICE_BATTERY),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };

        let mut iface_data = SP_DEVICE_INTERFACE_DATA {
            cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };

        if SetupDiEnumDeviceInterfaces(hdev, None, &GUID_DEVICE_BATTERY, 0, &mut iface_data).is_ok()
        {
            let mut required_size = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface_data,
                None,
                0,
                Some(&mut required_size),
                None,
            );

            if required_size > 0 && required_size < 4096 {
                let mut buf = vec![0u8; required_size as usize];
                let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;

                if SetupDiGetDeviceInterfaceDetailW(
                    hdev,
                    &iface_data,
                    Some(detail),
                    required_size,
                    None,
                    None,
                )
                .is_ok()
                {
                    let path_ptr = (*detail).DevicePath.as_ptr();
                    if let Ok(hbatt) = CreateFileW(
                        PCWSTR(path_ptr),
                        FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAGS_AND_ATTRIBUTES(0),
                        None,
                    ) {
                        if hbatt != INVALID_HANDLE_VALUE {
                            read_battery_handle(hbatt, out);
                            let _ = CloseHandle(hbatt);
                        }
                    }
                }
            }
        }

        let _ = SetupDiDestroyDeviceInfoList(hdev);
    }
}

unsafe fn read_battery_handle(hbatt: HANDLE, out: &mut NativePowerSample) {
    let mut tag: u32 = 0;
    let wait_timeout: u32 = 0;
    let mut bytes_ret: u32 = 0;

    if DeviceIoControl(
        hbatt,
        IOCTL_BATTERY_QUERY_TAG,
        Some(&wait_timeout as *const _ as *const c_void),
        size_of::<u32>() as u32,
        Some(&mut tag as *mut _ as *mut c_void),
        size_of::<u32>() as u32,
        Some(&mut bytes_ret),
        None,
    )
    .is_err()
        || tag == 0
    {
        return;
    }

    out.has_battery = true;

    // Query BATTERY_INFORMATION (DesignedCapacity, FullChargedCapacity, Chemistry, CycleCount)
    let mut bqi = BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: BatteryInformation,
        AtRate: 0,
    };
    let mut bi: BATTERY_INFORMATION = zeroed();
    if DeviceIoControl(
        hbatt,
        IOCTL_BATTERY_QUERY_INFORMATION,
        Some(&bqi as *const _ as *const c_void),
        size_of::<BATTERY_QUERY_INFORMATION>() as u32,
        Some(&mut bi as *mut _ as *mut c_void),
        size_of::<BATTERY_INFORMATION>() as u32,
        Some(&mut bytes_ret),
        None,
    )
    .is_ok()
    {
        if bi.DesignedCapacity > 0 && bi.DesignedCapacity != u32::MAX {
            out.design_capacity_mwh = Some(bi.DesignedCapacity);
        }
        if bi.FullChargedCapacity > 0 && bi.FullChargedCapacity != u32::MAX {
            out.full_charged_capacity_mwh = Some(bi.FullChargedCapacity);
        }
        if bi.CycleCount > 0 {
            out.cycle_count = Some(bi.CycleCount);
        }
        let chem_bytes: Vec<u8> = bi
            .Chemistry
            .iter()
            .copied()
            .filter(|&b| b != 0 && b.is_ascii_graphic())
            .collect();
        if !chem_bytes.is_empty() {
            out.chemistry = String::from_utf8_lossy(&chem_bytes).to_string();
        }
    }

    // Query BatteryTemperature (tenths of a Kelvin)
    bqi.InformationLevel = BatteryTemperature;
    let mut temp_dk: u32 = 0;
    if DeviceIoControl(
        hbatt,
        IOCTL_BATTERY_QUERY_INFORMATION,
        Some(&bqi as *const _ as *const c_void),
        size_of::<BATTERY_QUERY_INFORMATION>() as u32,
        Some(&mut temp_dk as *mut _ as *mut c_void),
        size_of::<u32>() as u32,
        Some(&mut bytes_ret),
        None,
    )
    .is_ok()
        && temp_dk > 2000
        && temp_dk < 4500
    {
        let c = (temp_dk as f32 / 10.0) - 273.15;
        if (-10.0..120.0).contains(&c) {
            out.battery_temp_c = Some(c);
        }
    }

    // Query BATTERY_STATUS (PowerState, Capacity, Voltage, Rate)
    let bws = BATTERY_WAIT_STATUS {
        BatteryTag: tag,
        Timeout: 0,
        PowerState: 0,
        LowCapacity: 0,
        HighCapacity: 0,
    };
    let mut bs: BATTERY_STATUS = zeroed();
    if DeviceIoControl(
        hbatt,
        IOCTL_BATTERY_QUERY_STATUS,
        Some(&bws as *const _ as *const c_void),
        size_of::<BATTERY_WAIT_STATUS>() as u32,
        Some(&mut bs as *mut _ as *mut c_void),
        size_of::<BATTERY_STATUS>() as u32,
        Some(&mut bytes_ret),
        None,
    )
    .is_ok()
    {
        // BATTERY_POWER_ON_LINE = 0x1, BATTERY_DISCHARGING = 0x2, BATTERY_CHARGING = 0x4
        out.ac_online = (bs.PowerState & 0x1) != 0;
        out.discharging = (bs.PowerState & 0x2) != 0;
        out.charging = (bs.PowerState & 0x4) != 0;
        if bs.Capacity != u32::MAX && bs.Capacity > 0 {
            out.remaining_capacity_mwh = Some(bs.Capacity);
        }
        if bs.Voltage != u32::MAX && bs.Voltage > 0 {
            out.voltage_mv = Some(bs.Voltage);
        }
        if bs.Rate != i32::MIN {
            out.rate_mw = Some(bs.Rate);
        }
    }
}
