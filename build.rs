#[path = "src/icon.rs"]
mod icon;

use std::{collections::BTreeMap, fs, path::Path};

fn catalog(path: &Path) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    for line in fs::read_to_string(path).unwrap().lines() {
        let (key, value) = line.split_once('=').expect("Expected key=value");
        assert!(key.bytes().all(|c| c.is_ascii_lowercase() || c == b'_'));
        assert!(
            !value.trim().is_empty() && !value.contains('\0'),
            "{path:?} {key}"
        );
        assert_eq!(
            value.matches("{time}").count(),
            usize::from(key == "updated"),
            "{path:?} {key}"
        );
        assert!(
            entries.insert(key.into(), value.into()).is_none(),
            "Repeated {key} in {path:?}"
        );
    }
    entries
}

// Generate typed, embedded translations. Reject incomplete catalogs at build time.
fn translations() -> std::io::Result<()> {
    let dir = Path::new("src/locales");
    println!("cargo:rerun-if-changed=src/locales");
    let keys = catalog(&dir.join("en.txt"));
    let mut paths = Vec::new();
    for file in fs::read_dir(dir)? {
        let path = file?.path();
        if path.extension().is_some_and(|ext| ext == "txt") {
            paths.push(path);
        }
    }
    paths.sort_by_key(|path| {
        let tag = path.file_stem().unwrap();
        (tag != "en", tag.to_owned())
    });
    let mut source = String::from("pub struct Strings {pub tag: &'static str,\n");
    for k in keys.keys() {
        source.push_str(&format!("pub {k}: &'static str,\n"));
    }
    source.push_str("}\npub static ALL: &[Strings] = &[\n");
    for path in paths {
        let fields = catalog(&path);
        assert!(
            keys.keys().eq(fields.keys()),
            "Translation keys differ from en.txt in {path:?}"
        );
        let tag = path.file_stem().unwrap().to_str().unwrap();
        source.push_str(&format!("Strings {{ tag: {tag:?},\n"));
        for (k, v) in fields {
            source.push_str(&format!("{k}: {v:?},\n"));
        }
        source.push_str("},\n");
    }
    source.push_str("];\n");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("translations.rs"), source)
}

fn main() -> std::io::Result<()> {
    translations()?;
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let sizes = [16, 20, 24, 32, 48, 64, 128];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for size in sizes {
        let image = icon::dib(size, None);
        let offset = 6 + 16 * sizes.len() + images.len();
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((image.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        images.extend(image);
    }
    ico.extend(images);
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("charge.ico");
    std::fs::write(&path, ico)?;
    winresource::WindowsResource::new()
        .set_icon(&path.to_string_lossy())
        .set("ProductName", "ChargeTray")
        .set("FileDescription", "ChargeTray")
        .set("OriginalFilename", "ChargeTray.exe")
        .compile()
}
