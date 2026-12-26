use std::{env, fmt::Write, fs, path::Path};

/// Opisy wydań i zmian, które na wydanie dopiero czekają. Program ma je w sobie, więc „Co nowego” działa bez sieci.
fn notes() {
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let mut list = String::from("&[\n");
    for (folder, released) in [("docs/releases", true), ("changelog.d", false)] {
        println!("cargo:rerun-if-changed={folder}");
        let files = fs::read_dir(Path::new(&root).join(folder)).into_iter().flatten().flatten().map(|file| file.path());
        let mut files: Vec<_> = files.filter(|path| path.extension().is_some_and(|end| end == "md") && !path.ends_with("README.md")).collect();
        files.sort();
        for path in files {
            println!("cargo:rerun-if-changed={}", path.display());
            let version = if released { path.file_stem().unwrap().to_string_lossy() } else { "".into() };
            writeln!(list, "({version:?}, include_str!({path:?})),").unwrap();
        }
    }
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("notes.rs"), list + "]").unwrap();
}

fn main() {
    notes();
    // Biblioteki Windows tylko z folderu systemu. Plik podłożony obok programu dostałby prawa administratora,
    // gdy człowiek zgodzi się na instalację usługi wentylatorów.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    tauri_build::build()
}
