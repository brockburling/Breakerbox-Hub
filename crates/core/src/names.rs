//! The names a running Breakerbox answers to. A second start uses them to
//! reach the first, and Setup and the uninstaller use them to ask it to
//! stop, so they are kept in one place.

/// What marks a Breakerbox as running. `instance` is `main` for the
/// everyday one; test runs use names of their own.
pub fn running_name(instance: &str) -> String {
    format!("Local\\breakerbox-{instance}")
}

/// The signal that asks the running Breakerbox to show its window.
pub fn show_signal(instance: &str) -> String {
    format!("Local\\breakerbox-show-{instance}")
}

/// The signal that asks the running Breakerbox to stop.
pub fn quit_signal(instance: &str) -> String {
    format!("Local\\breakerbox-quit-{instance}")
}

/// The name of Windows' task that starts the Breakerbox at this path
/// with Windows' permission: one for each place a Breakerbox is, so an
/// installed one and another don't take each other's. The uninstaller
/// removes them by the same names.
pub fn task_name(exe: &std::path::Path, tray: bool) -> String {
    // FNV-1a over the path, without regard to case.
    let mut hash: u32 = 0x811C_9DC5;
    for byte in exe.to_string_lossy().to_lowercase().bytes() {
        hash = (hash ^ byte as u32).wrapping_mul(0x0100_0193);
    }
    format!("{TASK_FOLDER}\\{} {hash:08x}", if tray { "Start in tray" } else { "Start" })
}

/// How the file a task is made from is named, while it is made: beside the program.
pub const TASK_FILE: &str = "breakerbox-task-";

/// The folder Breakerbox's tasks are in, in Windows' Task Scheduler: its
/// own name, so they are easy to find.
pub const TASK_FOLDER: &str = "Breakerbox Hub";

/// The task's name before 0.57.13, when it sat loose in the list as
/// "Breakerbox 1a2b3c4d": still looked for, so a task made then is used
/// once more and then replaced.
pub fn old_task_name(exe: &std::path::Path, tray: bool) -> String {
    let named = task_name(exe, tray);
    let hash = named.rsplit(' ').next().unwrap_or_default();
    format!("Breakerbox {hash}{}", if tray { " tray" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_a_running_breakerbox_answers_to() {
        assert_eq!(running_name("main"), r"Local\breakerbox-main");
        assert_eq!(show_signal("main"), r"Local\breakerbox-show-main");
        assert_eq!(quit_signal("main"), r"Local\breakerbox-quit-main");
        // Every instance has its own, so a test run never reaches the
        // everyday Breakerbox.
        assert_ne!(quit_signal("main"), quit_signal("test-life"));
    }

    #[test]
    fn each_place_a_breakerbox_is_has_a_task_name_of_its_own() {
        let installed = std::path::PathBuf::from(r"C:\Program Files\Breakerbox\Breakerbox.exe");
        let name = task_name(&installed, false);
        assert!(name.starts_with(r"Breakerbox Hub\Start ") && name.len() == r"Breakerbox Hub\Start ".len() + 8, "{name}");
        assert_eq!(name, task_name(&std::path::PathBuf::from(r"c:\program files\BREAKERBOX\breakerbox.exe"), false), "Windows doesn't mind the case, so neither does the name");
        assert_ne!(name, task_name(&std::path::PathBuf::from(r"D:\Apps\Breakerbox\Breakerbox.exe"), false));
        assert_eq!(task_name(&installed, true), name.replace("Start ", "Start in tray "));
        // The name it had before it moved into its folder.
        let hash = name.rsplit(' ').next().unwrap();
        assert_eq!(old_task_name(&installed, false), format!("Breakerbox {hash}"));
        assert_eq!(old_task_name(&installed, true), format!("Breakerbox {hash} tray"));
    }

}
