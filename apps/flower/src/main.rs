//! Flower's binary, `flower` on a command line: the app, which is the library
//! beside it (`lib.rs`, which the page a browser loads is built from too,
//! `apps/flower-web`), or the document editor in a terminal (`apps/flower-tui`).
//!
//! Which one is the display's to say: a window where there is one to open it
//! on, the terminal where there is not (over SSH, or on a console), unless
//! `--app` or `--tui` says otherwise.

use std::ffi::OsString;
use std::path::Path;

const USAGE: &str = "\
usage: flower [--app | --tui] [FILE...]

  --app        open the files in windows (where there is a display)
  -t, --tui    edit one document in the terminal (where there is none)
  -h, --help   print this
  -V, --version

In the terminal:
  -r, --read-only    open it read-only
  -w, --width N      a column of N characters; 0 fills the terminal
  --dump, --dump-html  print one 80x24 frame and quit

The terminal edits documents (Markdown, Djot, HTML, AsciiDoc, XML); a data
file (JSON, YAML, TOML, ZON, figl) opens in the app.";

/// What the command line chose.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    App,
    Tui,
}

fn main() {
    let mut args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // The app run again as a typesetter (`typeset.rs`): its own command line,
    // handed over whole.
    if args.first().is_some_and(|a| a == "--typeset") {
        flower_app::main();
        return;
    }
    let mut mode = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].to_str() {
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return;
            }
            Some("-V" | "--version") => {
                println!("flower {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            Some("--app") => {
                mode = Some(Mode::App);
                args.remove(i);
            }
            Some("-t" | "--tui") => {
                mode = Some(Mode::Tui);
                args.remove(i);
            }
            // The terminal's own flags choose it.
            Some("-r" | "--read-only" | "-w" | "--width" | "--dump" | "--dump-html") => {
                mode.get_or_insert(Mode::Tui);
                i += 1;
            }
            _ => i += 1,
        }
    }
    match mode.unwrap_or_else(by_display) {
        Mode::App => flower_app::main(),
        Mode::Tui => {
            if let Err(e) = tui(args) {
                eprintln!("flower: {e:#}");
                std::process::exit(2);
            }
        }
    }
}

/// The terminal editor, for one document.
fn tui(args: Vec<OsString>) -> anyhow::Result<()> {
    let files: Vec<&OsString> = args
        .iter()
        .enumerate()
        .filter(|&(i, a)| {
            !a.to_string_lossy().starts_with('-')
                && !(i > 0 && matches!(args[i - 1].to_str(), Some("-w" | "--width")))
        })
        .map(|(_, a)| a)
        .collect();
    if files.len() > 1 {
        anyhow::bail!("the terminal edits one file at a time");
    }
    if let Some(file) = files.first()
        && flower_data::detect(Path::new(file)).is_some()
    {
        anyhow::bail!(
            "{} is a data file, which the terminal does not edit; `flower --app` opens it",
            Path::new(file).display()
        );
    }
    flower_tui::main(args)
}

/// Where neither flag was given: the app where there is a display to open
/// its windows on, the terminal where there is not.
fn by_display() -> Mode {
    if has_display() { Mode::App } else { Mode::Tui }
}

#[cfg(target_os = "macos")]
fn has_display() -> bool {
    // A Mac always has its screen, but not for a shell reached over SSH.
    std::env::var_os("SSH_CONNECTION").is_none() && std::env::var_os("SSH_TTY").is_none()
}

#[cfg(target_os = "ios")]
fn has_display() -> bool {
    true
}

#[cfg(all(unix, not(target_vendor = "apple")))]
fn has_display() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|v| std::env::var_os(v).is_some_and(|d| !d.is_empty()))
}

#[cfg(not(unix))]
fn has_display() -> bool {
    true
}
