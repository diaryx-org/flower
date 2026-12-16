//! A document in a tab: `Document`, with no file system under it.
//!
//! - **The page remembers.** The document is kept in the browser's
//!   `localStorage` as it changes, half a second after the last edit, under
//!   its name, and the tab opens on what it kept ([`Document::kept`]) — so
//!   a reload loses nothing. Pictures dropped on the page are kept in
//!   memory only, and a reload draws them as chips.
//! - **Save** writes the document to a file the reader picks, through the
//!   browser's save picker where it has one (Chrome, Edge), and to the same
//!   file at every Save after; elsewhere it downloads it. Save As, or a
//!   document that came without a file's handle — dropped, or chosen where
//!   there is no open picker — asks again.
//! - **Open** ([`pick`], [`open`]) takes a document — Markdown, Djot, HTML,
//!   AsciiDoc or XML — or a data file — JSON, YAML, TOML, ZON or figl — by
//!   its extension, in the place of the one shown.
//!
//! The title is the tab's: the file's name, starred while the document has
//! changes no file holds.
//!
//! The pickers (`showSaveFilePicker`, `showOpenFilePicker`) are called by
//! name rather than through `web-sys`, which has them only behind its
//! unstable APIs.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use dioxus_native::winit::window::{Window, WindowId};
use flower_doc::{Doc, Format};
use js_sys::{Array, Function, Object, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

use crate::app::{self, AppEvent};
use crate::page::Page;

/// Where the page keeps the document between visits: its name, a line, and
/// its text.
const KEPT: &str = "flower:document";
/// How long after an edit the page keeps the document.
const KEEP_AFTER: Duration = Duration::from_millis(500);

/// The formats a document is saved in, by their extensions: the first is
/// the one Save As suggests.
pub const TYPES: [(Format, &str, &[&str]); 5] = [
    (Format::Markdown, "Markdown", &["md", "markdown"]),
    (Format::Djot, "Djot", &["dj", "djot"]),
    (Format::Html, "HTML", &["html", "htm"]),
    (Format::Asciidoc, "AsciiDoc", &["adoc", "asciidoc"]),
    (Format::Xml, "XML", &["xml"]),
];

/// What a file is, by its name.
pub enum Kind {
    Document(Format),
    /// A data file, by its extension.
    Data(String),
}

/// What the file called `name` is, if it is one Flower opens.
pub fn kind_of(name: &str) -> Option<Kind> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    if let Some((format, ..)) = TYPES.iter().find(|(_, _, e)| e.contains(&ext.as_str())) {
        return Some(Kind::Document(*format));
    }
    flower_data::format::from_extension(&ext).map(|_| Kind::Data(ext))
}

pub struct Document {
    /// The file's name, once it has one.
    name: RefCell<Option<String>>,
    /// The file the last Save or Open went through a picker to, which the
    /// next Save writes again.
    handle: RefCell<Option<JsValue>>,
    format: Format,
    /// The text it opens on, until the page takes it.
    opened: RefCell<Option<String>>,
    /// The page showing this document, once there is one.
    page: Cell<Option<WindowId>>,
    /// Whether the title shows it dirty.
    dirty: Cell<bool>,
    /// Whether it opens on the sample.
    sample: bool,
    /// A data file's extension, which names its format (`data.rs`); `None`
    /// for a document.
    data: Option<String>,
    /// Whether a timer will keep it.
    keeping: Cell<bool>,
    /// The canvas its page is drawn in, which goes from the page with it.
    #[cfg(not(feature = "dom"))]
    canvas: RefCell<Option<web_sys::HtmlCanvasElement>>,
}

impl Document {
    /// An untitled document of `format`; on the sample, if `sample`.
    pub fn untitled(format: Format, sample: bool) -> Rc<Self> {
        Rc::new(Self {
            name: RefCell::new(None),
            handle: RefCell::new(None),
            format,
            opened: RefCell::new(None),
            page: Cell::new(None),
            dirty: Cell::new(false),
            sample,
            data: None,
            keeping: Cell::new(false),
            #[cfg(not(feature = "dom"))]
            canvas: RefCell::new(None),
        })
    }

