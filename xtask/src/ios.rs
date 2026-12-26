//! `cargo xtask ios` — build `Flower.app` for an iPhone or iPad from Linux,
//! with no Xcode, and install it.
//!
//! What builds it is `apple-dev` (nix-apple-dev): the Swift toolchain, whose
//! `swiftc` compiles the formatting panel and whose clang links the app, `actool` for the icon, and `zip`; with the darwin
//! Swift SDK that `xtool sdk` makes from an Xcode.xip, under
//! `~/.config/swiftpm/swift-sdks` or at `DARWIN_SDK_BUNDLE`. Run outside
//! `apple-dev`, the task runs its building half again inside it.
//!
//! What signs and installs it is `ipa-sideload`, over USB or the tailnet. It
//! wants a development certificate and a profile for `org.diaryx.flower` in
//! `~/.config/omarchy-apple-dev/development`, and says how to have the
//! profile made where there is none.
//!
//! The bundle is flat, as an iPhone's is: the binary, `ios/Info.plist` with
//! the version stamped in, the icon, and the sample with its pictures, where
//! `platform::resources` finds them.

use crate::isolation::builder;
use crate::mac::{APP, PACKAGE, version};
use crate::util::{cmd, require_tool, root, run};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

const TARGET: &str = "aarch64-apple-ios";
const BUNDLE_ID: &str = "org.diaryx.flower";
/// The oldest iOS it runs on: `ios/Info.plist`'s MinimumOSVersion, which a
/// test holds it to.
const MINIMUM: &str = "17.0";

#[derive(clap::Args)]
pub struct Args {
    /// Build the debug profile, not release.
    #[arg(long)]
    pub debug: bool,

    /// Build and bundle, unsigned, without installing.
    #[arg(long)]
    pub build_only: bool,

    /// The device to install on, by its UDID.
    #[arg(long, value_name = "UDID")]
    pub device: Option<String>,

    /// Install over the network: to an address, or `1` for the tailnet even
    /// with a device on USB.
    #[arg(long, value_name = "ADDRESS|1")]
    pub wireless: Option<String>,
}

pub fn run_task(args: Args) -> Result<()> {
    if !cfg!(target_os = "linux") {
        bail!("`cargo xtask ios` builds from Linux; there is no Xcode project for a Mac yet");
    }
    let ipa = out(args.debug).join(format!("{APP}.ipa"));
    if on_path("swiftc") {
        bundle(args.debug, &ipa)?;
    } else {
        require_tool(
            "apple-dev",
            "it is nix-apple-dev's, with the Swift toolchain and actool",
        )?;
        let mut inside = cmd("apple-dev");
        inside
            .arg(std::env::current_exe()?)
            .args(["ios", "--build-only"]);
        if args.debug {
            inside.arg("--debug");
        }
        run(&mut inside)?;
    }
    if args.build_only {
        return Ok(());
    }
    require_tool("ipa-sideload", "it signs the app and installs it")?;
    let mut install = cmd("ipa-sideload");
    install.args(["--bundle-id", BUNDLE_ID, "--out"]);
    install.arg(ipa.with_file_name(format!("{APP}.signed.ipa")));
    if let Some(device) = &args.device {
        install.args(["--device", device]);
    }
    if let Some(address) = &args.wireless {
        install.args(["--wireless", address]);
    }
    run(install.arg(&ipa))
}

fn on_path(tool: &str) -> bool {
    require_tool(tool, "").is_ok()
}

/// Where cargo leaves the binary, and the task the bundle.
fn out(debug: bool) -> PathBuf {
    root()
        .join("target")
        .join(TARGET)
        .join(if debug { "debug" } else { "release" })
}

/// Build the binary and put `Flower.app` together around it, zipped as
/// `ipa`. Unsigned.
fn bundle(debug: bool, ipa: &Path) -> Result<()> {
    let sdk = sdk()?;
    let work = root().join("target/ios");
    std::fs::create_dir_all(&work)?;
    build(debug, &sdk, &work)?;

    let payload = work.join("Payload");
    if payload.exists() {
        std::fs::remove_dir_all(&payload)?;
    }
    let app = payload.join(format!("{APP}.app"));
    std::fs::create_dir_all(&app)?;
    std::fs::copy(out(debug).join(APP), app.join(APP)).context("the built binary")?;
    let sources = root().join("apps/flower/resources");
    std::fs::copy(sources.join("Sample.md"), app.join("Sample.md"))?;
    for entry in std::fs::read_dir(sources.join("Media"))? {
        let entry = entry?;
        std::fs::copy(entry.path(), app.join(entry.file_name()))?;
    }

    let partial = work.join("icon.plist");
    run(cmd("actool")
        .arg(sources.join("leaf.icon"))
        .arg("--compile")
        .arg(&app)
        .args(["--platform", "iphoneos"])
        .args(["--minimum-deployment-target", MINIMUM])
        .args(["--target-device", "iphone", "--target-device", "ipad"])
        .args(["--app-icon", "leaf", "--output-partial-info-plist"])
        .arg(&partial)
        .args(["--output-format", "human-readable-text"]))?;
    run(cmd("python3")
        .args(["-I", "-c", STAMP])
        .arg(root().join("apps/flower/ios/Info.plist"))
        .arg(&partial)
        .arg(app.join("Info.plist"))
        .arg(version()?))?;

    if ipa.exists() {
        std::fs::remove_file(ipa)?;
    }
    run(cmd("zip")
        .current_dir(&work)
        .args(["-qry"])
        .arg(ipa)
        .arg("Payload"))?;
    println!("✓ Built {}", ipa.display());
    Ok(())
}

