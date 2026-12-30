//! In a browser: Typst's fonts, fetched as the document asks for them; and
//! with them the grammars code is highlighted by and the patterns a language
//! is hyphenated with, which are files in the same way.
//!
//! They are ten megabytes, of which a document of plain prose draws from a
//! third of one. So the page has only their catalogue, and the files beside
//! it ([`Served`]); a setting that wants one not here yet says which
//! ([`twig_export::fonts`]), and is made again once it is.
//!
//! - **The pages wait a little.** The ones on show stay while a font is on
//!   its way, for [`PATIENCE`]. Past that, or if it cannot be fetched, the
//!   document is set without it, in the next face, so typing is not held up
//!   by the network; and set again when it arrives ([`Pages::update`]).
//! - **A PDF does not.** One is written in its own faces or not at all
//!   ([`pdf`]). What writes it is fetched too, for the first ([`Pdf`]): the
//!   page's own Typst only lays out. The words inside an SVG are in faces
//!   only it asks for, so it may answer with the fonts it wants.
//! - **Code is highlighted** by a module that is fetched with the grammars, for
//!   Typst and for the editor, which wants them too ([`Highlight`],
//!   [`Pages::update`]).
//! - A font that could not be fetched is tried again every [`RETRY`].
//!
//! [`Pages::update`]: crate::Pages::update

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::time::Duration;

use flower_doc_editor::clock::{Instant, sleep};
use js_sys::{Function, Promise, Uint8Array};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use flower_highlight::Highlight;
use flower_pdf::{Ask, Pdf, Written};

use crate::typeset::Job;

use twig_export::fonts::SYNTAXES;

pub use twig_export::fonts::Shelf;

/// How long the pages wait for a font before they are set without it.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long a PDF waits for its fonts, and for what writes it.
const PDF_PATIENCE: Duration = Duration::from_secs(30);
/// How long until a font that could not be fetched is tried again.
const RETRY: Duration = Duration::from_secs(10);

/// The fonts the page is served with: their shelf, made of the catalogue the
/// page was built with ([`twig_export::fonts::catalog`]), and where their
/// files are, a URL ending in `/`, relative to the page or whole.
pub struct Served {
    pub shelf: Shelf,
    pub at: String,
}

impl Served {
    /// The bytes of `file`, from the browser's cache if it has them.
    pub async fn fetch(&self, file: &str) -> Option<Vec<u8>> {
        let asked = web_sys::window()?.fetch_with_str(&format!("{}{file}", self.at));
        let response: web_sys::Response = JsFuture::from(asked).await.ok()?.dyn_into().ok()?;
        if !response.ok() {
            return None;
        }
        let bytes = JsFuture::from(response.array_buffer().ok()?).await.ok()?;
        Some(Uint8Array::new(&bytes).to_vec())
    }
}

thread_local! {
    /// The files on their way, those waiting to be tried again among them.
    static COMING: RefCell<HashSet<String>> = RefCell::default();
    /// What to call when one arrives, or fails to.
    static WAITING: RefCell<Vec<Function>> = const { RefCell::new(Vec::new()) };
    /// How many have arrived.
    static ARRIVED: Cell<u64> = const { Cell::new(0) };
}

/// The fonts the process was set up with.
pub fn served() -> Option<&'static Served> {
    crate::setup().served.as_ref()
}

/// Whether a setting wants a font that is not here, nor given up on.
fn wanting() -> bool {
    served().is_some_and(|s| !s.shelf.wanted().is_empty())
}

/// Fetch what settings have wanted, but what is on its way already.
fn fetch_wanted() {
    let Some(served) = served() else { return };
    for file in served.shelf.wanted() {
        if !COMING.with_borrow_mut(|c| c.insert(file.clone())) {
            continue;
        }
        if file == SYNTAXES {
            // On its way while the grammars are.
            flower_plugin::ready::<Highlight>();
        }
        spawn_local(async move {
            loop {
                if let Some(data) = served.fetch(&file).await
                    && (file != SYNTAXES || highlights(&served.shelf, &data).await)
                    && served.shelf.give(&file, data)
                {
                    break;
                }
                flower_doc_editor::trace(|| format!("{file} could not be fetched"));
                served.shelf.lose(&file);
                wake();
                sleep(RETRY).await;
            }
            COMING.with_borrow_mut(|c| c.remove(&file));
            if file == SYNTAXES {
                flower_doc::syntax::supply(flower_highlight::tokens);
            }
            // What was set without it is set again, and wants again the
            // others it did without.
            served.shelf.retry();
            crate::reflow::forget_short();
            ARRIVED.set(ARRIVED.get() + 1);
            wake();
        });
    }
}

