#!/bin/sh
# Build Flower for the browser and deploy it to https://flower.diaryx.org/,
# the Worker `flower-web` (apps/flower-web/wrangler.jsonc).
#
#     scripts/web-deploy.sh               # build, then deploy
#     NO_DEPLOY=1 scripts/web-deploy.sh   # build target/site and stop
#     NO_BUILD=1 scripts/web-deploy.sh    # deploy the target/site there is
#
# The site is the four things the page is (apps/flower-web/README.md):
# index.html, the wasm and the fonts in pkg/, the fonts' licences in fonts/ and
# the demo's picture in media/, copied to target/site so that nothing else in the app's directory
# is published, the wasm cut into parts if it is larger than a static asset may be.
# Every URL in it is relative.
#
# The page is the one the browser draws itself, `cargo xtask web --dom`,
# compiled by LLVM wherever it is built: its wasm is an eighth smaller to
# download than the one Forge's own backend makes.
# Deploying needs wrangler and its credentials: a login here, or
# CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID, as on a spindle
# (.tangled/workflows/site.yml). Where wrangler is not on PATH and nix is,
# it is nixpkgs's.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
app=$root/apps/flower-web
site=$root/target/site

cd "$root"
if [ -z "${NO_BUILD:-}" ]; then
    # forge where it is on PATH, as on Adam's machine, where it supplies the
    # toolchain and its wasm32 target, but with LLVM (`--llvm`); cargo where it is
    # not, as on a spindle. FLOWER_CARGO=1 makes it cargo, as it does for
    # scripts/cargo.sh.
    if [ -z "${FLOWER_CARGO:-}" ] && command -v forge >/dev/null; then
        forge --llvm xtask web --dom
    else
        cargo xtask web --dom
    fi

    rm -rf "$site"
    mkdir -p "$site"
    cp -R "$app/index.html" "$app/pkg" "$app/fonts" "$app/media" "$site/"

    # A static asset may be 25 MiB. A wasm within that goes up whole, and the
    # browser compiles it as it arrives; a larger one in parts of 20 MiB, which the page fetches side by side and puts together
    # (index.html), told how many by pkg/parts.json. Each part is named `.wasm`,
    # so that Cloudflare compresses it as it would the whole.
    wasm=$site/pkg/flower_web_bg.wasm
    if [ "$(wc -c < "$wasm")" -gt $((25 * 1024 * 1024)) ]; then
        split -b 20M -d -a 2 "$wasm" "$wasm.part"
        count=0
        for part in "$wasm".part*; do
            mv "$part" "$site/pkg/flower_web_bg.$count.wasm"
            count=$((count + 1))
        done
        rm "$wasm"
        echo "$count" > "$site/pkg/parts.json"
    fi
    echo "site: $(du -sh "$site" | cut -f1) in $site"
fi
[ -z "${NO_DEPLOY:-}" ] || exit 0
if [ ! -f "$site/pkg/build.js" ]; then
    echo "web-deploy.sh: there is no page in $site to deploy" >&2
    exit 1
fi

if command -v wrangler >/dev/null; then
    wrangler() { command wrangler "$@"; }
elif command -v nix >/dev/null; then
    wrangler() { nix run nixpkgs#wrangler -- "$@"; }
else
    echo "web-deploy.sh: wrangler is not on PATH" >&2
    exit 1
fi
wrangler deploy --config "$app/wrangler.jsonc" \
    --message "$(git describe --tags --always --dirty)"
