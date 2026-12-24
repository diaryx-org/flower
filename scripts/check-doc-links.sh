#!/usr/bin/env bash
# Check that a comment which links to code names code that exists: rustdoc
# resolves every link, private items' included, and one it cannot is an error.
#
#     scripts/check-doc-links.sh --workspace
#     scripts/check-doc-links.sh -p flower-app --lib --target wasm32-unknown-unknown
#
# The arguments are `cargo doc`'s. A link in code built for one target alone is
# looked at only where that target is named. A link from a public item to a
# private one is left alone.
set -euo pipefail

export RUSTDOCFLAGS="-D rustdoc::broken_intra_doc_links -A rustdoc::private_intra_doc_links"
exec "$(dirname "$0")/cargo.sh" doc --no-deps --document-private-items "$@"
