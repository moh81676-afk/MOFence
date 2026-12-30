// Embeds the application icon. Only the GNU toolchain is wired up; MSVC builds skip it.
fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../../assets/mofence.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") { return; }
    let out = format!("{}/icon.o", std::env::var("OUT_DIR").unwrap());
    let ok = std::process::Command::new("x86_64-w64-mingw32-windres")
        .args(["app.rc", &out]).status().is_ok_and(|s| s.success());
    if ok { println!("cargo:rustc-link-arg-bins={out}"); }
}
