use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    println!("cargo::rerun-if-changed=port");
    println!("cargo::rerun-if-changed=crates/pengvin-mod/include/pengvin_mod.h");
    for var in ["CXX", "CXXFLAGS"] {
        println!("cargo::rerun-if-env-changed={var}");
    }

    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .opt_level(2)
        .debug(false)
        .cargo_metadata(false)
        .include("crates/pengvin-mod/include")
        .include("port")
        .flag("-g1")
        .flag("-fno-omit-frame-pointer")
        .flag("-fno-gnu-unique")
        .flag("-fvisibility=hidden")
        .flag("-maccumulate-outgoing-args")
        .flag("-Wall")
        .flag("-Wextra")
        .flag("-Wno-unused-parameter")
        .flag("-Wno-missing-field-initializers")
        .flag(format!("-ffile-prefix-map={}=.", root.display()))
        .file("port/cage_nights.cpp")
        .compile("cage_nights_cpp");

    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let archive = out.join("libcage_nights_cpp.a");
    for arg in [
        "-Wl,--whole-archive".to_owned(),
        archive.display().to_string(),
        "-Wl,--no-whole-archive".to_owned(),
        "-lstdc++".to_owned(),
        "-Wl,-z,defs".to_owned(),
    ] {
        println!("cargo::rustc-cdylib-link-arg={arg}");
    }
}
