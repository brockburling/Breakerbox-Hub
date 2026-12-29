//! Puts Breakerbox and its uninstaller inside Setup, and gives Setup its
//! icon and details.
//!
//! The two programs are named by `BREAKERBOX_SETUP_APP` and
//! `BREAKERBOX_SETUP_UNINSTALL` (`package.cmd` builds them first and sets
//! both). `BREAKERBOX_SETUP_PAWNIO` and `BREAKERBOX_SETUP_USBIP` name
//! PawnIO's and usbip-win2's own installers, kept unchanged in
//! `third_party`, to carry along with them. Built
//! without them, as the tests and the code check do, Setup has nothing
//! inside and says so if asked to install.

use std::path::{Path, PathBuf};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;

/// Puts Microsoft's C++ runtime (VCRUNTIME140.dll) inside instead of
/// asking for it: a new Windows doesn't have it, and nothing would start
/// there. The rest of the C library is part of Windows 10 and 11.
fn carry_the_runtime(what: &str) {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") || std::env::var("CARGO_CFG_TARGET_FEATURE").is_ok_and(|has| has.split(',').any(|has| has == "crt-static")) {
        return;
    }
    for argument in ["/NODEFAULTLIB:msvcrt.lib", "/NODEFAULTLIB:vcruntime.lib", "/NODEFAULTLIB:libucrt.lib", "/DEFAULTLIB:libcmt.lib", "/DEFAULTLIB:libvcruntime.lib", "/DEFAULTLIB:ucrt.lib"] {
        println!("cargo:rustc-link-arg-{what}={argument}");
    }
}

fn main() {
    carry_the_runtime("bins");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    for (variable, name) in [("BREAKERBOX_SETUP_APP", "app.bin"), ("BREAKERBOX_SETUP_UNINSTALL", "uninstall.bin"), ("BREAKERBOX_SETUP_PAWNIO", "pawnio.bin"), ("BREAKERBOX_SETUP_USBIP", "usbip.bin")] {
        println!("cargo:rerun-if-env-changed={variable}");
        let inside = match std::env::var_os(variable).filter(|file| !file.is_empty()) {
            Some(file) => {
                let file = Path::new(&file);
                println!("cargo:rerun-if-changed={}", file.display());
                std::fs::read(file).unwrap_or_else(|err| panic!("{variable} names {}, which can't be read: {err}", file.display()))
            }
            None => Vec::new(),
        };
        std::fs::write(out.join(name), inside).expect("the build folder can be written to");
    }
    // It is run from the Downloads or the temp folder, often with Windows'
    // permission: Windows' own libraries are to come from Windows' own
    // folder, never from a file of the same name lying beside it.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut details = winresource::WindowsResource::new();
        details
            .set_icon("../../assets/icon.ico")
            .set("FileDescription", "Breakerbox Setup")
            .set("ProductName", "Breakerbox")
            .set_manifest(MANIFEST);
        if let Err(err) = details.compile() {
            println!("cargo:warning=Setup was built without its icon and details: {err}");
        }
    }
}
