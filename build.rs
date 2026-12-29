use std::{env, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=frontend/dist");
    tauri_build::build();
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        println!("cargo:rerun-if-changed=src/drag.cpp");
        cc::Build::new()
            .cpp(true)
            .flag("/std:c++17")
            .flag("/EHsc")
            .file("src/drag.cpp")
            .compile("drag");
        for lib in ["ole32", "oleaut32", "shell32", "uuid", "user32", "shlwapi"] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "macos" {
        return;
    }
    println!("cargo:rerun-if-changed=src/capture.m");
    let out = env::var("OUT_DIR").unwrap();
    let arch = if env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64" {
        "arm64"
    } else {
        "x86_64"
    };
    println!("cargo:rerun-if-changed=src/drag.m");
    for name in ["capture", "drag"] {
        let obj = format!("{out}/{name}.o");
        assert!(Command::new("xcrun")
            .args([
                "clang",
                "-arch",
                arch,
                "-mmacosx-version-min=13.0",
                "-fobjc-arc",
                "-O2",
                "-c",
                &format!("src/{name}.m"),
                "-o",
                &obj
            ])
            .status()
            .unwrap()
            .success());
    }
    assert!(Command::new("ar")
        .args([
            "rcs",
            &format!("{out}/libcapture.a"),
            &format!("{out}/capture.o"),
            &format!("{out}/drag.o")
        ])
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=static=capture");
    for f in [
        "ScreenCaptureKit",
        "CoreImage",
        "CoreMedia",
        "VideoToolbox",
        "CoreGraphics",
        "ImageIO",
        "Foundation",
        "AppKit",
        "UniformTypeIdentifiers",
        "ApplicationServices",
    ] {
        println!("cargo:rustc-link-lib=framework={f}")
    }
}
