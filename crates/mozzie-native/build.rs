fn main() {
    println!("cargo:rustc-link-lib=user32");
    assert_eq!(std::env::var("TARGET").unwrap(), "x86_64-pc-windows-msvc");
    for path in ["CMakeLists.txt", "src", "include"] {
        println!("cargo:rerun-if-changed={path}");
    }

    cxx_build::bridge("src/lib.rs")
        .include("include")
        .std("c++17")
        .flag("/EHsc")
        .compile("mozzie_bridge");

    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let dst = cmake::Config::new(".")
        .define("CXXBRIDGE_INCLUDE", out.join("cxxbridge/include"))
        .build();
    println!("cargo:rustc-link-search=native={}/lib", dst.display());
    println!("cargo:rustc-link-lib=static=mozzie_native_impl");
    for lib in [
        "shell32", "powrprof", "winmm", "dxgi", "advapi32", "ole32", "pdh", "psapi",
    ] {
        println!("cargo:rustc-link-lib={lib}");
    }
}