    /// The file called `name` holding `text`, picked through `handle` if it
    /// was picked; or why it is not one Flower opens, in a line. A data
    /// file's text has to parse, since its editor holds a tree and not
    /// text.
    pub fn of(name: &str, text: String, handle: Option<JsValue>) -> Result<Rc<Self>, String> {
        let kind = kind_of(name).ok_or_else(|| format!("{name} is not a file Flower opens"))?;
        let (format, data) = match kind {
            Kind::Document(format) => (format, None),
            Kind::Data(ext) => {
                crate::data::model(&text, &ext).map_err(|e| format!("{name}: {e}"))?;
                (Format::Markdown, Some(ext))
            }
        };
        Ok(Rc::new(Self {
            name: RefCell::new(Some(name.to_owned())),
            handle: RefCell::new(handle),
            format,
            opened: RefCell::new(Some(text)),
            page: Cell::new(None),
            dirty: Cell::new(false),
            sample: false,
            data,
            keeping: Cell::new(false),
            #[cfg(not(feature = "dom"))]
            canvas: RefCell::new(None),
        }))
    }

    /// The document the page kept from the last visit, if it kept one. One
    /// kept before it had a name is untitled again.
    pub fn kept() -> Option<Rc<Self>> {
        let stored = storage()?.get_item(KEPT).ok()??;
        let (name, source) = stored.split_once('\n')?;
        let document = Self::of(name, source.to_owned(), None).ok()?;
        if Path::new(name).file_stem().and_then(|s| s.to_str()) == Some("Untitled") {
            *document.name.borrow_mut() = None;
        }
        Some(document)
    }

    /// A data file's extension, which names its format; `None` for a
    /// document.
    pub fn data(&self) -> Option<String> {
        self.data.clone()
    }

    /// A data file's text, the first time its page asks.
    pub fn take_source(&self) -> String {
        self.opened.borrow_mut().take().unwrap_or_default()
    }

    /// The file, if it has one: its name, a tab knowing no folder.
    pub fn file(&self) -> Option<PathBuf> {
        self.name.borrow().as_ref().map(PathBuf::from)
    }

    /// The page showing this document, if it has one yet.
    pub fn page(&self) -> Option<WindowId> {
        self.page.get().filter(|&id| app::is_open(id))
    }

    /// Where the document is, for its pictures' relative paths: beside the
    /// page.
    pub fn path(&self) -> PathBuf {
        PathBuf::from(self.file_name())
    }

    /// The name it is kept and saved under: its file's, or an untitled
    /// one's in its format.
    fn file_name(&self) -> String {
        self.name
            .borrow()
            .clone()
            .unwrap_or_else(|| format!("Untitled.{}", self.kind().1[0]))
    }

    /// The file's name, or "Untitled".
    pub fn title(&self) -> String {
        self.name
            .borrow()
            .clone()
            .unwrap_or_else(|| "Untitled".into())
    }

