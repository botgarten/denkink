//! Whether our shaders are ones that a phone can use. On the Mac they become something else, so only this tells before
//! somebody holds a phone.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// Which files make one shader, as the renderer puts them together.
const SHADERS: [&[&str]; 8] = [
    &["wipe"],
    &["fade"],
    &["images"],
    &["capsule", "taper"],
    &["capsule", "taper", "theme", "lod", "lod_taper"],
    &["theme", "tiles"],
    &["theme", "areas"],
    &["theme", "warp"],
];

#[test]
fn all_shaders_become_ones_for_vulkan() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/backend-capsule/src");
    let files = std::fs::read_dir(&folder)
        .unwrap()
        .map(|f| f.unwrap().path());
    let files = files.filter(|p| p.extension().is_some_and(|e| e == "wgsl"));
    let there: BTreeSet<_> = files
        .map(|p| p.file_stem().unwrap().to_str().unwrap().to_string())
        .collect();
    let known: BTreeSet<_> = SHADERS
        .iter()
        .flat_map(|s| s.iter().map(ToString::to_string))
        .collect();
    assert_eq!(there, known, "a shader is not checked here");
    let sdk = std::env::var("ANDROID_HOME")
        .unwrap_or("/opt/homebrew/share/android-commandlinetools".into());
    let ndk = std::fs::read_dir(Path::new(&sdk).join("ndk"))
        .ok()
        .and_then(|mut d| d.next()?.ok());
    let checker = ndk.and_then(|n| {
        let hosts = std::fs::read_dir(n.path().join("shader-tools")).ok()?;
        hosts
            .flatten()
            .map(|h| h.path().join("spirv-val"))
            .find(|p| p.exists())
    });
    for s in SHADERS {
        let read = |f: &&str| std::fs::read_to_string(folder.join(format!("{f}.wgsl"))).unwrap();
        let source: String = s.iter().map(read).collect();
        let words = rune_wgsl::compile_to_spv(&source, &Default::default());
        let words = words.unwrap_or_else(|e| panic!("{s:?}: {e}"));
        // The program that comes with the tools for Android looks closer.
        let Some(checker) = &checker else { continue };
        let file =
            std::env::temp_dir().join(format!("denkink-{}-{}.spv", std::process::id(), s.concat()));
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        std::fs::write(&file, bytes).unwrap();
        let out = Command::new(checker)
            .args(["--target-env", "vulkan1.1"])
            .arg(&file)
            .output()
            .unwrap();
        std::fs::remove_file(&file).ok();
        assert!(
            out.status.success(),
            "{s:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
