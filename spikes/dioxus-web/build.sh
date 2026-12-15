#!/usr/bin/env bash
# Build the page into target/site: ./build.sh [web|quick]
set -euo pipefail
cd "$(dirname "$0")"
profile=${1:-quick}
build=$(command -v forge || command -v cargo)
"$build" build --profile "$profile" --target wasm32-unknown-unknown
version=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/version = "\(.*\)"/\1/p')
tool=target/tools/wasm-bindgen-cli-$version
[[ -x $tool/bin/wasm-bindgen ]] ||
    "$build" install --locked --quiet wasm-bindgen-cli --version "=$version" --root "$tool"
site=target/site
rm -rf "$site" && mkdir -p "$site"
"$tool/bin/wasm-bindgen" "target/wasm32-unknown-unknown/$profile/flower-dom.wasm" \
    --target web --no-typescript --remove-name-section --remove-producers-section --out-dir "$site/pkg"
# The plugins, as `cargo xtask web` builds them, beside it: the root
# workspace's, so built there.
for plugin in ../../plugins/*/; do
    name=$(basename "$plugin")
    (cd ../.. && "$build" build --profile "$profile" --target wasm32-unknown-unknown -p "flower-$name-plugin")
    "$tool/bin/wasm-bindgen" "../../target/wasm32-unknown-unknown/$profile/flower_${name}_plugin.wasm" \
        --target web --no-typescript --remove-name-section --remove-producers-section \
        --out-dir "$site/pkg/plugins" --out-name "$name"
done
cp index.html ../../apps/flower-web/demo.md "$site"
cp -r ../../apps/flower-web/media "$site"
"$build" run --release -- "$site/fonts"
ls -l "$site/pkg"/*.wasm