    /// Its kind of file, as a picker names it, and the extensions it has.
    fn kind(&self) -> (&'static str, &'static [&'static str]) {
        match &self.data {
            Some(ext) => crate::data::TYPES
                .iter()
                .find(|(_, e)| e.contains(&ext.as_str()))
                .copied()
                .unwrap_or(crate::data::TYPES[0]),
            None => TYPES
                .iter()
                .find(|(f, ..)| *f == self.format)
                .map_or(("Markdown", &["md"]), |(_, n, e)| (*n, *e)),
        }
    }

    /// The document as the editor takes it, the first time a page asks: the
    /// text it was opened on, an untitled document's nothing, or the
    /// sample.
    pub fn take_doc(&self) -> Doc {
        let mut doc = match self.opened.borrow_mut().take() {
            Some(text) => self.take_doc_from(text),
            None if self.sample => self.take_doc_from(super::sample()),
            None => self.take_doc_from(String::new()),
        };
        doc.dirty = false;
        // Settings ▸ Preserve line breaks in new windows.
        if app::settings().preserve {
            doc.set_line_flow(flower_doc::LineFlow::Preserve);
        }
        doc
    }

    /// `source` as this document's: its format, and its name.
    pub fn take_doc_from(&self, source: String) -> Doc {
        let mut doc = Doc::from_source(source, self.format)
            .or_else(|_| Doc::from_source(String::new(), self.format))
            .unwrap_or_else(|_| Doc::blank().expect("a blank document"));
        doc.path = self.path();
        doc
    }

    /// The page is made: the tab is this document's, and titled.
    pub fn attach(&self, id: WindowId, window: &dyn Window) {
        self.page.set(Some(id));
        #[cfg(not(feature = "dom"))]
        {
            use dioxus_native::winit::platform::web::WindowExtWeb;
            *self.canvas.borrow_mut() = window.canvas().map(|c| c.clone());
        }
        self.retitle();
        window.focus_window();
        self.keep_later();
    }

    /// Bring its window forward: a tab has the one.
    pub fn show(&self) {}

    /// The editor made an edit: the title says so, and the page keeps it.
    pub fn edited(&self) {
        self.show_dirty(true);
        self.keep_later();
    }

    /// The document is clean again — saved, or undone back to what was:
    /// the title says so.
    pub fn clean(&self) {
        if self.dirty.get() {
            self.keep_later();
        }
        self.show_dirty(false);
    }

    fn show_dirty(&self, dirty: bool) {
        if self.dirty.replace(dirty) != dirty {
            self.retitle();
        }
    }

    /// The tab's title: the name, starred while it has unsaved changes.
    fn retitle(&self) {
        let star = if self.dirty.get() { "*" } else { "" };
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title(&format!("{star}{} — Flower", self.title()));
        }
    }

    /// Keep the document in the page's storage, after a pause: one write
    /// for a run of typing.
    fn keep_later(&self) {
        let Some(id) = self.page() else { return };
        if self.keeping.replace(true) {
            return;
        }
        wasm_bindgen_futures::spawn_local(async move {
            flower_doc_editor::clock::sleep(KEEP_AFTER).await;
            app::on_turn(move || {
                if let Some(page) = app::page(id)
                    && let Some(document) = page.document()
                {
                    document.keeping.set(false);
                    document.keep(&page);
                }
            });
        });
    }

    /// Keep the document as `page` shows it now; if the editor has it
    /// borrowed this instant, after another pause.
    fn keep(&self, page: &Page) {
        let Some(source) = source_of(page) else {
            return self.keep_later();
        };
        if let Some(storage) = storage() {
            let _ = storage.set_item(KEPT, &format!("{}\n{source}", self.file_name()));
        }
    }

    /// ⌘S: write the file it has; ask where first if it has none.
    pub fn save(&self) {
        self.write(false);
    }

    /// ⇧⌘S: ask where, then write there; the document's file is the new
    /// one from then on.
    pub fn save_as(&self) {
        self.write(true);
    }

    /// Write the document: to the file it has, unless `ask` or it has
    /// none, and then to one the reader picks — or, where the browser has
    /// no save picker, as a download.
    fn write(&self, ask: bool) {
        let Some(id) = self.page() else { return };
        let Some(source) = app::page(id).as_deref().and_then(source_of) else {
            return;
        };
        let handle = (!ask).then(|| self.handle.borrow().clone()).flatten();
        let name = self.file_name();
        let kind = self.kind();
        wasm_bindgen_futures::spawn_local(async move {
            let saved = match (handle, picker("showSaveFilePicker")) {
                (Some(handle), _) => write_to(handle, &source).await,
                (None, Some(pick)) => match pick_to_save(&pick, &name, kind).await {
                    Some(handle) => write_to(handle, &source).await,
                    // Cancelled: nothing was saved, and nothing is said.
                    None => return,
                },
                (None, None) => download(&name, &source).then(|| (name.clone(), None)),
            };
            app::on_turn(move || {
                let Some(page) = app::page(id) else { return };
                let Some(document) = page.document() else {
                    return;
                };
                match saved {
                    Some((name, handle)) => document.saved(&page, name, handle, &source),
                    None => page.say("save failed"),
                }
            });
        });
    }

