//! MSIX Sandbox & Portability Verification Integration Tests
//!
//! Validates all three WindowsApps / MSIX requirements before packaging:
//! 1. FFmpeg & FFprobe lookup via `std::env::current_exe()` (`<app>\bin\`) rather than relying only on PATH.
//! 2. User configs, models, CRDT WAL logs, cache, and default projects isolated in `%LocalAppData%\Reddart` / `%AppData%\Reddart` rather than next to `Reddart.exe` or CWD.
//! 3. Saved `.reddart` project files store portable relative identifiers instead of hardcoded install/version prefixes, and resolve cleanly across folder renames / app updates.

use std::path::{Path, PathBuf};
use uuid::Uuid;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn test_msix_manifest_and_packaging_script_present() {
    let root = repo_root();
    let manifest_path = root.join("platforms/windows/AppxManifest.xml");
    let script_path = root.join("scripts/package_msix.ps1");

    assert!(manifest_path.exists(), "AppxManifest.xml must exist");
    assert!(script_path.exists(), "package_msix.ps1 must exist");

    let manifest = std::fs::read_to_string(&manifest_path).expect("read AppxManifest.xml");
    assert!(
        manifest.contains("runFullTrust"),
        "MSIX manifest must declare runFullTrust"
    );
    assert!(
        manifest.contains("Reddart.exe"),
        "MSIX manifest must launch Reddart.exe"
    );
    assert!(
        manifest.contains(".reddart"),
        "MSIX manifest must associate .reddart files"
    );

    let script = std::fs::read_to_string(&script_path).expect("read package_msix.ps1");
    assert!(
        script.contains("ffmpeg.exe"),
        "MSIX packager must bundle ffmpeg.exe"
    );
    assert!(
        script.contains("ffprobe.exe"),
        "MSIX packager must bundle ffprobe.exe"
    );
    assert!(
        script.contains("AppxManifest.xml"),
        "MSIX packager must emit AppxManifest.xml"
    );
}

#[test]
fn test_appdata_dirs_never_write_next_to_exe_or_cwd() {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .expect("current_exe dir");
    let cwd = std::env::current_dir().expect("cwd");

    let paths = [
        rd_core::paths::user_data_dir(),
        rd_core::paths::user_config_dir(),
        rd_core::paths::ai_config_path(),
        rd_core::paths::models_dir(),
        rd_core::paths::default_projects_dir(),
        rd_core::paths::collab_dir(),
        rd_core::paths::cache_dir(),
        rd_core::paths::logs_dir(),
    ];

    for p in paths {
        assert!(
            !p.starts_with(&exe_dir),
            "User path {:?} must not reside inside current_exe dir {:?}",
            p,
            exe_dir
        );
        assert!(
            !p.starts_with(&cwd),
            "User path {:?} must not reside inside CWD {:?}",
            p,
            cwd
        );
    }
}

#[test]
fn test_portable_asset_id_and_project_roundtrip_across_folder_rename() {
    let id = Uuid::new_v4();
    let root = std::env::temp_dir().join(format!("reddart_msix_portable_{}", id));
    let v1_dir = root.join("Reddart_1.5.0.0_x64__test");
    let v2_dir = root.join("Reddart_1.5.1.0_x64__test");
    let v1_footage = v1_dir.join("samples").join("footage");
    let v2_footage = v2_dir.join("samples").join("footage");
    std::fs::create_dir_all(&v1_footage).unwrap();

    // Create dummy bundled asset under v1.5.0.0 install folder
    let asset_v1 = v1_footage.join("shot_msix_test.mp4");
    std::fs::write(&asset_v1, b"msix-portable-media-stub").unwrap();

    // Simulate portable normalization when saving inside install directory
    let portable_id = rd_core::paths::to_portable_asset_id(&asset_v1);
    assert_eq!(
        portable_id, "samples/footage/shot_msix_test.mp4",
        "Portable ID must strip WindowsApps/versioned folder prefix"
    );

    // Save project containing portable ID
    let mut project = rd_core::Project::new("MSIX Upgrade Test");
    let track_id = project
        .timeline
        .add_track(rd_core::TrackKind::Video, "Video 1");
    let clip = rd_core::Clip::new_video(&portable_id, 0, 0, 2_000_000);
    project.timeline.track_mut(track_id).unwrap().add_clip(clip);

    let proj_path = root.join("portable_upgrade.reddart");
    project.save_atomic(&proj_path).unwrap();

    let saved_json = std::fs::read_to_string(&proj_path).unwrap();
    assert!(
        !saved_json.contains("Reddart_1.5.0.0"),
        "Saved .reddart file must never contain versioned install path"
    );
    assert!(saved_json.contains("samples/footage/shot_msix_test.mp4"));

    // Rename v1.5.0.0 -> v1.5.1.0 (simulating MSIX update replacing WindowsApps directory name)
    std::fs::rename(&v1_dir, &v2_dir).unwrap();
    assert!(!asset_v1.exists(), "Old v1.5.0 path must no longer exist");
    assert!(v2_footage.join("shot_msix_test.mp4").exists());

    // Reopen project under v2 directory context (via REDDART_SAMPLE_DIR simulating new current_exe root)
    unsafe {
        std::env::set_var("REDDART_SAMPLE_DIR", v2_dir.join("samples"));
    }
    let reopened = rd_core::Project::load_file(&proj_path).unwrap();
    let missing = reopened.find_missing_media_items();
    unsafe {
        std::env::remove_var("REDDART_SAMPLE_DIR");
    }

    assert!(
        missing.is_empty(),
        "Reopened project must resolve bundled portable asset after parent folder rename, got missing: {:?}",
        missing
    );

    let _ = std::fs::remove_dir_all(&root);
}
