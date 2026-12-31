//! `cargo xtask web` — build Flower for the browser (`apps/flower-web`)
//! into its `pkg/`: the workspace's `web` profile, fat LTO, through
//! `wasm-bindgen`, its custom sections stripped; the plugins it fetches
//! (`plugins/`), each a module of its own built the same way, into
//! `pkg/plugins/`; and the fonts it fetches, into `pkg/fonts/`.
//!
//! The plugins are not cut out of the one wasm by Dioxus's splitter, which is
//! not sound: code the page shares with the Mermaid renderer would move into
//! the renderer's module, and until that arrived a call to it would do nothing
//! rather than wait. A plugin shares nothing with the page
//! (`crates/flower-plugin`), so there is nothing for it to take.
//!
//! `wasm-bindgen` is installed into `target/tools` at the version the
//! workspace's lockfile names, the first time; nothing is put on `PATH`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::util::{cargo, cmd, root, run};

const APP: &str = "apps/flower-web";
/// The app's package, as `-p` names it.
const PACKAGE: &str = "flower-web";
/// The profile a page is served from: the workspace's `web`.
const PROFILE: &str = "web";
/// The binary's name, which names the wasm and wasm-bindgen's output.
const BIN: &str = "flower_web";

#[derive(clap::Args)]
pub struct Args {
    /// Serve the page on this port once it is built (Python's
    /// `http.server`, on 127.0.0.1).
    #[arg(long, value_name = "PORT")]
    pub serve: Option<u16>,
    /// One module, without fat LTO: for trying a change, not for serving.
    /// Built with the workspace's `quick` profile.
    #[arg(long)]
    pub quick: bool,
    /// Drawn by the browser itself, through dioxus-web, rather than by Blitz
    /// into a canvas: `flower-web`'s `dom` feature. This is what is deployed
    /// (`scripts/web-deploy.sh`).
    #[arg(long)]
    pub dom: bool,
}

pub fn run_task(args: Args) -> Result<()> {
    let app = root().join(APP);
    let target = root().join("target");
    let tools = target.join("tools");
    let lock = crate::util::read("Cargo.lock")?;
    let bindgen = tool(
        &tools,
        "wasm-bindgen-cli",
        "wasm-bindgen",
        &locked(&lock, "wasm-bindgen")?,
    )?;

    let pkg = app.join("pkg");
    if pkg.exists() {
        std::fs::remove_dir_all(&pkg).with_context(|| format!("clearing {}", pkg.display()))?;
    }
    let profile = if args.quick { "quick" } else { PROFILE };
    let features: &[&str] = if args.dom { &["dom"] } else { &[] };
    build(&[PACKAGE], features, profile)?;
    module(&target, &bindgen, profile, BIN, &pkg, BIN)?;
    // Which of the two it is, for the page to ask no WebGPU of a browser
    // that will not need it (`index.html`).
    std::fs::write(
        pkg.join("build.js"),
        format!("export const dom = {};\n", args.dom),
    )?;

    // Built apart from the app, so that neither takes the other's features.
    let plugins = plugins()?;
    let packages: Vec<String> = plugins
        .iter()
        .map(|name| format!("flower-{name}-plugin"))
        .collect();
    build(
        &packages.iter().map(String::as_str).collect::<Vec<_>>(),
        &[],
        profile,
    )?;
    for name in &plugins {
        let wasm = format!("flower_{name}_plugin");
        module(
            &target,
            &bindgen,
            profile,
            &wasm,
            &pkg.join("plugins"),
            name,
        )?;
    }

    write_fonts(&pkg.join("fonts"))?;

    println!("✓ Built {}", pkg.display());
    match args.serve {
        Some(port) => run(cmd("python3")
            .args([
                "-I",
                "-m",
                "http.server",
                &port.to_string(),
                "--bind",
                "127.0.0.1",
                "-d",
            ])
            .arg(&app)),
        None => {
            println!("  Serve {} with any static server.", app.display());
            Ok(())
        }
    }
}

/// The fonts the page is served with, written by the page's own binary,
/// built for this machine (`apps/flower-web/src/fonts.rs`). Not optimised:
/// it runs once and copies files, and Typst, which it holds them in, takes
/// minutes to optimise.
fn write_fonts(to: &Path) -> Result<()> {
    run(cargo().args(["run", "-p", PACKAGE, "--"]).arg(to))
}