    /// `source` landed in the file called `name`: the document is clean as
    /// of it, unless it was edited while the file was written, and the
    /// file is its own from now on.
    fn saved(&self, page: &Page, name: String, handle: Option<JsValue>, source: &str) {
        let moved = self.name.borrow().as_deref() != Some(name.as_str());
        *self.name.borrow_mut() = Some(name.clone());
        if handle.is_some() {
            *self.handle.borrow_mut() = handle;
        }
        if self.data.is_some() {
            page.with_data(|ed| {
                {
                    let mut m = ed.model();
                    if m.source_snapshot() == source {
                        m.mark_saved();
                    }
                    m.set_status(format!("saved {name}"));
                }
                ed.refresh();
            });
        } else {
            page.with_editor(|ed, _| {
                {
                    let mut d = ed.doc();
                    if d.source == source {
                        d.dirty = false;
                    }
                    d.status = Some(format!("saved {name}"));
                }
                ed.refresh();
            });
        }
        if moved {
            app::post(AppEvent::Moved(page.window.id()));
        }
        self.retitle();
        self.keep(page);
    }

    /// The window came forward: a tab's file is not watched.
    pub fn focused(&self, _page: &Page) {}

    /// File ▸ Close: a tab's document goes when another takes its place
    /// (`super::show`), which asks first; its window just goes.
    pub fn ask_to_close(&self, page: &Page) {
        app::post(AppEvent::Close(page.window.id()));
    }

    /// The window has gone, and its canvas with it: winit leaves one it
    /// added on the page.
    pub fn close(&self) {
        self.page.set(None);
        #[cfg(not(feature = "dom"))]
        if let Some(canvas) = self.canvas.borrow_mut().take() {
            canvas.remove();
        }
    }
}

/// The text `page` shows, as a file would hold it; `None` while the editor
/// has it borrowed.
fn source_of(page: &Page) -> Option<String> {
    match page.data_editor() {
        Some(ed) => Some(ed.model().source_snapshot()),
        None => page.with_doc(|d| d.source.clone()),
    }
}

/// File ▸ Open…: a file the reader picks, shown in the tab.
pub fn pick() {
    let Some(pick) = picker("showOpenFilePicker") else {
        let accept: Vec<String> = extensions().map(|e| format!(".{e}")).collect();
        return choose(&accept.join(","), |file| open(file, None));
    };
    wasm_bindgen_futures::spawn_local(async move {
        let opts = Object::new();
        set(&opts, "types", &types("Documents and data", extensions()));
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(handles) = await_call(&pick, &window.into(), &[opts.into()]).await else {
            return;
        };
        let handle = Array::from(&handles).get(0);
        let Some(file) = await_method(&handle, "getFile", &[]).await else {
            return;
        };
        open(file.unchecked_into(), Some(handle));
    });
}

/// Show `file` in the tab, picked through `handle` if it was; or say why
/// not in the status line of what is shown.
pub fn open(file: web_sys::File, handle: Option<JsValue>) {
    wasm_bindgen_futures::spawn_local(async move {
        let name = file.name();
        let text = JsFuture::from(file.text())
            .await
            .ok()
            .and_then(|t| t.as_string())
            .ok_or_else(|| format!("{name} could not be read"));
        app::on_turn(
            move || match text.and_then(|t| Document::of(&name, t, handle)) {
                Ok(document) => super::show(document),
                Err(e) => {
                    if let Some(page) = super::main_page().and_then(app::page) {
                        page.say(&format!("Open failed: {e}"));
                    }
                }
            },
        );
    });
}

