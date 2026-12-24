//! The workspace's task runner — the [cargo-xtask] pattern: a plain Rust binary,
//! invoked as `cargo xtask <task>` through the alias in `.cargo/config.toml`, so
//! every developer already has the only toolchain it needs.
//!
//! What earns a task here is work that leaves Rust, or work that must be done
//! the same way every time: Flower.app is a bundle, signed, its version stamped
//! in, and a release of it is notarised in a disk image. The tasks for the
//! archived frontends (Swift, web, Android) are in `archive/xtask/`.
//!
//! CI and releasing are not here. Both are `ship`, configured by
//! `.config/ship.figl` — the same tool the org's other repositories cut
//! releases with, because five copies of one program is five places for it to
//! drift. `ship ci` runs the checks (some of them call tasks here), and `ship`
//! cuts a release.
//!
//! [cargo-xtask]: https://github.com/matklad/cargo-xtask

#[cfg(test)]
mod comments;
mod ios;
mod isolation;
mod mac;
mod package;
mod util;
mod web;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "cargo xtask",
    about = "Build and package Flower.app, and the checks too big for one command",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Build Flower.app from apps/flower and launch it.
    Mac(mac::Args),
    /// Build Flower for an iPhone or iPad, from Linux, and install it.
    Ios(ios::Args),
    /// Build a signed, notarised Flower.app in a .dmg for other Macs (target/package/).
    Package(package::Args),
    /// Build Flower for the browser into apps/flower-web/pkg.
    Web(web::Args),

    /// Check each crate alone, in each feature shape a host builds.
    PackageIsolation,

    /// Moved: CI is `ship ci` now, configured by `.config/ship.figl`.
    #[command(hide = true)]
    Ci {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        rest: Vec<String>,
    },
}

fn main() -> Result<()> {
    match Cli::parse().task {
        Task::Mac(args) => mac::run_task(args),
        Task::Ios(args) => ios::run_task(args),
        Task::Package(args) => package::run_task(args),
        Task::Web(args) => web::run_task(args),
        Task::PackageIsolation => isolation::run_task(),
        Task::Ci { .. } => anyhow::bail!(
            "`cargo xtask ci` is `ship ci` now (`ship ci <job>` for one job, `ship ci --list` for the jobs)"
        ),
    }
}
