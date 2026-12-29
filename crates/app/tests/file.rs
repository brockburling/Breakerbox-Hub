//! The built program file itself: what Windows reads from it before it
//! ever runs.

/// The file cargo just built.
fn program() -> Vec<u8> {
    std::fs::read(env!("CARGO_BIN_EXE_Breakerbox-Hub")).expect("the built program should be readable")
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn holds(bytes: &[u8], text: &str) -> bool {
    let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.windows(wide.len()).any(|window| window == wide)
}

/// A windowed program gets no command prompt of its own, so none is left
/// open behind Breakerbox, in the development build as in the release one.
#[test]
fn the_program_is_a_windowed_one_with_no_command_prompt() {
    let file = program();
    let header = u32_at(&file, 0x3c) as usize;
    assert_eq!(&file[header..header + 4], b"PE\0\0", "not a Windows program file");
    // "Subsystem" in the optional header: 2 is windowed, 3 is a console
    // program.
    let subsystem = u16_at(&file, header + 24 + 68);
    assert_eq!(subsystem, 2, "Breakerbox is built as a console program (3), which opens a command prompt");
}

/// Task Manager and Explorer take the name and the icon from the file.
#[test]
fn the_program_file_carries_its_name() {
    let file = program();
    assert!(holds(&file, "FileDescription"), "no version details in the program file");
    assert!(holds(&file, "ProductName"));
    assert!(holds(&file, "Breakerbox Hub"));
}

/// Whether the file names a library Windows is to load with it.
#[cfg(target_env = "msvc")]
fn asks_for(file: &[u8], library: &str) -> bool {
    file.windows(library.len()).any(|name| name.eq_ignore_ascii_case(library.as_bytes()))
}

/// Windows doesn't start a program that asks for a library, or a call in
/// one, that it hasn't got: nothing else about the program matters then.
#[test]
#[cfg(target_env = "msvc")]
fn the_program_starts_on_a_new_windows_and_on_windows_10() {
    let file = program();
    assert!(asks_for(&file, "kernel32.dll"), "every program asks for this one: the check itself is wrong");
    // Microsoft's C++ runtime comes with other programs, not with Windows.
    assert!(!asks_for(&file, "vcruntime140"), "it asks for a library a new Windows doesn't have");
    // Making a camera is Windows 11's: looked up when it is used (`vcam/src/feed.rs`).
    assert!(!asks_for(&file, "mfsensorgroup.dll"), "it asks for a call Windows 10 doesn't have");
}