/// A file's bytes.
pub async fn bytes_of(file: &web_sys::File) -> Option<Vec<u8>> {
    let buffer = JsFuture::from(file.array_buffer()).await.ok()?;
    Some(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// The browser's own file chooser, for files whose names end as `accept`
/// lists: `then` the one chosen.
pub fn choose(accept: &str, then: impl FnOnce(web_sys::File) + 'static) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(input) = doc.create_element("input") else {
        return;
    };
    let input: web_sys::HtmlInputElement = input.unchecked_into();
    input.set_type("file");
    input.set_accept(accept);
    let chosen = input.clone();
    let changed = Closure::once_into_js(move || {
        if let Some(file) = chosen.files().and_then(|f| f.get(0)) {
            then(file);
        }
    });
    input.set_onchange(Some(changed.unchecked_ref()));
    input.click();
}

/// Every extension Flower opens: a document's, then a data file's.
fn extensions() -> impl Iterator<Item = &'static str> {
    TYPES
        .iter()
        .flat_map(|(_, _, e)| e.iter().copied())
        .chain(crate::data::extensions())
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// A picker the browser has, by name.
fn picker(name: &str) -> Option<Function> {
    Reflect::get(&web_sys::window()?.into(), &name.into())
        .ok()?
        .dyn_into()
        .ok()
}

/// A picker's file types: one, called `name`, of the extensions given.
fn types(name: &str, extensions: impl Iterator<Item = &'static str>) -> JsValue {
    let accept = Object::new();
    let exts: Array = extensions.map(|e| JsValue::from(format!(".{e}"))).collect();
    set(&accept, "text/plain", &exts);
    let kind = Object::new();
    set(&kind, "description", &name.into());
    set(&kind, "accept", &accept);
    Array::of1(&kind).into()
}

fn set(o: &Object, key: &str, value: &JsValue) {
    let _ = Reflect::set(o, &key.into(), value);
}

async fn await_call(f: &Function, this: &JsValue, args: &[JsValue]) -> Option<JsValue> {
    let promise = f.apply(this, &args.iter().collect()).ok()?;
    JsFuture::from(js_sys::Promise::from(promise)).await.ok()
}

async fn await_method(o: &JsValue, name: &str, args: &[JsValue]) -> Option<JsValue> {
    let f: Function = Reflect::get(o, &name.into()).ok()?.dyn_into().ok()?;
    await_call(&f, o, args).await
}

/// The save picker, suggesting `name` for a file of `kind`: the file's
/// handle, or `None` if the reader cancelled.
async fn pick_to_save(
    pick: &Function,
    name: &str,
    kind: (&'static str, &'static [&'static str]),
) -> Option<JsValue> {
    let opts = Object::new();
    set(&opts, "suggestedName", &name.into());
    set(&opts, "types", &types(kind.0, kind.1.iter().copied()));
    await_call(pick, &web_sys::window()?.into(), &[opts.into()]).await
}

/// Write `source` to the file behind `handle`: its name and the handle,
/// or `None` if the write failed.
async fn write_to(handle: JsValue, source: &str) -> Option<(String, Option<JsValue>)> {
    let writable = await_method(&handle, "createWritable", &[]).await?;
    await_method(&writable, "write", &[source.into()]).await?;
    await_method(&writable, "close", &[]).await?;
    let name = Reflect::get(&handle, &"name".into()).ok()?.as_string()?;
    Some((name, Some(handle)))
}

/// Download `bytes` as a file called `name`, of the type `mime`; `false`
/// if the page could not.
pub fn download_bytes(name: &str, bytes: &JsValue, mime: &str) -> bool {
    let go = || -> Option<()> {
        let doc = web_sys::window()?.document()?;
        let parts = Array::of1(bytes);
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type(mime);
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).ok()?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).ok()?;
        let a: web_sys::HtmlAnchorElement = doc.create_element("a").ok()?.unchecked_into();
        a.set_href(&url);
        a.set_download(name);
        a.click();
        let _ = web_sys::Url::revoke_object_url(&url);
        Some(())
    };
    go().is_some()
}

/// Download `source` as a text file called `name`.
fn download(name: &str, source: &str) -> bool {
    let bytes = js_sys::Uint8Array::from(source.as_bytes());
    download_bytes(name, &bytes.into(), "text/plain;charset=utf-8")
}
