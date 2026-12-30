//! In a browser: a plugin's module, fetched the first time it is asked for.

use std::cell::RefCell;
use std::collections::HashMap;

use js_sys::{Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::Interface;

/// How long until a module that could not be fetched is tried again, in
/// milliseconds.
const RETRY: i32 = 10_000;

// Rust has no `import()`. A try after the first has a URL of its own: a
// browser may remember that a module's URL failed.
#[wasm_bindgen(inline_js = r#"
export async function load(url, attempt) {
  const at = new URL(url, document.baseURI);
  if (attempt) at.searchParams.set("retry", attempt);
  const module = await import(at.href);
  await module.default();
  return module.run;
}
"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    fn load(url: &str, attempt: u32) -> Result<Promise, JsValue>;
}

thread_local! {
    /// The folder the modules are served from, a URL ending in `/`.
    static AT: RefCell<String> = RefCell::new("./pkg/plugins/".into());
    /// Each module asked for, by its name: its `run`, once it is here.
    static MODULES: RefCell<HashMap<&'static str, Option<Function>>> = RefCell::default();
    static WAITING: RefCell<Vec<Box<dyn Fn() -> bool>>> = RefCell::default();
}

/// Say where the modules are: a URL ending in `/`, relative to the page or
/// whole. `./pkg/plugins/` until it is said.
pub fn serve(at: String) {
    AT.set(at);
}

/// Ask `I`: its answer, or `None` if its module is still to come, which this
/// fetches if nothing has.
pub fn call<I: Interface>(ask: I::Ask) -> Option<Result<I::Answer, String>> {
    let run = module::<I>()?;
    Some(asked::<I>(&run, &ask))
}

/// Whether `I` can be asked, rather than still to come, which this fetches
/// if nothing has.
pub fn ready<I: Interface>() -> bool {
    module::<I>().is_some()
}

/// `I`'s `run`, or `None` if it is still to come: fetched, if nothing has.
fn module<I: Interface>() -> Option<Function> {
    let known = MODULES.with_borrow(|m| m.get(I::NAME).cloned());
    known.unwrap_or_else(|| {
        MODULES.with_borrow_mut(|m| m.insert(I::NAME, None));
        spawn_local(fetch(I::NAME));
        None
    })
}

fn asked<I: Interface>(run: &Function, ask: &I::Ask) -> Result<I::Answer, String> {
    let ask = serde_json::to_vec(ask).map_err(|e| e.to_string())?;
    let answer = run
        .call1(&JsValue::NULL, &Uint8Array::from(ask.as_slice()))
        .map_err(|e| said(&e))?;
    let answer = answer
        .dyn_into::<Uint8Array>()
        .map_err(|_| format!("{} answered with no bytes", I::NAME))?;
    serde_json::from_slice(&answer.to_vec()).map_err(|e| e.to_string())
}

/// An exception's message.
fn said(e: &JsValue) -> String {
    Reflect::get(e, &"message".into())
        .ok()
        .and_then(|m| m.as_string())
        .unwrap_or_else(|| format!("{e:?}"))
}

/// Whether `I` was asked for and its module is still to come.
pub fn coming<I: Interface>() -> bool {
    MODULES.with_borrow(|m| matches!(m.get(I::NAME), Some(None)))
}

/// Call `then` whenever a module arrives, until it answers `false`.
pub fn on_arrival(then: impl Fn() -> bool + 'static) {
    WAITING.with_borrow_mut(|w| w.push(Box::new(then)));
}

/// Fetch the module `name`, for as long as it takes.
async fn fetch(name: &'static str) {
    let url = AT.with_borrow(|at| format!("{at}{name}.js"));
    let mut attempt = 0;
    let run = loop {
        if let Ok(promise) = load(&url, attempt)
            && let Ok(run) = JsFuture::from(promise).await
            && let Ok(run) = run.dyn_into::<Function>()
        {
            break run;
        }
        attempt += 1;
        pause().await;
    };
    MODULES.with_borrow_mut(|m| m.insert(name, Some(run)));
    // Taken out while they run: one may draw something that waits in turn.
    let mut waiting = WAITING.take();
    waiting.retain(|then| then());
    WAITING.with_borrow_mut(|w| w.extend(waiting));
}

async fn pause() {
    let waited = Promise::new(&mut |done, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&done, RETRY);
        }
    });
    let _ = JsFuture::from(waited).await;
}
