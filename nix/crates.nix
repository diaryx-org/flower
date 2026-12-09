# A Cargo workspace built a crate at a time (crate2nix, nixpkgs'
# buildRustCrate): each crate is a derivation of its own, so a commit
# rebuilds only the crates it changes, and a crate built the same way
# (version, features, compiler, flags) is stored once for every flake that
# builds it. The crates' Nix is generated from the lock file at evaluation
# time, so it can't go stale.
#
# Returns crate2nix's attribute set: `rootCrate.build`,
# `workspaceMembers.<name>.build`.
{ pkgs, rust, name, src, cargoToml ? "Cargo.toml", release ? true, crateOverrides ? { } }:
let
  # Two fixes to how crate2nix vendors a git dependency (to read the lock
  # file with cargo): it takes the crate at the lock file's version, not the
  # first of its name in the repository (the Blitz fork has dioxus-native
  # at 0.7 in its workspace and at 0.8 in `patches/`); and it writes the
  # values a workspace member inherits into its manifest, as nixpkgs'
  # importCargoLock does.
  crate2nixSrc = pkgs.applyPatches {
    name = "crate2nix-source";
    src = pkgs.crate2nix.src;
    patches = [ ./crate2nix-vendoring.patch ];
  };
  tools = import "${crate2nixSrc}/tools.nix" { inherit pkgs; };
in
pkgs.callPackage (tools.generatedCargoNix {
  inherit name src cargoToml;
  cargo = rust;
}) {
  inherit release;
  buildRustCrateForPkgs = _: pkgs.buildRustCrate.override {
    rustc = rust;
    cargo = rust;
  };
  defaultCrateOverrides = pkgs.defaultCrateOverrides // {
    # nixpkgs links aws-lc-sys against the system AWS-LC, whose libcrypto
    # has OpenSSL's name and unprefixed symbols: in a binary that also links
    # OpenSSL (openssl-sys), `-lcrypto` finds whichever comes first on the
    # search path, and with OpenSSL first AWS-LC's own functions are
    # missing. Its bundled copy, as cargo builds it, has prefixed symbols.
    aws-lc-sys = _: { };
  } // pkgs.lib.genAttrs [ "futures-io" "icu_provider" ] (_: attrs: {
    # crate2nix resolves `default` for these differently in kdbx's window
    # and Diaryx's app, though it changes nothing (futures-io's is `std`,
    # which both have; icu_provider has none). Either way it is in each
    # crate's derivation, so without this the two build Blitz, Stylo and
    # everything else above these crates twice.
    features = pkgs.lib.unique (pkgs.lib.sort pkgs.lib.lessThan ((attrs.features or [ ]) ++ [ "default" ]));
  }) // crateOverrides;
}
