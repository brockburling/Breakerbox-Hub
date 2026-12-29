//! How Breakerbox Camera's library is put together.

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
    println!("cargo:rerun-if-changed=build.rs");
    carry_the_runtime("cdylib");
    // The linker would like the library's two doors kept out of a kind of
    // file nobody makes here. Nothing to act on, so it isn't said.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-cdylib=/IGNORE:4104");
    }
}
