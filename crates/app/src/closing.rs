//! Closing another maker's app when it has devices Breakerbox would
//! run: its programs are ended and the services it leaves running are
//! stopped, when the user presses the button for it. Only apps named
//! here can be closed; an anti-cheat program never is
//! (`breakerbox_devices::services::may_close`).

/// For an app as Breakerbox names the holder of a device: words its
/// programs' names hold, and words its services are known by (all
/// lower case). `None` for anything Breakerbox doesn't close.
pub fn words_of(holder: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match holder {
        // iCUE's ASUS plugin lights the graphics card through ASUS's
        // LightingService, which goes on running after iCUE is closed.
        "iCUE" | breakerbox_devices::ICUE_SERVICE => (&["icue", "corsair"], &["corsair", "icue", "lightingservice"]),
        "G HUB" => (&["lghub"], &["lghub"]),
        "Wave Link" => (&["wavelink"], &[]),
        "Camera Hub" => (&["camerahub", "camera hub"], &[]),
        "NZXT CAM" => (&["nzxt cam"], &["nzxt"]),
        "Stream Deck" => (&["streamdeck", "stream deck"], &[]),
        "OpenRGB" => (&["openrgb"], &["openrgb"]),
        "Razer Synapse" => (&["razer"], &["razer"]),
        "SteelSeries GG" => (&["steelseriesgg", "steelseriesengine"], &["steelseries"]),
        "HyperX NGENUITY" => (&["ngenuity"], &["ngenuity"]),
        "DS4Windows" => (&["ds4windows"], &[]),
        "SignalRGB" => (&["signalrgb"], &["signalrgb"]),
        _ => return None,
    })
}

/// Stops the app's running services, then ends its programs. Needs
/// Windows' permission for the services.
#[cfg(windows)]
pub fn act(holder: &str) -> std::io::Result<()> {
    use breakerbox_devices::services;
    let (programs, service_words) = words_of(holder).ok_or_else(|| std::io::Error::other("not an app Breakerbox closes"))?;
    // Services first: one left running can start the app again.
    let mut failed = None;
    for service in services::all()?.into_iter().filter(|service| service.running) {
        let known_by = [service.name.to_lowercase(), service.title.to_lowercase(), service.program.to_lowercase()];
        if service_words.iter().any(|word| known_by.iter().any(|text| services::may_close(text, &[word])))
            && let Err(why) = services::stop(&service.name, std::time::Duration::from_secs(20))
        {
            failed = Some(why);
        }
    }
    services::close_programs(programs)?;
    failed.map_or(Ok(()), Err)
}

#[cfg(not(windows))]
pub fn act(_: &str) -> std::io::Result<()> {
    Err(std::io::Error::other("only on Windows"))
}

/// The same, from a Breakerbox that may not have Windows' permission:
/// done here if it has, and otherwise by a second start of the program
/// that Windows asks the user about.
pub fn ask(holder: &str) -> Result<(), String> {
    if words_of(holder).is_none() {
        return Err(format!("Breakerbox doesn't know how to close {holder}."));
    }
    if breakerbox_install::is_elevated() {
        return act(holder).map_err(|err| format!("{holder} couldn't be closed: {err}."));
    }
    let code = std::env::current_exe().and_then(|exe| breakerbox_install::run_elevated(&exe, &format!("--close-vendor \"{holder}\""))).map_err(|err| format!("Windows didn't allow this: {err}."))?;
    if code == 0 { Ok(()) } else { Err(format!("{holder} couldn't be closed.")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_devices::services::may_close;

    #[test]
    fn only_apps_breakerbox_names_can_be_closed_and_never_an_anti_cheat() {
        for app in ["iCUE", breakerbox_devices::ICUE_SERVICE, "G HUB", "Wave Link", "Camera Hub", "OpenRGB", "SignalRGB", "Razer Synapse", "SteelSeries GG", "HyperX NGENUITY", "DS4Windows"] {
            assert!(words_of(app).is_some(), "{app}");
        }
        for other in ["vgc.exe", "Riot Vanguard", "explorer.exe", "", "BEService"] {
            assert!(words_of(other).is_none() && ask(other).is_err(), "{other}");
        }
        let (programs, _) = words_of("OpenRGB").expect("known");
        assert!(may_close("OpenRGB.exe", programs) && !may_close("explorer.exe", programs));
        // Whatever the words, Breakerbox itself and anti-cheat programs are left alone.
        assert!(!may_close("Breakerbox-Hub.exe", &["breakerbox", "hub"]) && !may_close("vgc.exe", &["vgc"]) && !may_close("EasyAntiCheat_EOS.exe", &["easy"]) && !may_close("BEService.exe", &["service"]));
        assert!(!may_close("anything.exe", &[""]), "an empty word matches nothing");
    }
}
