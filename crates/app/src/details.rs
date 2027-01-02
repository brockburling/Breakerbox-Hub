//! What a PC has, as text to paste to somebody who is helping: the
//! motherboard, its fan chip and every header, and each device by its
//! numbers. No serial numbers, no paths, no files.

/// One HID device's way in, as Windows lists it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Way {
    ids: (u16, u16),
    name: String,
    maker: String,
    usage: (u16, u16),
    sizes: (usize, usize, usize),
}

/// The devices, each with its ways in under it.
fn devices(mut ways: Vec<Way>) -> Vec<String> {
    ways.sort();
    ways.dedup();
    let mut lines = Vec::new();
    let mut last = None;
    for way in &ways {
        if last != Some(way.ids) {
            last = Some(way.ids);
            lines.push(format!("{:04X}:{:04X}  {}", way.ids.0, way.ids.1, [way.maker.trim(), way.name.trim()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" / ")));
        }
        lines.push(format!("    {:04X}:{:04X}  in {} out {} feature {}", way.usage.0, way.usage.1, way.sizes.0, way.sizes.1, way.sizes.2));
    }
    lines
}

/// Everything, with the latest of the log at the end: what "Copy PC details" copies.
pub fn all() -> String {
    let mut text = all_but_the_log();
    let problems = crate::mishaps::latest(&breakerbox_core::settings_dir(), 5);
    if !problems.is_empty() {
        text += "\r\n\r\nLatest problems:\r\n  ";
        text += &problems.join("\r\n  ");
    }
    let log = crate::log::latest(&breakerbox_core::settings_dir(), 150);
    if !log.is_empty() {
        text += "\r\n\r\nLatest of the log:\r\n";
        text += &log.join("\r\n");
    }
    text
}

/// Whether a running program is one of a hardware maker's, or another lighting or anti-cheat program, going by its name.
fn makers_program(name: &str) -> bool {
    const WORDS: [&str; 30] = [
        "razer", "rzsdk", "rzchroma", "rzaction", "gamemanagerservice", "lghub", "logi", "icue", "corsair", "steelseries", "armoury", "asus", "lightingservice", "aura", "nzxt", "signalrgb", "openrgb", "msi", "mystic", "gigabyte", "rgbfusion", "gcc", "hyperx", "ngenuity", "elgato", "wavelink", "streamdeck",
        "vgc", "vgtray", "faceit",
    ];
    let name = name.to_lowercase();
    WORDS.iter().any(|word| name.contains(word)) && !name.contains("breakerbox")
}

#[cfg(windows)]
pub fn all_but_the_log() -> String {
    use breakerbox_install::{Hive, Key};
    let about = |path: &str, what: &str| Key { hive: Hive::LocalMachine, path: path.to_string() }.text(what).unwrap_or_default();
    const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
    const WINDOWS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let mut lines = vec![
        format!("{} {}", breakerbox_core::NAME, env!("CARGO_PKG_VERSION")),
        format!("Windows build {} ({})", about(WINDOWS, "CurrentBuildNumber"), about(WINDOWS, "DisplayVersion")),
        format!("PC: {} {}", about(BIOS, "SystemManufacturer"), about(BIOS, "SystemProductName")),
        format!("Motherboard: {} {}", about(BIOS, "BaseBoardManufacturer"), about(BIOS, "BaseBoardProduct")),
        format!("Processor: {}", about(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").trim()),
        format!("PawnIO: {}", if breakerbox_install::pawnio_is_there() { "installed" } else { "not installed" }),
    ];
    // The graphics cards, as their drivers name them.
    const CARDS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let cards: Vec<String> = (0..4).map(|number| about(&format!(r"{CARDS}\{number:04}"), "DriverDesc")).filter(|name| !name.trim().is_empty()).collect();
    if !cards.is_empty() {
        lines.push(format!("Graphics: {}", cards.join(", ")));
    }
    if let Some(gigabytes) = crate::platform::memory_fitted() {
        lines.push(format!("Memory: {gigabytes} GB"));
    }
    let screens: Vec<String> = crate::platform::monitors().iter().map(|screen| format!("{}x{} at {:.0} %{}", screen.w, screen.h, screen.scale * 100.0, if screen.primary { " (main)" } else { "" })).collect();
    lines.push(format!("Screens: {}", screens.join(", ")));
    // Other makers' programs that are running: they can have a device, or leave it in a state of their own.
    {
        use breakerbox_devices::Lister;
        let mut theirs: Vec<String> = breakerbox_devices::WindowsLister.running().into_iter().filter(|name| makers_program(name)).collect();
        theirs.sort_unstable_by_key(|name| name.to_lowercase());
        theirs.dedup();
        lines.push(format!("Other makers' programs running: {}", if theirs.is_empty() { "none".to_string() } else { theirs.join(", ") }));
    }
    lines.extend(crate::boardfans::told());
    lines.push(String::new());
    lines.push("Lights Breakerbox found:".into());
    lines.extend(crate::desk::look().into_iter().map(|gear| format!("  {} ({}){}", gear.name, gear.key, gear.says.map(|says| format!(": {says}")).unwrap_or_default())));
    lines.extend(crate::desk::unlit().into_iter().map(|(key, why)| format!("  not lit: {key}: {why}")));
    lines.extend(breakerbox_gear::razer::learned().into_iter().map(|line| format!("  {line}")));
    // What Breakerbox itself has used since it started, and which of its threads did the work.
    #[cfg(windows)]
    if let Some((megabytes, seconds)) = crate::platform::own_use() {
        let most: Vec<String> = crate::platform::own_threads().into_iter().filter(|(_, seconds)| *seconds > 0).take(8).map(|(name, seconds)| format!("{name} {seconds} s")).collect();
        lines.push(String::new());
        lines.push(format!("Breakerbox itself: memory {megabytes} MB, processor time {seconds} s since it started{}", if most.is_empty() { String::new() } else { format!(" ({})", most.join(", ")) }));
    }
    lines.push(String::new());
    lines.push("Devices:".into());
    lines.extend(devices(breakerbox_hid::list().into_iter().map(|one| Way { ids: (one.vid, one.pid), name: one.name, maker: one.maker, usage: (one.usage_page, one.usage), sizes: (one.input, one.output, one.feature) }).collect()));
    lines.join("\r\n")
}

#[cfg(not(windows))]
pub fn all_but_the_log() -> String {
    devices(Vec::new()).join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_device_is_named_once_with_every_way_in_under_it() {
        let way = |usage| Way { ids: (0x3151, 0x5002), name: "Akko Keyboard ".into(), maker: "ROYUAN".into(), usage, sizes: (0, 0, 65) };
        assert_eq!(devices(vec![way((0xFFFF, 2)), way((1, 6)), way((0xFFFF, 2))]), ["3151:5002  ROYUAN / Akko Keyboard", "    0001:0006  in 0 out 0 feature 65", "    FFFF:0002  in 0 out 0 feature 65"]);
    }

    #[test]
    fn other_makers_programs_are_known_by_their_names() {
        for theirs in ["RazerAppEngine.exe", "RzSDKService.exe", "GameManagerService3.exe", "lghub_agent.exe", "iCUE.exe", "vgc.exe", "LightingService.exe"] {
            assert!(makers_program(theirs), "{theirs}");
        }
        for other in ["explorer.exe", "LeagueClient.exe", "Breakerbox-Hub.exe", "chrome.exe"] {
            assert!(!makers_program(other), "{other}");
        }
    }

    #[test]
    #[ignore = "reads this PC's devices"]
    fn details_of_this_pc() {
        println!("{}", all());
    }
}