/// The bundle's Info.plist: the app's, the icon's keys, and the version.
const STAMP: &str = "
import plistlib, sys
source, icon, out, version = sys.argv[1:]
info = plistlib.load(open(source, 'rb'))
for key, value in plistlib.load(open(icon, 'rb')).items():
    info.setdefault(key, value)
info['CFBundleShortVersionString'] = version
plistlib.dump(info, open(out, 'wb'))
";

/// The darwin Swift SDK `xtool sdk` makes.
struct Sdk {
    /// `iPhoneOS<version>.sdk`, by the name clang reads its version from.
    ios: PathBuf,
    /// Its linker, for Mach-O.
    lld: PathBuf,
    /// The Swift toolchain's clang and llvm-ar.
    bin: PathBuf,
}

fn sdk() -> Result<Sdk> {
    let bundle = match std::env::var_os("DARWIN_SDK_BUNDLE") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME").context("no HOME")?)
            .join(".config/swiftpm/swift-sdks/darwin.artifactbundle"),
    };
    let sdks = bundle.join("Developer/Platforms/iPhoneOS.platform/Developer/SDKs");
    let ios = std::fs::read_dir(&sdks)
        .with_context(|| format!("no darwin Swift SDK at {} (xtool sdk)", bundle.display()))?
        .flatten()
        .map(|e| e.path())
        .filter_map(|p| Some((numbered(p.file_name()?.to_str()?)?, p)))
        .max()
        .map(|(_, p)| p)
        .with_context(|| format!("no iPhoneOS SDK in {}", sdks.display()))?;
    let swiftc = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join("swiftc"))
        .find(|p| p.is_file())
        .context("no swiftc on PATH")?
        .canonicalize()?;
    Ok(Sdk {
        ios,
        lld: bundle.join("toolset/bin/orig/ld64.lld"),
        bin: swiftc.parent().context("swiftc's folder")?.to_path_buf(),
    })
}

/// The version in `iPhoneOS27.2.sdk`; `None` for the unversioned name.
fn numbered(name: &str) -> Option<Vec<u32>> {
    name.strip_prefix("iPhoneOS")?
        .strip_suffix(".sdk")?
        .split('.')
        .map(|n| n.parse().ok())
        .collect()
}

fn build(debug: bool, sdk: &Sdk, work: &Path) -> Result<()> {
    // Named ios-cc: rustc picks the linker's flavour from the name. Written
    // only when it changes, so that cargo's fingerprint of it holds.
    let linker = work.join("ios-cc");
    let script = format!(
        "#!/bin/sh\nexec '{}' -fuse-ld=lld --ld-path='{}' -isysroot '{}' \"$@\"\n",
        sdk.bin.join("clang").display(),
        sdk.lld.display(),
        sdk.ios.display(),
    );
    if std::fs::read_to_string(&linker).ok().as_deref() != Some(&script) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&linker, script)?;
        std::fs::set_permissions(&linker, std::fs::Permissions::from_mode(0o755))?;
    }
    let sysroot = format!("-isysroot {}", sdk.ios.display());
    let mut build = builder();
    build
        .args(["build", "-p", PACKAGE, "--target", TARGET])
        // The formatting panel, compiled by crates/flower-doc-tools' build.rs.
        .args(["--features", "swift"])
        .env("SDKROOT", &sdk.ios)
        .env("IPHONEOS_DEPLOYMENT_TARGET", MINIMUM)
        .env("CARGO_TARGET_AARCH64_APPLE_IOS_LINKER", &linker)
        .env("CFLAGS_aarch64_apple_ios", &sysroot)
        .env("CXXFLAGS_aarch64_apple_ios", &sysroot);
    if !debug {
        build.arg("--release");
    }
    // .cargo/config.toml forces a Mac's /usr/bin tools, which only --config
    // outranks.
    for (var, tool) in [("CC", "clang"), ("CXX", "clang++"), ("AR", "llvm-ar")] {
        build.arg("--config").arg(format!(
            "env.{var}_aarch64_apple_ios.value=\"{}\"",
            sdk.bin.join(tool).display()
        ));
    }
    run(&mut build)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_ios_is_the_bundles() {
        let plist = std::fs::read_to_string(root().join("apps/flower/ios/Info.plist")).unwrap();
        let (_, after) = plist.split_once("<key>MinimumOSVersion</key>").unwrap();
        assert!(
            after
                .trim_start()
                .starts_with(&format!("<string>{MINIMUM}</string>"))
        );
    }

    #[test]
    fn the_newest_sdk_is_by_number_and_the_unversioned_name_is_none() {
        assert_eq!(numbered("iPhoneOS.sdk"), None);
        assert!(numbered("iPhoneOS27.10.sdk") > numbered("iPhoneOS27.2.sdk"));
    }
}
