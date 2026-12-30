use std::process::Command;

// Embed the official MO Fence icon into Windows builds.
fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../../assets/mofence.ico");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=WINDRES");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let out_dir = std::env::var("OUT_DIR").unwrap_or_default();

    let (tool, args, output) = if target_env == "msvc" {
        let output = format!("{out_dir}/mo_fence_icon.res");
        let tool = std::env::var("RC").unwrap_or_else(|_| "rc.exe".to_owned());
        let args = vec![
            "/nologo".to_owned(),
            "/fo".to_owned(),
            output.clone(),
            "app.rc".to_owned(),
        ];
        (tool, args, output)
    } else if target_env == "gnu" {
        let output = format!("{out_dir}/mo_fence_icon.o");
        let tool = std::env::var("WINDRES")
            .unwrap_or_else(|_| "x86_64-w64-mingw32-windres".to_owned());
        let args = vec!["app.rc".to_owned(), output.clone()];
        (tool, args, output)
    } else {
        println!("cargo:warning=MO Fence icon embedding is not configured for this Windows toolchain.");
        return;
    };

    match Command::new(&tool).args(&args).status() {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg-bins={output}");
        }
        Ok(status) => {
            println!("cargo:warning=Resource compiler {tool} exited with status {status}; the executable may not contain its custom icon.");
        }
        Err(error) => {
            println!("cargo:warning=Could not run resource compiler {tool}: {error}. Install the Windows SDK or MinGW resource tools.");
        }
    }
}
