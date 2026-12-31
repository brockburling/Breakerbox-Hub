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

#[cfg(windows)]
pub fn all() -> String {
    use breakerbox_install::{Hive, Key};
    let about = |path: &str, what: &str| Key { hive: Hive::LocalMachine, path: path.to_string() }.text(what).unwrap_or_default();
    const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
    const WINDOWS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let mut lines = vec![
        format!("{} {}", breakerbox_core::NAME, env!("CARGO_PKG_VERSION")),
        format!("Windows build {}", about(WINDOWS, "CurrentBuildNumber")),
        format!("PC: {} {}", about(BIOS, "SystemManufacturer"), about(BIOS, "SystemProductName")),
        format!("Motherboard: {} {}", about(BIOS, "BaseBoardManufacturer"), about(BIOS, "BaseBoardProduct")),
        format!("Processor: {}", about(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").trim()),
        format!("PawnIO: {}", if breakerbox_install::pawnio_is_there() { "installed" } else { "not installed" }),
    ];
    lines.extend(crate::boardfans::told());
    lines.push(String::new());
    lines.push("Lights Breakerbox found:".into());
    lines.extend(crate::desk::look().into_iter().map(|gear| format!("  {} ({}){}", gear.name, gear.key, gear.says.map(|says| format!(": {says}")).unwrap_or_default())));
    lines.extend(crate::desk::unlit().into_iter().map(|(key, why)| format!("  not lit: {key}: {why}")));
    lines.push(String::new());
    lines.push("Devices:".into());
    lines.extend(devices(breakerbox_hid::list().into_iter().map(|one| Way { ids: (one.vid, one.pid), name: one.name, maker: one.maker, usage: (one.usage_page, one.usage), sizes: (one.input, one.output, one.feature) }).collect()));
    lines.join("\r\n")
}

#[cfg(not(windows))]
pub fn all() -> String {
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
    #[ignore = "reads this PC's devices"]
    fn details_of_this_pc() {
        println!("{}", all());
    }
}
