//! iCUE's background services on this PC.
//!
//! `ignored icues_services_on_this_pc` lists the ones that can still
//! reach Corsair's devices with iCUE closed, and whether each is running.
//! It only looks: nothing is stopped or started.
#![cfg(windows)]

use breakerbox_devices::services::{ICUE_HOLDING, find};

#[test]
#[ignore]
fn icues_services_on_this_pc() {
    let found = find(&ICUE_HOLDING).expect("Windows' list of services should be readable");
    for service in &found {
        println!("SERVICE \"{}\" ({}), program {}: {}", service.title, service.name, service.program, if service.running { "running" } else { "stopped" });
    }
    assert!(!found.is_empty(), "iCUE is installed here, so at least one of its services should be listed");
}

/// Only looks: the makers' lighting services found on this PC, and (to
/// check nothing is missed or wrongly caught) every service whose name
/// or program mentions a maker.
#[test]
#[ignore]
fn lighting_services_on_this_pc() {
    use breakerbox_devices::services::{all, lighting_maker};
    let every = all().expect("Windows' list of services should be readable");
    println!("SERVICES {}", every.len());
    for service in &every {
        let maker = lighting_maker(&service.name, &service.title, &service.program);
        let mentions = ["asus", "rog", "aura", "armoury", "light", "rgb", "msi", "gigabyte", "razer", "corsair", "logi", "elgato", "nzxt", "steel"];
        let told = format!("{} {} {}", service.name, service.title, service.program).to_lowercase();
        if maker.is_some() || mentions.iter().any(|word| told.contains(word)) {
            println!("LIGHTING {maker:?}: \"{}\" ({}), program {}: {}", service.title, service.name, service.program, if service.running { "running" } else { "stopped" });
        }
    }
}
