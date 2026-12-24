#!/usr/bin/env bash
# Lint Flower for an iPhone on a machine with no Apple SDK, so that
# `apps/flower/src/platform/ios`, which no other lane compiles, is checked
# wherever the gate runs.
#
#     scripts/check-ios.sh                 # clippy, warnings denied
#     scripts/check-ios.sh doc             # the links its comments make to code
#     scripts/check-ios.sh check           # any other cargo command
#
# Nothing is linked. The C a few crates compile wants Apple's SDK, so it goes
# to a stand-in compiler and archiver that write empty files, and SDKROOT
# names an empty folder, or cc-rs would ask `xcrun` for one.
# `.cargo/config.toml` forces a Mac's /usr/bin tools, which only `--config`
# outranks. `cargo xtask ios` builds the real thing.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
# One place, not a new one each run: cargo fingerprints the tools' paths.
fake=$root/target/ios-stand-in
mkdir -p "$fake/sdk"
cat > "$fake/cc" <<'END'
#!/bin/sh
prev=
for a in "$@"; do
    [ "$prev" = -o ] && : > "$a"
    prev=$a
done
exit 0
END
cat > "$fake/ar" <<'END'
#!/bin/sh
for a in "$@"; do case $a in *.a) printf '!<arch>\n' > "$a" ;; esac; done
exit 0
END
chmod +x "$fake/cc" "$fake/ar"

export SDKROOT=$fake/sdk IPHONEOS_DEPLOYMENT_TARGET=17.0
command=${1:-clippy}
args=(-p flower-app --target aarch64-apple-ios
    --config "env.CC_aarch64_apple_ios.value=\"$fake/cc\""
    --config "env.CXX_aarch64_apple_ios.value=\"$fake/cc\""
    --config "env.AR_aarch64_apple_ios.value=\"$fake/ar\"")
[[ $command == doc ]] && exec "$root/scripts/check-doc-links.sh" "${args[@]}"
args+=(--all-targets)
[[ $command == clippy ]] && args+=(-- -D warnings)
exec "$root/scripts/cargo.sh" "$command" "${args[@]}"
