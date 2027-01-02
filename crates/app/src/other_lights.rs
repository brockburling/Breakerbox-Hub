//! Other makers' lighting programs that run as Windows services (ASUS's
//! LightingService and the like) and change the lights behind
//! Breakerbox's back: finding the ones this PC has, and stopping or
//! starting them when the user asks.

use breakerbox_devices::services::{self, Service, lighting_maker};
use std::path::Path;

/// One such service on this PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    /// Windows' own name for it, which stopping and starting go by.
    pub name: String,
    /// As Windows' list of services shows it.
    pub title: String,
    pub maker: &'static str,
    pub running: bool,
}

/// The lighting services among `every` service.
pub fn among(every: &[Service]) -> Vec<Other> {
    every
        .iter()
        .filter_map(|service| {
            let maker = lighting_maker(&service.name, &service.title, &service.program)?;
            Some(Other { name: service.name.clone(), title: service.title.clone(), maker, running: service.running })
        })
        .collect()
}

/// Windows' own lighting (Settings > Personalization > Dynamic
/// Lighting), listed beside the makers' services under this name.
pub const DYNAMIC: &str = "windows-dynamic-lighting";

/// Where Windows keeps this user's choice: one switch for all of it.
#[cfg(windows)]
fn dynamic_key() -> breakerbox_install::Key {
    breakerbox_install::Key { hive: breakerbox_install::Hive::CurrentUser, path: r"Software\Microsoft\Lighting".into() }
}
#[cfg(windows)]
const DYNAMIC_ON: &str = "AmbientLightingEnabled";

/// Windows' own lighting, on a PC where Windows has had a device to
/// light. On unless it has been switched off.
#[cfg(windows)]
fn dynamic() -> Option<Other> {
    let key = dynamic_key();
    let used = !crate::guard::keys_in(&format!(r"{}\Devices", key.path)).is_empty();
    used.then(|| Other { name: DYNAMIC.into(), title: "Dynamic Lighting".into(), maker: "Windows", running: key.number(DYNAMIC_ON) != Some(0) })
}
#[cfg(not(windows))]
fn dynamic() -> Option<Other> {
    None
}

/// The switch itself, as the one in Windows' settings. This user's own: no permission needed.
#[cfg(windows)]
fn set_dynamic(on: bool) -> std::io::Result<()> {
    crate::log::say("lights", &format!("Windows' Dynamic Lighting switched {}", if on { "on" } else { "off" }));
    dynamic_key().set_number(DYNAMIC_ON, u32::from(on))
}
#[cfg(not(windows))]
fn set_dynamic(_: bool) -> std::io::Result<()> {
    Ok(())
}

/// The lighting services this PC has, and Windows' own lighting. Only looks.
pub fn look() -> Vec<Other> {
    let mut all = services::all().map(|every| among(&every)).unwrap_or_default();
    all.extend(dynamic());
    all
}

/// Which of the services asked for may be stopped or started here: only
/// ones that are a maker's lighting service. Anything else that is
/// named is left alone, whoever asks.
pub fn allowed(every: &[Service], asked: &[String]) -> Vec<String> {
    among(every).into_iter().map(|other| other.name).filter(|name| asked.contains(name)).collect()
}

/// Stops or starts the lighting services named. Needs Windows'
/// permission.
pub fn act(stop: bool, asked: &[String]) -> std::io::Result<()> {
    if asked.iter().any(|name| name == DYNAMIC) {
        set_dynamic(!stop)?;
    }
    if asked.iter().all(|name| name == DYNAMIC) {
        return Ok(());
    }
    let limit = std::time::Duration::from_secs(30);
    let every = services::all()?;
    for name in allowed(&every, asked) {
        if stop { services::stop(&name, limit)? } else { services::start(&name, limit)? }
        // Stopped: the maker's app goes too, where it is running, or it
        // starts the service again. (Corsair's is iCUE, closed from its
        // own button; the shared service names no maker's app.)
        if stop
            && let Some(maker) = every.iter().find(|service| service.name == name).and_then(|service| lighting_maker(&service.name, &service.title, &service.program))
            && !matches!(maker, "Corsair" | "ASUS and others")
        {
            let _ = services::close_programs(services::lighting_words(maker));
        }
    }
    Ok(())
}

