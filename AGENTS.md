---
title: AGENTS
description: Rules for AI agents working in this repository
part_of: '[flower](/README.md)'
---
# flower

Rules for this repository alone; the org's `AGENTS.md` has the rest.

## Where it lives

The repository is on Tangled, https://tangled.org/adammharris.com/flower:
branches, pull requests and issues are there. `github.com/diaryx-org/flower`
is a mirror of it, where a pushed tag's release workflows
(`.github/workflows/`) run and its downloads are kept. Other repos name
flower on Tangled, `https://tangled.org/adammharris.com/flower`. A push of `main`
or a tag to Tangled is carried there by `.tangled/workflows/mirror.yml`.
Nothing is merged on GitHub, and nothing else pushes to it.

Flower in a browser is at https://flower.diaryx.org/, a Cloudflare Worker of
static assets (`apps/flower-web/wrangler.jsonc`): the page the browser draws
itself (`cargo xtask web --dom`). A pushed tag deploys it from the spindle
(`.tangled/workflows/site.yml`), as does starting that workflow by hand, by
`scripts/web-deploy.sh`.

The gate's jobs run on Tangled's spindle for a push to `main` and for a pull
request: a file per job in `.tangled/workflows/`, each running `ship ci <id>`.
`tg` is the command line for Tangled, as `gh` is for GitHub
(`tg pipeline status`, `tg pipeline logs`, `tg pr create`).

## The gate

`ship ci` is the gate: rustfmt, the proofs (`scripts/proofs.sh`), clippy with
warnings denied, the links comments make to code
(`scripts/check-doc-links.sh`), the workspace's tests, each crate checked
alone (`forge xtask package-isolation`), the Swift binding against
`crates/flower-ffi`, the web host linted for `wasm32-unknown-unknown`, and the
app linted for `aarch64-apple-ios`. `ship ci <id>` runs one job,
`ship ci --list` names them, and `.config/ship.figl` is where they are written.

## Proofs

`crates/flower-doc/src/carry.rs`, which moves the caret and the selection
through an edit made elsewhere, is proved with
[Verus](https://github.com/verus-lang/verus): each function carries its
specification in a `verus_spec` attribute, and the model and the laws are in
`carry_proof.rs` beside it, behind a cfg an ordinary build never sets.
`scripts/proofs.sh` (`ship ci proofs`) checks them in seconds. A change to
that file has to verify. Change a specification only when what the function
promises has changed. No `assume`, `admit` or `external_body`: the script
refuses them.

## Building with Forge

**flower builds under Forge where Forge is installed**
(https://github.com/0xtlt/forge): cargo with another code generation backend
and one build store for every checkout on the machine, the one unit, diaryx
and kdbx build in, so Blitz, Stylo and wgpu are built once for all of them.
`forge` stands wherever `cargo` is written here: `forge test -p flower-app
data`, `forge xtask web`. The gate's lanes call `scripts/cargo.sh`, which
runs Forge where it is on PATH and cargo where it is not, as in the gate's
jobs on a spindle; `FLOWER_CARGO=1` makes the script use cargo. The page that
is deployed is LLVM's, whose wasm is smaller: `scripts/web-deploy.sh` runs
cargo on the spindle and `forge --llvm` here.

- The toolchain is the org's pin, Rust 1.100.1 (`rust-toolchain.toml`):
  Forge's backend is a plugin built for one rustc, so the pin moves only to
  a version Forge has one for, with the org's.
- The store shares a crate between workspaces only while they build it
  identically: the same features, profiles, `[env]` and lock file versions.
  `crates/flower-stack`, `[profile.dev.package."*"]` and
  `.cargo/config.toml` keep flower in step with diaryx and kdbx; a change
  to any of them rebuilds Blitz for flower alone, and fails nothing. Forge's
  last line says how many units came from the store, and
  `forge store explain PACKAGE` how a package's stored variants differ.
- A binary may not name its checkout, or one build could not serve them
  all: no `env!("CARGO_MANIFEST_DIR")` in a test. Read the directory at run
  time (`crate::manifest_dir()` in `apps/flower`), or take the test's
  working directory, which is its package's.
- Never delete or reset the store; `forge store gc` prunes it.

## The Mac, from Linux

`apps/flower/src/platform/macos` is compiled only for a Mac. A change to it,
or to anything it calls, made on Linux is at least type-checked for
`aarch64-apple-darwin` before it is called done, and said to be unrun.

## iOS, from Linux

`apps/flower/src/platform/ios` is linted by the gate's `ios` job
(`scripts/check-ios.sh`), which needs no Apple SDK. `forge xtask ios` builds
the real app in `apple-dev`, and signs and installs it with `ipa-sideload`;
`--build-only` stops at the unsigned bundle. No simulator runs on Linux, so
what has not been seen on a device is said to be unrun.
