//! Compiles the one-shot loopback module to ARM relocatable objects, one per operation.
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let src = "kmod/hdmi_loopback.c";
    println!("cargo:rerun-if-changed={src}");
    let clang = env::var("TF_CLANG").unwrap_or_else(|_| "clang".into());
    for (op, name) in [(0u8, "probe"), (1, "enable"), (2, "disable"), (3, "forget")] {
        let ko = out.join(format!("hdmi_loopback_{name}.ko"));
        let status = Command::new(&clang)
            .args([
                "--target=armv7-none-eabi",
                "-marm",
                "-mfloat-abi=soft",
                "-ffreestanding",
                "-fno-pic",
                "-fno-stack-protector",
                "-fno-builtin",
                "-fno-asynchronous-unwind-tables",
                "-fno-unwind-tables",
                "-Os",
                &format!("-DTF_OP={op}"),
                "-c",
                src,
                "-o",
            ])
            .arg(&ko)
            .status()
            .unwrap_or_else(|e| panic!("cannot run {clang}: {e}"));
        assert!(status.success(), "clang failed to build the {name} module");
    }
}
