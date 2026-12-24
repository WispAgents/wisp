//! What macOS asks for before a program may hear: said in the program itself, for one run outside its bundle (whose own
//! `Info.plist` counts there).

fn main() {
    println!("cargo:rerun-if-changed=assets/mic.plist");
    // where it runs: a desktop has its own wisp to start, a phone and a page don't
    println!("cargo::rustc-check-cfg=cfg(desk, phone)");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("ios" | "android") => println!("cargo::rustc-cfg=phone"),
        Ok("unknown") => {}
        _ => println!("cargo::rustc-cfg=desk"),
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        println!("cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{dir}/assets/mic.plist");
    }
}
