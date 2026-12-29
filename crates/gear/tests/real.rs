//! Needs a real PC: lists what could be lit. Looks through Windows'
//! list only; no device is sent anything.
#![cfg(windows)]

#[test]
#[ignore]
fn gear_on_this_pc() {
    for listed in breakerbox_hid::list().iter().filter(|listed| listed.usage_page == 0x59 || listed.usage_page >= 0xFF00) {
        println!("HID {:04X}:{:04X} page {:04X} usage {:02X} in {} out {} feature {} {:?} {}", listed.vid, listed.pid, listed.usage_page, listed.usage, listed.input, listed.output, listed.feature, listed.parts, listed.name);
    }
    for found in breakerbox_gear::look(|_, _| false) {
        println!("GEAR {:04X}:{:04X} {:?}", found.vid, found.pid, found);
    }
}