/// Have the module that highlights code do so for `shelf`, by the grammars in
/// `dump`, once it is here: whether it reads them.
async fn highlights(shelf: &Shelf, dump: &[u8]) -> bool {
    while !flower_plugin::ready::<Highlight>() {
        sleep(Duration::from_millis(50)).await;
    }
    shelf.highlight_by(flower_highlight::pieces);
    flower_highlight::prepare(dump.to_vec())
}

fn wake() {
    for f in WAITING.take() {
        let _ = f.call0(&wasm_bindgen::JsValue::NULL);
    }
}

/// Until a font arrives, or fails to, or `most` is past.
async fn news(most: Duration) {
    let ms = most.as_millis().min(i32::MAX as u128) as i32;
    let told = Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
        WAITING.with_borrow_mut(|f| f.push(resolve));
    });
    let _ = JsFuture::from(told).await;
}

/// What `set` makes, made again as the fonts it wants arrive, and at last
/// without those that do not.
pub(crate) async fn setting<T>(mut set: impl FnMut() -> T, is_set: impl Fn(&T) -> bool) -> T {
    let until = Instant::now() + PATIENCE;
    loop {
        let made = set();
        if is_set(&made) || !wanting() {
            return made;
        }
        fetch_wanted();
        let left = until.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            news(left).await;
        } else if let Some(s) = served() {
            s.shelf.wanted().iter().for_each(|f| s.shelf.lose(f));
        }
    }
}

/// Whether a font is still on its way: pages set now may have been set
/// without it.
pub(crate) fn coming() -> bool {
    COMING.with_borrow(|c| !c.is_empty())
}

/// Whether the editor has drawn code plain that the grammars know: they, and
/// what highlights by them, are fetched then, if they are not on their way.
pub(crate) fn editor_wants_syntaxes() -> bool {
    let Some(served) = served() else { return false };
    if !flower_doc::syntax::wants(|lang| served.shelf.highlights(lang)) {
        return false;
    }
    // Asked for, so wanted.
    let _ = served.shelf.read(SYNTAXES);
    fetch_wanted();
    true
}

/// Until what highlights the editor's code is here.
pub(crate) async fn syntaxes() {
    while !flower_doc::syntax::supplied() {
        arrival().await;
    }
}

/// Until a font arrives.
pub(crate) async fn arrival() {
    let before = ARRIVED.get();
    while ARRIVED.get() == before {
        news(Duration::from_secs(3600)).await;
    }
}

/// `job` as a PDF, its fonts fetched first, and what writes it: an error,
/// not a PDF in other faces, if one cannot be.
pub async fn pdf(job: &Job) -> Result<Vec<u8>, String> {
    let until = Instant::now() + PDF_PATIENCE;
    // On its way while the fonts are.
    flower_plugin::ready::<Pdf>();
    let words = || crate::typeset::words(job, false);
    let laid_out = words()?;
    let shelf = loop {
        // One the pages did without is wanted here.
        if let Some(s) = served() {
            s.shelf.retry();
        }
        let laid = crate::typeset::set(job, &laid_out);
        crate::typeset::settle();
        match laid {
            Ok(laid) if !laid.short() => {
                break served().map(|s| &s.shelf).ok_or("the page has no fonts")?;
            }
            Err(e) if !wanting() => return Err(e),
            _ => {}
        }
        fetch_wanted();
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("its fonts could not be fetched".into());
        }
        news(left).await;
    };
    while !flower_plugin::ready::<Pdf>() {
        if Instant::now() >= until {
            return Err("what writes it could not be fetched".into());
        }
        sleep(Duration::from_millis(50)).await;
    }
    loop {
        let ask = Ask::new(words()?, shelf, crate::typeset::today());
        let wanted = match flower_plugin::call::<Pdf>(ask).ok_or("what writes it is gone")?? {
            Written::Pdf(pdf) => return Ok(pdf),
            Written::Wants(files) => files,
        };
        let away = || {
            let given = shelf.given();
            let mut wanted = wanted.clone();
            wanted.retain(|file| !given.iter().any(|(name, _)| name == file));
            wanted
        };
        if away().is_empty() {
            return Err("a font it is set in cannot be read".into());
        }
        // Asked for, so wanted.
        for file in away() {
            let _ = shelf.read(&file);
        }
        fetch_wanted();
        while !away().is_empty() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("its fonts could not be fetched".into());
            }
            news(left).await;
        }
    }
}

/// Until what draws the document's diagrams and its formulas is here, if one
/// was asked for before it was ([`crate::print::job`] asks): whether it is,
/// as a PDF is not written with either as its code for want of it.
pub async fn pictures() -> bool {
    let until = Instant::now() + PDF_PATIENCE;
    while flower_doc_editor::pictures_coming() {
        if Instant::now() >= until {
            return false;
        }
        sleep(Duration::from_millis(50)).await;
    }
    true
}
