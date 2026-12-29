//! What Windows can tell any program about heat and load, with no extra
//! driver: its own "thermal zones" (which a motherboard may or may not
//! fill in) and how busy the processor is.
//!
//! `ignored what_windows_knows_on_this_pc` prints both. It only reads
//! Windows' own counters and changes nothing.
#![cfg(windows)]

use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Every instance a counter has right now, with its value.
unsafe fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64, u32)> {
    let (mut size, mut count) = (0u32, 0u32);
    // SAFETY (whole function): with no buffer the first call only says how
    // much room is needed; the buffer is made of u64s so the items in it
    // sit where they should, and names are read up to their closing zero.
    unsafe {
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, null_mut()) != PDH_MORE_DATA {
            return Vec::new();
        }
        let mut room = vec![0u64; (size as usize).div_ceil(8)];
        let items = room.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
            return Vec::new();
        }
        (0..count as usize)
            .map(|index| {
                let item = &*items.add(index);
                let mut length = 0;
                while *item.szName.add(length) != 0 {
                    length += 1;
                }
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, length));
                (name, item.FmtValue.Anonymous.doubleValue, item.FmtValue.CStatus)
            })
            .collect()
    }
}

#[test]
#[ignore]
fn what_windows_knows_on_this_pc() {
    let asked = [
        (r"\Thermal Zone Information(*)\Temperature", "thermal zone, kelvin"),
        (r"\Thermal Zone Information(*)\High Precision Temperature", "thermal zone, tenths of a kelvin"),
        (r"\Processor Information(_Total)\% Processor Utility", "processor load, percent"),
        (r"\Processor Information(_Total)\% Processor Time", "processor time, percent"),
    ];
    // SAFETY: the query and its counters are made, read and closed here.
    unsafe {
        let mut query = null_mut();
        assert_eq!(PdhOpenQueryW(null(), 0, &mut query), 0, "Windows' counters couldn't be opened");
        let mut counters = Vec::new();
        for (path, what) in asked {
            let mut counter = null_mut();
            let status = PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, &mut counter);
            if status == 0 {
                counters.push((counter, what));
            } else {
                println!("WINDOWS has no \"{path}\" here (0x{status:08X})");
            }
        }
        // Load is worked out between two looks, a second apart.
        PdhCollectQueryData(query);
        std::thread::sleep(Duration::from_secs(1));
        PdhCollectQueryData(query);
        for (counter, what) in counters {
            let found = values(counter);
            if found.is_empty() {
                println!("WINDOWS gave nothing for: {what}");
            }
            for (name, value, status) in found {
                println!("WINDOWS {what}: \"{name}\" = {value:.1} (status 0x{status:08X})");
            }
        }
        PdhCloseQuery(query);
    }
}

/// What this PC's motherboard hands out through Windows itself (its WMI
/// lists), with nothing installed: looked at, never changed.
#[test]
#[ignore]
fn what_the_board_gives_on_this_pc() {
    let ask = |script: &str| {
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).output().expect("PowerShell should start");
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    };
    println!("BOARD namespaces under root:\n{}", ask("Get-CimInstance -Namespace root -ClassName __NAMESPACE | ForEach-Object { $_.Name } | Sort-Object"));
    println!(
        "BOARD classes in root\\WMI that aren't Windows' own:\n{}",
        ask("Get-CimClass -Namespace root/WMI | ForEach-Object { $_.CimClassName } | Where-Object { $_ -notmatch '^(MS|__|Win|CIM_|Msft|BTH|Kernel|Wmi|Wd|Idle|Processor|Lbfo|Rdyboost|Sys|Reg|WHEA|HID|IP|Nd|Net|RSS|RSC|Tcp|Udp|Cx|Bcd|Battery|Batt)' } | Sort-Object"),
    );
    println!("BOARD ACPI thermal zones:\n{}", ask("Get-CimInstance -Namespace root/WMI -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue | ForEach-Object { $_.InstanceName + ' ' + (($_.CurrentTemperature / 10) - 273.15) }; 'done'"));
    println!("BOARD anything named for heat, fans or sensors, any namespace:\n{}", ask("Get-CimInstance -Namespace root -ClassName __NAMESPACE | ForEach-Object { $n = 'root/' + $_.Name; Get-CimClass -Namespace $n -ErrorAction SilentlyContinue | Where-Object { $_.CimClassName -match 'Temp|Therm|Fan|Sensor|ASRock|Hardware[Mm]on|SuperIO|Nuvoton' -and $_.CimClassName -notmatch '^(CIM_|Win32_Perf|__)' } | ForEach-Object { $n + ' ' + $_.CimClassName } }"));
    println!("BOARD AMD's and others' drivers and services:\n{}", ask("Get-CimInstance Win32_SystemDriver | Where-Object { $_.Name -match 'AMD|Ryzen|ASRock|AsrDrv|AxtuDrv|HWiNFO|PawnIO|WinRing|RTCore|cpuz|inpout' } | ForEach-Object { $_.Name + ' | ' + $_.State + ' | ' + $_.PathName }"));
}
