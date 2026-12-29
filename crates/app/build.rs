//! Puts the icon and the program's details into Breakerbox.exe, so Windows
//! (Task Manager, the taskbar, Explorer) shows the right name and picture.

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
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    // Breakerbox Camera's library goes inside the program for a release
    // (`package.cmd` builds it first and names it in
    // `BREAKERBOX_CAMERA_DLL`), so Setup is the only file there is to
    // hand on. Without the name nothing is put inside, and the program
    // uses the library beside it, as a development build does.
    println!("cargo:rerun-if-env-changed=BREAKERBOX_CAMERA_DLL");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let inside = match std::env::var_os("BREAKERBOX_CAMERA_DLL").filter(|file| !file.is_empty()) {
        Some(file) => {
            let file = std::path::PathBuf::from(file);
            println!("cargo:rerun-if-changed={}", file.display());
            std::fs::read(&file).unwrap_or_else(|err| panic!("BREAKERBOX_CAMERA_DLL names {}, which can't be read: {err}", file.display()))
        }
        None => Vec::new(),
    };
    std::fs::write(out.join("camera.bin"), inside).expect("the build folder can be written to");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut details = winresource::WindowsResource::new();
    details.set_icon("../../assets/icon.ico");
    details.set("FileDescription", "Breakerbox Hub");
    details.set("ProductName", "Breakerbox Hub");
    details.set("InternalName", "Breakerbox Hub");
    details.set("OriginalFilename", "Breakerbox Hub.exe");
    if let Err(err) = details.compile() {
        // The program still works without them; say so and carry on.
        println!("cargo:warning=Breakerbox.exe was built without its icon and details: {err}");
    }
}
