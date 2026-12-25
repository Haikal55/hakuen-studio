use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("assets/app.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());

    if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }

    if !ico_path.exists() {
        println!("cargo:warning=Ikon tidak ditemukan: {}", ico_path.display());
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("app.rc");
    let res_obj = out_dir.join("app_res.o");

    let ico_abs = fs::canonicalize(&ico_path).unwrap_or(ico_path);
    let ico_str = ico_abs.display().to_string();
    let ico_clean = ico_str
        .strip_prefix(r"\\?\")
        .unwrap_or(&ico_str)
        .replace('\\', "/");

    let rc_content = format!("1 ICON \"{}\"\n", ico_clean);
    fs::write(&rc_path, rc_content).expect("Gagal menulis app.rc");

    let windres = if cfg!(unix) {
        "x86_64-w64-mingw32-windres"
    } else {
        "windres"
    };

    let mut cmd = Command::new(windres);
    if cfg!(unix) {
        cmd.arg("--target=pe-x86-64");
    }
    let status = cmd
        .args([
            rc_path.to_str().unwrap(),
            "-O",
            "coff",
            "-o",
            res_obj.to_str().unwrap(),
        ])
        .status()
        .expect("Gagal menjalankan windres");

    assert!(status.success(), "windres gagal mengompilasi ikon");
    println!("cargo:rustc-link-arg-bins={}", res_obj.display());
}
