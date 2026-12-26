//! With `swift`, for iOS, compile `swift/` — the panel in the keyboard's place
//! and the system's edit menu, the native half of the seam (`src/seam.rs`) —
//! into one static library and link it, with the Swift runtime the OS ships.
//! For any other target, nothing: those are UIKit's.
//!
//! On a Mac the compiler and the SDK are Xcode's, through `xcrun`. Anywhere
//! else they are the `swiftc` on PATH and the darwin Swift SDK `xtool sdk`
//! makes: `darwin.artifactbundle` under `~/.config/swiftpm/swift-sdks` (newer
//! SwiftPM) or `~/.swiftpm/swift-sdks`, or at `DARWIN_SDK_BUNDLE`.
//!
//! Diaryx's app compiles its StoreKit half the same way
//! (its own build script).

use std::path::{Path, PathBuf};
use std::process::Command;

fn xcrun(args: &[&str]) -> String {
    let out = Command::new("xcrun").args(args).output().expect("xcrun");
    assert!(
        out.status.success(),
        "xcrun {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// The oldest iOS a host runs on.
const MINIMUM: &str = "17.0";

fn main() {
    println!("cargo:rerun-if-changed=swift");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_SWIFT").is_none() {
        return;
    }
    let (sdk, triple) = match std::env::var("TARGET").unwrap().as_str() {
        "aarch64-apple-ios" => ("iphoneos", format!("arm64-apple-ios{MINIMUM}")),
        "aarch64-apple-ios-sim" => (
            "iphonesimulator",
            format!("arm64-apple-ios{MINIMUM}-simulator"),
        ),
        _ => return,
    };
    let (sdk_path, toolchain) = library("swift", "FlowerDocTools", sdk, &triple);

    // The Swift objects name the libraries they need (autolink); these are
    // where the linker finds them: the SDK's stubs for the runtime the OS
    // carries, and the toolchain's back-deployment shims.
    println!("cargo:rustc-link-search=native={sdk_path}/usr/lib/swift");
    println!(
        "cargo:rustc-link-search=native={}/lib/swift/{sdk}",
        toolchain.display()
    );
    // An `#available` check in the Swift calls `__isPlatformVersionAtLeast`,
    // which is clang's runtime's. rustc links with `-nodefaultlibs`, and for
    // iOS nothing else it links carries that function, so the binary for a
    // device would not link; the runtime is named here. Only what is still
    // undefined is taken from it. Not bundled into the rlib: the archive is a
    // universal one, which rustc cannot read, and only the final link needs it.
    let runtime = match sdk {
        "iphoneos" => "clang_rt.ios",
        _ => "clang_rt.iossim",
    };
    let resources = if cfg!(target_os = "macos") {
        PathBuf::from(xcrun(&["--sdk", sdk, "clang", "-print-resource-dir"]))
    } else {
        // The bundle's toolchain has the same runtime, under
        // `lib/clang/<version>`: the newest, if there are several.
        let clang = toolchain.join("lib/clang");
        let mut versions: Vec<PathBuf> = std::fs::read_dir(&clang)
            .unwrap_or_else(|e| panic!("{}: {e}", clang.display()))
            .flatten()
            .map(|e| e.path())
            .collect();
        versions.sort();
        versions
            .pop()
            .unwrap_or_else(|| panic!("no clang version in {}", clang.display()))
    };
    println!(
        "cargo:rustc-link-search=native={}/lib/darwin",
        resources.display()
    );
    println!("cargo:rustc-link-lib=static:-bundle={runtime}");
}

/// Compile the Swift in `dir` into one static library, `lib<module>.a`, for
/// `triple`, and link it; the SDK's path and the toolchain's, for the
/// runtime's libraries.
fn library(dir: &str, module: &str, sdk: &str, triple: &str) -> (String, PathBuf) {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let lib = out.join(format!("lib{module}.a"));
    let mut sources: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{dir}/: {e}"))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "swift"))
        .collect();
    sources.sort();
    // One module, compiled whole into one object: Rust names a symbol in it
    // (`flower_seam_link`), and that keeps all of it, the Objective-C class
    // Rust looks up by name included.
    let flags = [
        "-target",
        triple,
        "-parse-as-library",
        "-O",
        "-wmo",
        "-module-name",
        module,
    ];
    // The SDK, and the toolchain whose `lib/swift/<sdk>` holds the
    // back-deployment shims.
    let found = if cfg!(target_os = "macos") {
        let sdk_path = xcrun(&["--sdk", sdk, "--show-sdk-path"]);
        let status = Command::new("xcrun")
            .arg("swiftc")
            .args(flags)
            .args(["-sdk", &sdk_path, "-static", "-emit-library"])
            .args(&sources)
            .arg("-o")
            .arg(&lib)
            .status()
            .expect("swiftc");
        assert!(status.success(), "swiftc failed");
        let swiftc = PathBuf::from(xcrun(&["--find", "swiftc"]));
        let toolchain = swiftc.parent().unwrap().parent().unwrap().to_path_buf();
        (sdk_path, toolchain)
    } else {
        let darwin = Darwin::find(sdk);
        // `-static -emit-library` would archive with the host's libtool, which
        // on Linux is GNU's and knows no `-static`: an object, then llvm-ar.
        let object = out.join(format!("{module}.o"));
        // Beside OUT_DIR, not in `~/.cache`, which a sandboxed build cannot
        // write, and not in it, so that it is not kept as output.
        let modules = out
            .parent()
            .expect("OUT_DIR's parent")
            .join(format!("swift-modules-{module}"));
        let status = Command::new(&darwin.swiftc)
            .args(flags)
            .arg("-module-cache-path")
            .arg(&modules)
            .arg("-sdk")
            .arg(&darwin.sdk)
            .arg("-resource-dir")
            .arg(darwin.toolchain.join("lib/swift"))
            .args(["-Xfrontend", "-enable-cross-import-overlays", "-c"])
            .args(&sources)
            .arg("-o")
            .arg(&object)
            .status()
            .expect("swiftc");
        assert!(status.success(), "swiftc failed");
        let _ = std::fs::remove_dir_all(&modules);
        let _ = std::fs::remove_file(&lib);
        let status = Command::new(darwin.llvm_ar)
            .arg("rcs")
            .arg(&lib)
            .arg(&object)
            .status()
            .expect("llvm-ar");
        assert!(status.success(), "llvm-ar failed");
        println!("cargo:rerun-if-env-changed=DARWIN_SDK_BUNDLE");
        (darwin.sdk.display().to_string(), darwin.toolchain)
    };
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static={module}");
    found
}

/// Off a Mac: the `swiftc` on PATH, and the SDK and Apple toolchain from the
/// darwin Swift SDK bundle.
struct Darwin {
    swiftc: PathBuf,
    /// Beside the real `swiftc`, which is a link to `swift-driver`.
    llvm_ar: PathBuf,
    sdk: PathBuf,
    /// The bundle's `XcodeDefault.xctoolchain/usr`.
    toolchain: PathBuf,
}

impl Darwin {
    fn find(sdk: &str) -> Self {
        let bundle = std::env::var_os("DARWIN_SDK_BUNDLE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let home = PathBuf::from(std::env::var_os("HOME").expect("HOME"));
                let newer = home.join(".config/swiftpm/swift-sdks/darwin.artifactbundle");
                if newer.is_dir() {
                    newer
                } else {
                    home.join(".swiftpm/swift-sdks/darwin.artifactbundle")
                }
            });
        assert!(
            bundle.is_dir(),
            "no darwin Swift SDK at {} (`xtool sdk install`, or set DARWIN_SDK_BUNDLE)",
            bundle.display()
        );
        let platform = match sdk {
            "iphoneos" => "iPhoneOS",
            _ => "iPhoneSimulator",
        };
        let swiftc = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|dir| dir.join("swiftc"))
            .find(|p| p.is_file())
            .expect("no swiftc on PATH");
        // Run by its own name, not the link's target: the driver takes what
        // it is from the name it is run by.
        let llvm_ar = std::fs::canonicalize(&swiftc)
            .expect("swiftc")
            .with_file_name("llvm-ar");
        Self {
            swiftc,
            llvm_ar,
            sdk: versioned_sdk(
                &bundle.join(format!(
                    "Developer/Platforms/{platform}.platform/Developer/SDKs"
                )),
                platform,
            ),
            toolchain: bundle.join("Developer/Toolchains/XcodeDefault.xctoolchain/usr"),
        }
    }
}

/// The SDK in `dir` by its versioned name (`iPhoneOS27.1.sdk`, not the
/// `iPhoneOS.sdk` link beside it), the newest if there are several: the name
/// is what clang reads the SDK's version from.
fn versioned_sdk(dir: &Path, platform: &str) -> PathBuf {
    let mut sdks: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.starts_with(platform) && n.ends_with(".sdk") && n != format!("{platform}.sdk")
            })
        })
        .collect();
    sdks.sort();
    sdks.pop()
        .unwrap_or_else(|| panic!("no {platform}<version>.sdk in {}", dir.display()))
}
