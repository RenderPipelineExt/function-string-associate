use std::{env, path::PathBuf};

fn main() {
    const SOURCES: [&str; 2] = ["cpp/ffi.cpp", "cpp/plugin.cpp"];

    println!("cargo::rerun-if-env-changed=IDASDK");

    for source in SOURCES {
        println!("cargo::rerun-if-changed={source}");
    }

    let sdk = PathBuf::from(
        env::var_os("IDASDK")
            .expect("IDASDK must point at the IDA SDK directory that contains include/"),
    );
    let include = sdk.join("include");
    let include = include.to_str().expect("IDASDK must be valid UTF-8");

    let target_os = env::var("CARGO_CFG_TARGET_OS").expect("cargo sets CARGO_CFG_TARGET_OS");
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").expect("cargo sets CARGO_CFG_TARGET_ARCH");

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .define("__EA64__", "1")
        .files(SOURCES);

    let library_dir = match (target_os.as_str(), target_arch.as_str()) {
        ("linux", "x86_64") => {
            build
                .define("__LINUX__", None)
                .define("__UNIX__", None)
                .flag("-isystem")
                .flag(include)
                .flag("-fno-strict-aliasing")
                .flag("-fvisibility=hidden");
            "x64_linux_64"
        }
        ("macos", arch @ ("x86_64" | "aarch64")) => {
            build
                .define("__MAC__", None)
                .define("__UNIX__", None)
                .flag("-isystem")
                .flag(include)
                .flag("-fno-strict-aliasing")
                .flag("-fvisibility=hidden");

            if arch == "x86_64" {
                "x64_mac_64"
            } else {
                "arm64_mac_64"
            }
        }
        ("windows", "x86_64") => {
            build
                .define("__NT__", None)
                .flag(format!("/external:I{include}"))
                .flag("/external:W0")
                .flag("/EHs")
                .flag("/EHc-")
                .flag("/utf-8");
            "x64_win_64"
        }
        (os, arch) => panic!("unsupported target for the IDA plugin: {arch}-{os}"),
    };

    build.compile("ida_ffi");

    println!(
        "cargo::rustc-link-search=native={}",
        sdk.join("lib").join(library_dir).display()
    );
    println!("cargo::rustc-link-lib=dylib=ida");
}
