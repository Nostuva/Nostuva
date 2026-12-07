fn main() {
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .expect("Git is required to identify this build");
    assert!(commit.status.success(), "Cannot identify the build commit");
    println!(
        "cargo:rustc-env=NOSTUVA_GIT_COMMIT={}",
        String::from_utf8(commit.stdout).unwrap().trim()
    );
    for reference in ["HEAD", "logs/HEAD"] {
        let path = std::process::Command::new("git")
            .args(["rev-parse", "--git-path", reference])
            .output()
            .unwrap();
        println!(
            "cargo:rerun-if-changed={}",
            String::from_utf8(path.stdout).unwrap().trim()
        );
    }
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo::rustc-check-cfg=cfg(audio_capture)");
    println!("cargo::rustc-check-cfg=cfg(voice_recording)");

    // Mobile does not use the desktop cpal/Opus capture backend.
    // Android records through MediaRecorder; iOS uses the unavailable stub.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let android = target_os == "android";
    let ios = target_os == "ios";
    if target_os == "macos" {
        cc::Build::new()
            .file("src/links/macos/native.m")
            .file("src/links/macos/browser.m")
            .file("src/commands/native_picker_macos.m")
            .define("NOSTUVA_CAPTURE_PRODUCTION", None)
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("nostuva_link_capture");
        println!("cargo:rerun-if-changed=src/links/macos/native.h");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rustc-link-lib=framework=WebKit");
    }
    if target_os == "macos" || ios {
        cc::Build::new()
            .file("src/commands/share_apple.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("nostuva_share");
        if ios {
            println!("cargo:rustc-link-lib=framework=UIKit");
        }
    }
    let feature_enabled = std::env::var_os("CARGO_FEATURE_AUDIO_CAPTURE").is_some();
    if feature_enabled && !android && !ios {
        println!("cargo::rustc-cfg=audio_capture");
    }
    if (feature_enabled && !ios) || android {
        println!("cargo::rustc-cfg=voice_recording");
    }

    tauri_build::build()
}
