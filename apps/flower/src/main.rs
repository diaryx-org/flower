//! Flower's binary: the app is the library beside it (`lib.rs`), which the
//! page a browser loads is built from too (`apps/flower-web`).

fn main() {
    flower_app::main();
}
