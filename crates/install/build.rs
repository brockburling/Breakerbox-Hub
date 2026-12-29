//! Gives the uninstaller Breakerbox's icon and its details, and says
//! outright that it starts without asking for Windows' permission (it asks
//! by itself when an install needs it).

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
    // It is run from the Downloads or the temp folder, often with Windows'
    // permission: Windows' own libraries are to come from Windows' own
    // folder, never from a file of the same name lying beside it.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut resources = winresource::WindowsResource::new();
        resources
            .set_icon("../../assets/icon.ico")
            .set("FileDescription", "Breakerbox Uninstall")
            .set("ProductName", "Breakerbox")
            .set_manifest(MANIFEST);
        if let Err(err) = resources.compile() {
            println!("cargo:warning=the uninstaller's icon and details couldn't be built in: {err}");
        }
    }
}