/// The same, from a Breakerbox that may not have Windows' permission:
/// done here if it has, and otherwise by a second start of the program
/// that Windows asks the user about.
pub fn ask(stop: bool, names: &[String]) -> Result<(), String> {
    let word = if stop { "stopped" } else { "started" };
    if breakerbox_install::is_elevated() || names.iter().all(|name| name == DYNAMIC) {
        return act(stop, names).map_err(|err| format!("Couldn't be {word}: {err}."));
    }
    // A service's name has no spaces or quotes worth guarding against
    // here: whatever arrives is checked against the PC's own list.
    let arguments = format!("--lighting-services {} \"{}\"", if stop { "stop" } else { "start" }, names.join("|"));
    let code = std::env::current_exe().and_then(|exe| breakerbox_install::run_elevated(&exe, &arguments)).map_err(|err| format!("Windows didn't allow this: {err}."))?;
    if code == 0 { Ok(()) } else { Err(format!("Couldn't be {word}.")) }
}

/// What is kept about these services (other-lights.json).
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// Whether the ones the user stopped are stopped again each time
    /// Breakerbox starts.
    #[serde(default)]
    pub keep_stopped: bool,
    /// The ones the user stopped here, by Windows' name for each.
    #[serde(default)]
    pub stopped: Vec<String>,
}

impl Kept {
    pub fn load(dir: &Path) -> Kept {
        std::fs::read_to_string(dir.join("other-lights.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Written beside the old file, then swapped in.
    pub fn save(&self, dir: &Path) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let part = dir.join("other-lights.json.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join("other-lights.json"));
        }
    }

    /// Notes that the user stopped these, or started them again.
    pub fn note(&mut self, stop: bool, names: &[String]) {
        self.stopped.retain(|name| !names.contains(name));
        if stop {
            self.stopped.extend(names.iter().cloned());
        }
    }
}

/// At start: with the user's standing yes and Windows' permission, the
/// services the user stopped here before are stopped again where they
/// are running. Without permission nothing happens (the page still
/// shows them, with a button).
pub fn at_start(dir: &Path) {
    let kept = Kept::load(dir);
    if !kept.keep_stopped || !breakerbox_install::is_elevated() {
        return;
    }
    let running: Vec<String> = look().into_iter().filter(|other| other.running && kept.stopped.contains(&other.name)).map(|other| other.name).collect();
    if !running.is_empty() {
        let _ = act(true, &running);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(name: &str, title: &str, program: &str, running: bool) -> Service {
        Service { name: name.into(), title: title.into(), program: program.into(), running }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads this PC's Dynamic Lighting switch, changing nothing"]
    fn dynamic_lighting_on_this_pc() {
        let key = dynamic_key();
        println!("DYNAMIC {:?} value {:?}", dynamic(), key.number(DYNAMIC_ON));
        for device in crate::guard::keys_in(&format!(r"{}\Devices", key.path)) {
            let one = breakerbox_install::Key { path: format!(r"{}\Devices\{device}", key.path), ..key.clone() };
            println!("DYNAMIC device {device}: {:?}", one.number(DYNAMIC_ON));
        }
    }

    fn this_pc() -> Vec<Service> {
        vec![
            service("LightingService", "LightingService", "lightingservice", true),
            service("asComSvc", "ASUS Com Service", "atkexcomsvc", true),
            service("Audiosrv", "Windows Audio", "svchost", true),
            service("Mystic_Light_Service", "Mystic_Light_Service", "mystic_light_service", false),
            service("iCUEUpdateService", "Corsair iCUE Update Service", "icueupdateservice", true),
        ]
    }

    #[test]
    fn only_makers_lighting_services_are_listed() {
        let found = among(&this_pc());
        assert_eq!(found.iter().map(|other| (other.name.as_str(), other.maker, other.running)).collect::<Vec<_>>(), [("LightingService", "ASUS and others", true), ("Mystic_Light_Service", "MSI", false)]);
    }

    #[test]
    fn nothing_but_a_lighting_service_can_be_stopped_or_started_whatever_is_asked() {
        let asked = ["Audiosrv".to_string(), "LightingService".to_string(), "asComSvc".to_string(), "NotThere".to_string()];
        assert_eq!(allowed(&this_pc(), &asked), ["LightingService"]);
        assert!(allowed(&this_pc(), &[]).is_empty());
    }

    #[test]
    fn the_choice_to_keep_them_stopped_is_there_again_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-other-lights-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Kept::load(&dir), Kept::default());
        let mut kept = Kept { keep_stopped: true, stopped: Vec::new() };
        kept.note(true, &["LightingService".to_string(), "CorsairService".to_string()]);
        kept.note(true, &["LightingService".to_string()]);
        // Started again by the user: no longer one to stop at start.
        kept.note(false, &["CorsairService".to_string()]);
        assert_eq!(kept.stopped, ["LightingService"]);
        kept.save(&dir);
        assert_eq!(Kept::load(&dir), kept);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
