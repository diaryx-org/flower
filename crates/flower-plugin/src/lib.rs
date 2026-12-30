//! What flower's renderers are called through, so that each can be compiled
//! in or be a wasm module of its own.
//!
//! An [`Interface`] is a question and an answer, both plain data, and the
//! function from one to the other: a formula's TeX to its picture, a
//! diagram's source to its. [`call`] asks it:
//!
//! - **Compiled in**, it calls the function, and the answer is there.
//! - **Fetched** (the feature `fetched`, in a browser), the function is in
//!   another wasm module, fetched the first time it is asked for. Until it is
//!   here `call` answers `None`, and once it is, as if it were compiled in:
//!   a call into another module waits for nothing. So a caller draws
//!   something plain for `None`, and draws again [`on_arrival`].
//!
//! For a question too large to ask twice, [`ready`] fetches the module and
//! says when it is here.
//!
//! # A module
//!
//! A plugin is a crate in `plugins/` that says [`export!`] of its interface.
//! `cargo xtask web` builds each, through `wasm-bindgen`, into
//! `pkg/plugins/<NAME>.js` and the wasm beside it. To the page it is an ES
//! module with two exports, which need not come from Rust:
//!
//! - `default()`: make it ready; a promise.
//! - `run(Uint8Array) -> Uint8Array`: the question as JSON to the answer as
//!   JSON, or an exception, whose message is the error.
//!
//! It shares no memory and no code with the page. So one that panics fails
//! one call and not the app; and what the two both use, each has a copy of,
//! which is the cost: an interface is worth a module when it is large, rarely
//! wanted, and asked for with little data.

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Something that can be compiled in or be a plugin.
pub trait Interface {
    /// Its module's name, as its file is named.
    const NAME: &'static str;
    type Ask: Serialize + DeserializeOwned;
    type Answer: Serialize + DeserializeOwned;

    /// The answer, or what is wrong with the question, for a person to read.
    fn answer(ask: Self::Ask) -> Result<Self::Answer, String>;
}

/// The answer to a question as a plugin is asked it: JSON in and out.
pub fn run<I: Interface>(ask: &[u8]) -> Result<Vec<u8>, String> {
    let ask = serde_json::from_slice(ask).map_err(|e| e.to_string())?;
    serde_json::to_vec(&I::answer(ask)?).map_err(|e| e.to_string())
}

/// Bytes in a question or an answer, as base64, JSON having none of its own:
/// `#[serde(with = "flower_plugin::bytes")]`.
pub mod bytes {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(data: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(data))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(from)?;
        STANDARD.decode(text).map_err(D::Error::custom)
    }
}

/// Make a crate the plugin of an [`Interface`]: the module's `run`. The crate
/// is a `cdylib` with `wasm-bindgen` among its dependencies, and is empty off
/// the web.
#[macro_export]
macro_rules! export {
    ($interface:ty) => {
        #[cfg(target_arch = "wasm32")]
        #[::wasm_bindgen::prelude::wasm_bindgen]
        pub fn run(ask: &[u8]) -> Result<Vec<u8>, ::wasm_bindgen::JsError> {
            $crate::run::<$interface>(ask).map_err(|e| ::wasm_bindgen::JsError::new(&e))
        }
    };
}

#[cfg(not(all(target_arch = "wasm32", feature = "fetched")))]
mod here {
    use super::Interface;

    /// Ask `I`: its answer, or `None` if its module is still to come.
    pub fn call<I: Interface>(ask: I::Ask) -> Option<Result<I::Answer, String>> {
        Some(I::answer(ask))
    }

    /// Whether `I` can be asked, rather than still to come.
    pub fn ready<I: Interface>() -> bool {
        true
    }

    /// Call `then` whenever a module arrives, until it answers `false`.
    /// Compiled in, none does.
    pub fn on_arrival(_then: impl Fn() -> bool + 'static) {}

    /// Whether `I` was asked for and its module is still to come.
    pub fn coming<I: Interface>() -> bool {
        false
    }
}
#[cfg(not(all(target_arch = "wasm32", feature = "fetched")))]
pub use here::{call, coming, on_arrival, ready};

#[cfg(all(target_arch = "wasm32", feature = "fetched"))]
mod fetched;
#[cfg(all(target_arch = "wasm32", feature = "fetched"))]
pub use fetched::{call, coming, on_arrival, ready, serve};

#[cfg(test)]
mod tests {
    use super::*;

    struct Half;

    impl Interface for Half {
        const NAME: &'static str = "half";
        type Ask = u32;
        type Answer = u32;

        fn answer(ask: u32) -> Result<u32, String> {
            if ask.is_multiple_of(2) {
                Ok(ask / 2)
            } else {
                Err(format!("{ask} is odd"))
            }
        }
    }

    #[test]
    fn a_plugin_answers_as_the_interface_compiled_in_does() {
        assert_eq!(call::<Half>(8), Some(Ok(4)));
        assert_eq!(run::<Half>(b"8"), Ok(b"4".to_vec()));
        assert_eq!(call::<Half>(7), Some(Err("7 is odd".into())));
        assert_eq!(run::<Half>(b"7"), Err("7 is odd".into()));
    }

    #[test]
    fn a_question_it_cannot_read_is_an_error() {
        assert!(run::<Half>(b"\"eight\"").is_err());
    }
}
