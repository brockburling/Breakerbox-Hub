//! Running with Windows' permission, set up once.
//!
//! Some of what Breakerbox does needs Windows' permission (the
//! processor's temperature through AMD's kit or PawnIO, stopping iCUE's service).
//! So a Breakerbox started the ordinary way starts itself again with
//! permission and steps aside. Windows asks the user the first time;
//! after that a task of Windows' own, made then, starts it without
//! asking. That task is only made for a Breakerbox in a folder that
//! ordinary programs can't write to (an installed one): a task that runs
//! a file anyone could swap for another would hand Windows' permission
//! to whatever swapped it. A Breakerbox elsewhere (the development
//! build) is asked for each time instead.

use std::path::Path;

/// What a Breakerbox that has just started does about permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Carry on as it is.
    Stay,
    /// Have Windows' task start it with permission, and step aside.
    RunTask,
    /// Ask Windows (the user sees its question), and step aside if the
    /// answer is yes.
    Ask,
}

/// What this start is like.
#[derive(Clone, Copy, Debug)]
pub struct Start {
    /// Already running with permission.
    pub elevated: bool,
    /// A test run never asks for anything.
    pub test_run: bool,
    /// The program is in a folder ordinary programs can't write to.
    pub protected: bool,
    /// Windows' task for this program is there.
    pub task: bool,
}

pub fn step(start: Start) -> Step {
    if start.elevated || start.test_run {
        Step::Stay
    } else if start.protected && start.task {
        Step::RunTask
    } else {
        Step::Ask
    }
}

pub use breakerbox_core::{old_task_name, task_name};

/// The task as Windows' task list takes it: started only when asked,
/// by this user, with the highest permission the user has, never stopped
/// for running long, on battery or not.
pub fn task_xml(exe: &Path, tray: bool, user: &str) -> String {
    let escape = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let arguments = if tray { "--tray" } else { "" };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Breakerbox Hub with Windows' permission, which you gave once.</Description></RegistrationInfo>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>{command}</Command><Arguments>{arguments}</Arguments></Exec></Actions>
</Task>
"#,
        user = escape(user),
        command = escape(&exe.to_string_lossy()),
    )
}

/// The parts that ask Windows.
#[cfg(windows)]
pub mod windows {
    use super::{old_task_name, task_name, task_xml};
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    /// Windows' own task tool, started without a window of its own.
    fn schtasks(arguments: &[&str]) -> bool {
        const NO_WINDOW: u32 = 0x0800_0000;
        Command::new("schtasks").args(arguments).creation_flags(NO_WINDOW).output().is_ok_and(|done| done.status.success())
    }

    pub fn task_exists(exe: &Path, tray: bool) -> bool {
        schtasks(&["/query", "/tn", &task_name(exe, tray)])
    }

    /// Has Windows start the task now. Windows doesn't ask the user.
    pub fn run_task(exe: &Path, tray: bool) -> bool {
        schtasks(&["/run", "/tn", &task_name(exe, tray)])
    }

    /// The task under the name it had before it moved into Breakerbox
    /// Hub's own folder in the Task Scheduler.
    pub fn old_task_exists(exe: &Path, tray: bool) -> bool {
        schtasks(&["/query", "/tn", &old_task_name(exe, tray)])
    }

    pub fn run_old_task(exe: &Path, tray: bool) -> bool {
        schtasks(&["/run", "/tn", &old_task_name(exe, tray)])
    }

    /// Moves tasks made under the old name into the folder: the new ones
    /// are made, and only then are the old ones taken away. Needs
    /// Windows' permission. Does nothing where there is no old one.
    pub fn bring_tasks_over(exe: &Path) {
        if task_exists(exe, false) || !old_task_exists(exe, false) {
            return;
        }
        if make_tasks(exe) {
            for tray in [false, true] {
                schtasks(&["/delete", "/tn", &old_task_name(exe, tray), "/f"]);
            }
        }
    }

    /// Makes the two tasks (window and tray) for the Breakerbox at this
    /// path. Needs Windows' permission.
    pub fn make_tasks(exe: &Path) -> bool {
        let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
            (Ok(domain), Ok(name)) => format!(r"{domain}\{name}"),
            (_, Ok(name)) => name,
            _ => return false,
        };
        [false, true].into_iter().all(|tray| {
            // Beside the program, which is in a folder ordinary programs
            // can't write to: they could change it in the temp folder
            // before Windows' tool reads it.
            let Some(folder) = exe.parent() else { return false };
            let file = folder.join(format!("{}{}-{}.xml", breakerbox_core::TASK_FILE, std::process::id(), tray as u8));
            // Windows' task tool reads this kind of file as UTF-16.
            let mut bytes = vec![0xFF, 0xFE];
            bytes.extend(task_xml(exe, tray, &user).encode_utf16().flat_map(u16::to_le_bytes));
            let made = std::fs::write(&file, bytes).is_ok() && schtasks(&["/create", "/tn", &task_name(exe, tray), "/xml", &file.to_string_lossy(), "/f"]);
            let _ = std::fs::remove_file(&file);
            made
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn start() -> Start {
        Start { elevated: false, test_run: false, protected: true, task: true }
    }

    #[test]
    fn a_breakerbox_with_permission_or_under_test_carries_on_as_it_is() {
        assert_eq!(step(Start { elevated: true, ..start() }), Step::Stay);
        assert_eq!(step(Start { test_run: true, ..start() }), Step::Stay);
        assert_eq!(step(Start { test_run: true, task: false, protected: false, ..start() }), Step::Stay, "a test run never asks Windows anything");
    }

    #[test]
    fn an_installed_breakerbox_asks_once_and_then_uses_its_task() {
        assert_eq!(step(Start { task: false, ..start() }), Step::Ask);
        assert_eq!(step(start()), Step::RunTask);
    }

    #[test]
    fn a_breakerbox_anyone_could_swap_is_asked_for_each_time() {
        // Even if a task of that name were there, it isn't used.
        assert_eq!(step(Start { protected: false, ..start() }), Step::Ask);
        assert_eq!(step(Start { protected: false, task: false, ..start() }), Step::Ask);
    }

    #[test]
    fn the_task_runs_this_program_with_permission_and_is_never_cut_short() {
        let xml = task_xml(&PathBuf::from(r"C:\Program Files\R&D\Breakerbox.exe"), true, r"PC\someone");
        for wanted in [
            "<RunLevel>HighestAvailable</RunLevel>",
            "<LogonType>InteractiveToken</LogonType>",
            r"<UserId>PC\someone</UserId>",
            r"<Command>C:\Program Files\R&amp;D\Breakerbox.exe</Command>",
            "<Arguments>--tray</Arguments>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
        ] {
            assert!(xml.contains(wanted), "no {wanted} in:\n{xml}");
        }
        assert!(!xml.contains("<Triggers>"), "it starts only when asked");
        assert!(task_xml(&PathBuf::from(r"C:\B.exe"), false, "u").contains("<Arguments></Arguments>"));
    }
}