/// The plugins, by their interfaces' names, which are their folders' and
/// their files': `plugins/mermaid` is the package `flower-mermaid-plugin`.
fn plugins() -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(root().join("plugins"))? {
        let entry = entry?;
        if entry.path().join("Cargo.toml").is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// What a page's code is compiled for beyond plain wasm: its SIMD
/// instructions, which every browser with WebGPU has. Smaller than what
/// stands in for them, and quicker.
const RUSTFLAGS: (&str, &str) = (
    "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS",
    "-C target-feature=+simd128",
);

/// Compile `packages`, with `features`, for the browser in `profile`: `web` for serving, or
/// `quick` for trying a change.
fn build(packages: &[&str], features: &[&str], profile: &str) -> Result<()> {
    let mut cargo = cargo();
    cargo.arg("build");
    for package in packages {
        cargo.args(["-p", package]);
    }
    for feature in features {
        cargo.args(["--features", feature]);
    }
    cargo.env(RUSTFLAGS.0, RUSTFLAGS.1);
    run(cargo.args(["--profile", profile, "--target", "wasm32-unknown-unknown"]))
}

/// `wasm`, as `profile` built it, made the module `<dir>/<name>.js` with its
/// wasm beside it, without its custom sections if it is to be served.
fn module(
    target: &Path,
    bindgen: &Path,
    profile: &str,
    wasm: &str,
    dir: &Path,
    name: &str,
) -> Result<()> {
    run(cmd(bindgen)
        .arg(target.join(format!("wasm32-unknown-unknown/{profile}/{wasm}.wasm")))
        .args(["--target", "web", "--no-typescript", "--out-name", name])
        .arg("--out-dir")
        .arg(dir))?;
    let made = dir.join(format!("{name}_bg.wasm"));
    if profile == PROFILE {
        let bytes = std::fs::read(&made)?;
        std::fs::write(&made, strip_custom_sections(&bytes)?)?;
    }
    println!("  {name}_bg.wasm {:.1} MB", size(&made)?);
    Ok(())
}

/// The version of `package` the lockfile names. One version only: a second
/// would leave the tool's version a guess.
fn locked(lock: &str, package: &str) -> Result<String> {
    let mut versions = lock
        .split("[[package]]")
        .filter(|p| p.lines().any(|l| l == format!(r#"name = "{package}""#)))
        .filter_map(|p| p.lines().find_map(|l| l.strip_prefix(r#"version = ""#)))
        .map(|v| v.trim_end_matches('"').to_string());
    let Some(version) = versions.next() else {
        bail!("Cargo.lock has no {package}");
    };
    if versions.next().is_some() {
        bail!("Cargo.lock has more than one {package}");
    }
    Ok(version)
}

/// The tool `bin` from `krate` at `version`, installed into `tools/<krate>-<version>`
/// unless it is there already.
fn tool(tools: &Path, krate: &str, bin: &str, version: &str) -> Result<PathBuf> {
    let at = tools.join(format!("{krate}-{version}"));
    let path = at.join("bin").join(bin);
    if !path.is_file() {
        run(cargo()
            .args(["install", "--locked", "--quiet", krate, "--version"])
            .arg(format!("={version}"))
            .arg("--root")
            .arg(&at))?;
    }
    Ok(path)
}

/// A wasm module without its custom sections: the name section, DWARF
/// and the producers, which the browser does not need.
fn strip_custom_sections(wasm: &[u8]) -> Result<Vec<u8>> {
    if wasm.len() < 8 || &wasm[..4] != b"\0asm" {
        bail!("not a wasm module");
    }
    let mut out = wasm[..8].to_vec();
    let mut at = 8;
    while at < wasm.len() {
        let id = wasm[at];
        let (len, read) = leb128(&wasm[at + 1..])?;
        let end = at + 1 + read + len;
        if end > wasm.len() {
            bail!("a section runs past the end of the module");
        }
        if id != 0 {
            out.extend_from_slice(&wasm[at..end]);
        }
        at = end;
    }
    Ok(out)
}

/// An unsigned LEB128 number at the start of `bytes`: its value, and how many
/// bytes it took.
fn leb128(bytes: &[u8]) -> Result<(usize, usize)> {
    let mut value = 0usize;
    for (i, b) in bytes.iter().enumerate().take(5) {
        value |= ((b & 0x7f) as usize) << (7 * i);
        if b & 0x80 == 0 {
            return Ok((value, i + 1));
        }
    }
    bail!("a section's length is not a LEB128 number")
}

fn size(path: &Path) -> Result<f64> {
    Ok(std::fs::metadata(path)?.len() as f64 / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_sections_go_and_the_rest_stays() {
        // The header, a custom section "x" of two bytes, and a type section.
        let wasm = [
            0, b'a', b's', b'm', 1, 0, 0, 0, //
            0, 3, 1, b'x', 9, //
            1, 1, 0,
        ];
        assert_eq!(
            strip_custom_sections(&wasm).unwrap(),
            [0, b'a', b's', b'm', 1, 0, 0, 0, 1, 1, 0]
        );
    }

    #[test]
    fn a_locked_version_is_read_from_its_package() {
        let lock = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"b\"\nversion = \"2.1.0\"\n";
        assert_eq!(locked(lock, "b").unwrap(), "2.1.0");
        assert!(locked(lock, "c").is_err());
    }
}
