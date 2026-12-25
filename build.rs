fn main() {
    // Biblioteki Windows tylko z folderu systemu. Plik podłożony obok programu dostałby prawa administratora,
    // gdy człowiek zgodzi się na instalację usługi wentylatorów.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    tauri_build::build()
}
