{
  description = "flower — an editor for documents and data files";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # The org's Rust pin, and the shell that carries it: `versions.rust` there
    # and `rust-toolchain.toml` here are the same number.
    diaryx-nix.url = "github:diaryx-org/nix";
    diaryx-nix.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay, diaryx-nix, ... }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ (import rust-overlay) ];
        };
        inherit (pkgs) lib;
        rustToolchain = pkgs.rust-bin.stable.${diaryx-nix.versions.rust}.default;
        version = "0.6.4-${self.shortRev or self.dirtyShortRev or "dirty"}";

        # The app (apps/flower) for Linux: `nix build .#flower`, built a
        # crate at a time (nix/crates.nix, Diaryx's and kdbx's to the byte):
        # a commit rebuilds only the crates it changes, and a crate built the
        # same way (version, features, compiler, overrides) is stored once for
        # every flake that builds it. Optimized: a debug build keeps full
        # debug info for every crate in the store. The whole tree is its
        # source: the app and the editor reach faces, the sample and
        # Info.plist through `include_bytes!` and build.rs. Its git
        # dependencies (the Blitz fork, unit, fig-css) are fetched at the
        # revisions Cargo.lock pins.
        appCrates = import ./nix/crates.nix {
          inherit pkgs;
          rust = rustToolchain;
          name = "flower";
          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.difference ./. (lib.fileset.unions [
              (lib.fileset.maybeMissing ./target)
              ./archive
              ./spikes
              ./www
              ./design
            ]);
          };
          # Diaryx's and kdbx's (their flake.nix), or the crates they apply
          # to, and everything above them, are built twice.
          crateOverrides = {
            # The Blitz fork has these twice: the 0.7 ones in `packages/`,
            # members of its workspace, and the 0.8 ones flower takes in
            # `patches/`, which the workspace excludes. buildRustCrate would
            # build the first it finds by name.
            dioxus-native = _: { workspace_member = "patches/dioxus-native"; };
            dioxus-native-dom = _: { workspace_member = "patches/dioxus-native-dom"; };
            # Blitz's system fonts.
            yeslogic-fontconfig-sys = _: {
              nativeBuildInputs = [ pkgs.pkg-config ];
              buildInputs = [ pkgs.fontconfig ];
            };
            # Its build script runs Python.
            stylo = _: { nativeBuildInputs = [ pkgs.python3 ]; };
          };
        };

        resources = ./apps/flower/resources;
        id = "org.diaryx.flower";
        # What Flower opens: the desktop's own types for Markdown, JSON, YAML
        # and TOML, and Djot's and figl's, declared in `mime` below
        # (scripts/install-linux.sh, which this follows).
        mimeTypes = [
          "text/markdown" "text/x-markdown" "application/json" "application/yaml"
          "application/x-yaml" "application/toml" "text/x-djot" "application/x-figl"
        ];
        desktopItem = pkgs.makeDesktopItem {
          name = id;
          desktopName = "Flower";
          genericName = "Document and Data Editor";
          comment = "Edit Markdown, Djot and HTML documents, and JSON, YAML and TOML data";
          exec = "flower --app %F";
          icon = id;
          categories = [ "Office" "TextEditor" ];
          keywords = [ "markdown" "djot" "html" "json" "yaml" "toml" "frontmatter" "editor" ];
          mimeTypes = mimeTypes;
          # The app id every window carries (`platform::APP_ID`), which is
          # how a dock finds the icon for a window.
          startupWMClass = id;
        };
        # Djot and figl, which shared-mime-info has no types for.
        mime = pkgs.writeText "${id}.xml" ''
          <?xml version="1.0" encoding="UTF-8"?>
          <mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
            <mime-type type="text/x-djot">
              <comment>Djot document</comment>
              <sub-class-of type="text/plain"/>
              <glob pattern="*.dj"/>
              <glob pattern="*.djot"/>
            </mime-type>
            <mime-type type="application/x-figl">
              <comment>figl data</comment>
              <sub-class-of type="text/plain"/>
              <glob pattern="*.figl"/>
            </mime-type>
          </mime-info>
        '';

        # Laid out as scripts/install-linux.sh lays it out: the binary in
        # share/flower, with the sample and its pictures beside it in
        # `resources` (where the app looks: `platform::resources`), and
        # `flower` in bin linking to it: the app, or the document editor in a
        # terminal where there is no display (`apps/flower/src/main.rs`). winit and wgpu dlopen the window
        # system and Vulkan, so those are on the binary's runpath; NixOS
        # supplies the GPU driver itself (`/run/opengl-driver`).
        flower = pkgs.runCommand "flower-${version}" {
          nativeBuildInputs = [ pkgs.patchelf ];
          passthru.crates = appCrates;
          meta = {
            description = "flower: an editor for documents and data files";
            mainProgram = "flower";
            license = with lib.licenses; [ mit asl20 ];
            platforms = lib.platforms.linux;
          };
        } ''
          home=$out/share/flower
          mkdir -p $home/resources $out/bin
          cp ${appCrates.workspaceMembers.flower-app.build}/bin/Flower $home/Flower
          chmod u+w $home/Flower
          patchelf --add-rpath ${lib.makeLibraryPath (with pkgs; [
            vulkan-loader wayland libxkbcommon libGL
            libx11 libxcursor libxi libxrandr
          ])} $home/Flower
          cp ${resources}/Sample.md ${resources}/Media/* $home/resources/
          ln -s $home/Flower $out/bin/flower
          install -Dm644 ${resources}/leaf.icon/Assets/leaf.svg \
            $out/share/icons/hicolor/scalable/apps/${id}.svg
          install -Dm644 ${desktopItem}/share/applications/${id}.desktop -t $out/share/applications
          install -Dm644 ${mime} $out/share/mime/packages/${id}.xml
        '';
      in
      {
        packages = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          inherit flower;
          default = flower;
        };

        # The shared Rust shell: the pinned Rust toolchain rather than
        # nixpkgs' `cargo`/`rustc`, and git-cliff for `ship changelog`.
        devShells.default = diaryx-nix.devShells.${system}.rust;
      });
}
