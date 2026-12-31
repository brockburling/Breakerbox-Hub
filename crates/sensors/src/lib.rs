//! The temperatures Breakerbox can read, which never changes a device, and
//! the motherboard's own fan headers (`board`), which can be set.

pub mod board;
pub mod cpu;
pub mod gpu;
pub mod pawnio;

pub use cpu::Cpu;
pub use gpu::Gpu;

use breakerbox_core::Reading;

/// Something temperatures can be read from. The engine owns its sources and
/// reads them on its own thread.
pub trait Source: Send {
    /// The temperatures right now. Empty when they can't be read.
    fn read(&mut self) -> Vec<Reading>;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(f32);

    impl Source for Fixed {
        fn read(&mut self) -> Vec<Reading> {
            vec![Reading { id: "t".into(), label: "Test".into(), celsius: self.0 }]
        }
    }

    #[test]
    fn open_never_panics() {
        // With or without an NVIDIA card: an answer, never a crash.
        let _ = Gpu::open();
    }

    #[test]
    fn a_source_can_be_handed_to_another_thread() {
        let mut source: Box<dyn Source> = Box::new(Fixed(40.0));
        let read = std::thread::spawn(move || source.read()).join().unwrap();
        assert_eq!(read[0].celsius, 40.0);
    }

    /// Needs the user's PC, with AMD's Ryzen Master Monitoring SDK or
    /// PawnIO installed: reads the processor's temperature a few times. It
    /// changes nothing.
    #[test]
    #[ignore]
    fn cpu_on_this_pc() {
        let mut cpu = Cpu::new();
        for _ in 0..3 {
            let readings = cpu.read();
            println!("CPU {readings:?} {:?}", cpu.problem());
            assert_eq!(readings.len(), 1, "no temperature came");
            assert!(readings[0].celsius > 15.0 && readings[0].celsius < 100.0, "{readings:?}");
            std::thread::sleep(std::time::Duration::from_millis(1100));
        }
    }

    /// The same reading from a program started without Windows'
    /// permission, as Breakerbox usually runs: does AMD's library still
    /// answer? Starts this test program again that way and shows what it
    /// said. It changes nothing.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn cpu_as_an_ordinary_program_on_this_pc() {
        use std::os::windows::process::CommandExt;
        let exe = std::env::current_exe().unwrap();
        let out = std::env::temp_dir().join(format!("breakerbox-cpu-plain-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let line = format!(r#"/trustlevel:0x20000 "cmd /c {} --ignored --exact tests::cpu_on_this_pc --nocapture > {} 2>&1""#, exe.display(), out.display());
        let started = std::process::Command::new("runas").raw_arg(&line).output().expect("runas should start");
        println!("PLAIN runas said: {}{}", String::from_utf8_lossy(&started.stdout), String::from_utf8_lossy(&started.stderr));
        let mut said = String::new();
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            said = std::fs::read_to_string(&out).unwrap_or_default();
            if said.contains("test result") {
                break;
            }
        }
        println!("PLAIN the ordinary program said:\n{said}");
        let _ = std::fs::remove_file(&out);
        assert!(!said.is_empty(), "nothing came back from the ordinary program");
    }

    /// Needs the user's PC: it has an NVIDIA card.
    #[test]
    #[ignore]
    fn gpu_on_this_pc() {
        let mut gpu = Gpu::open().expect("the NVIDIA library should load on this PC");
        let readings = gpu.read();
        println!("{readings:?}");
        assert!(!readings.is_empty());
        assert_eq!(readings[0].id, "gpu0");
        for reading in &readings {
            assert!(reading.celsius > 15.0 && reading.celsius < 100.0, "{reading:?}");
        }
    }
}
