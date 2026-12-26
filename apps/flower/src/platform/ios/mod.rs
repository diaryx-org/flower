//! An iPhone or iPad: the app in one window that is the screen, with its
//! documents in a folder of its own.
//!
//! - **One document.** A document opened or made takes the place of the one
//!   shown ([`show`]), which is kept first ([`keep`]): iOS ends an app it has
//!   in the background without asking, so nothing here waits to be saved. A
//!   document is kept too as the app is left. Nothing closes, and nothing
//!   quits.
//! - **The folder** ([`files`]): the app's Documents, which the Files app
//!   shows as On My iPhone ▸ Flower. File ▸ Open lists it. The files are
//!   read and written as the desktop's are (`desktop/document.rs`); Save As
//!   and Export ask only for a name, in the page's own dialog.
//! - [`screen`]: the scene's delegate, and what UIKit alone knows of the
//!   app: that it is being left.
//! - The clipboard is the system's pasteboard, and the settings its user
//!   defaults.
//! - [`spelling`] and [`lookup`]: neither, yet: the desktop's answers.
//!
//! UIKit is asked by message, as Foundation is by objc2's own types: winit
//! links it. What iOS had in the archived app and has not here is the task
//! "What iOS does not do yet".

#[path = "../desktop/document.rs"]
pub mod document;
pub mod files;
#[path = "../desktop/lookup.rs"]
pub mod lookup;
#[path = "../desktop/print.rs"]
pub mod print;
/// File ▸ Open's list, by the name the shared code has for the desktop's.
pub use files as recents;
mod screen;
#[path = "../desktop/spelling.rs"]
pub mod spelling;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use blitz_traits::files::{Accept, FileRequest, FileSource};
use dioxus::html::{Code, Modifiers};
use dioxus_native::winit::window::{WindowAttributes, WindowId};
use flower_doc::{DiskState, Format};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSString, NSURL};
use unit::{Answer, Dialog};

use crate::app::{self, AppEvent};
use crate::page::Page;

/// One document's handle, as the shared code holds it.
pub type DocumentRef = Rc<document::Document>;

/// Run `f` on the handler's next turn.
pub fn later(f: impl FnOnce() + 'static) {
    app::on_turn(f);
}

/// The event loop's own settings: winit's defaults.
pub fn event_loop(_builder: &mut dioxus_native::winit::event_loop::EventLoopBuilder) {}

/// A document window's attributes: any window's.
pub fn document_window(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

/// A window's attributes, any window's: the screen's size, since UIKit
/// would take a desktop's at its word, and shown at once.
pub fn identified(mut attributes: WindowAttributes) -> WindowAttributes {
    attributes.surface_size = None;
    attributes.min_surface_size = None;
    attributes.visible = true;
    attributes
}

/// The page in the window that last had focus, or the one there is.
pub fn main_page() -> Option<WindowId> {
    app::last_focused()
        .filter(|id| app::is_open(*id))
        .or_else(|| app::pages().into_iter().next().map(|p| p.window.id()))
}

/// Before the loop runs, and so before UIKit looks for the scene's delegate
/// by its name.
pub fn start() {
    screen::register();
}

/// The loop is running: the document last open, or the sample.
pub fn launched() {
    screen::observe();
    if !files::last().is_some_and(|p| open_file(&p)) {
        open_sample();
    }
}

/// Show `document` in place of the one shown, which is kept; or, if that
/// cannot be written, leave it where it is, saying why in its status line.
/// Whether it is shown. The new window is made before the old one goes, so
/// there is always one.
fn show(document: DocumentRef) -> bool {
    let shown = app::pages();
    // Each is tried, whether or not another could not be.
    let lost = shown.iter().filter(|page| !keep(page)).count();
    if lost > 0 {
        return false;
    }
    app::post(AppEvent::Show(document));
    app::on_turn(move || {
        for page in shown {
            page.window.set_visible(false);
            app::post(AppEvent::Close(page.window.id()));
        }
    });
    true
}

/// Write what `page` has unsaved: to its document's file, or, for one with
/// none, to a new one in the folder. Where another program changed the file
/// since, to a new one beside it, so that neither's words are lost. Whether
/// nothing is left unsaved.
fn keep(page: &Page) -> bool {
    let Some(document) = page.document() else {
        return true;
    };
    match page.dirty() {
        Some(false) => return true,
        Some(true) => {}
        // The editor has it borrowed: not known, so not to be closed.
        None => return page.is_settings(),
    }
    let path = match document.file() {
        Some(path) => {
            let changed = page
                .with_doc(|d| d.disk_state() == DiskState::Changed)
                .unwrap_or(false);
            if changed { files::free(&path) } else { path }
        }
        None => {
            let extension = document.extension();
            files::free(&files::folder().join(format!("Untitled.{extension}")))
        }
    };
    document.write(page, path);
    page.dirty() == Some(false)
}

/// Keep what every page has unsaved: the app is being left.
fn keep_all() {
    for page in app::pages() {
        keep(&page);
    }
}

/// Open `path` in place of the document shown, if it is not that one.
/// Whether it is shown.
pub fn open_file(path: &Path) -> bool {
    let shown = app::pages().iter().any(|p| {
        p.document()
            .is_some_and(|d| d.file().as_deref() == Some(path))
    });
    if shown {
        return true;
    }
    match document::Document::read(path) {
        Ok(document) => {
            // Noted after the one shown is kept, which notes that.
            let shown = show(document);
            if shown {
                files::note(path);
            }
            shown
        }
        Err(e) => {
            eprintln!("{e}");
            if let Some(p) = main_page().and_then(app::page) {
                p.say(&format!("Open failed: {e}"));
            }
            false
        }
    }
}

/// Open…: none here, where File ▸ Open is the folder's own list.
pub fn open_panel() {}

/// Insert ▸ Image…: the system's document picker for one picture, copied
/// beside the document, since the picker's copy is the system's to delete;
/// `then` the copy, on the handler's turn, if `page` is still open. A
/// document with no file is given one first, to be beside.
pub fn pick_picture(page: &Page, _folder: Option<PathBuf>, then: fn(&Page, PathBuf)) {
    let id = page.window.id();
    let request = FileRequest {
        accept: crate::insert::PICTURES
            .iter()
            .map(|e| Accept::Extension((*e).to_string()))
            .collect(),
        ..FileRequest::default()
    };
    let picked = blitz_shell::choose_files(&page.window, request);
    let token = app::park(move |picked: Option<(String, PathBuf)>| {
        let (Some((name, from)), Some(page)) = (picked, app::page(id)) else {
            return;
        };
        let Some(document) = page.document() else {
            return;
        };
        if document.file().is_none() {
            let new = format!("Untitled.{}", document.extension());
            document.write(&page, files::free(&files::folder().join(new)));
        }
        let folder = document
            .file()
            .and_then(|f| f.parent().map(Path::to_path_buf))
            .unwrap_or_else(files::folder);
        let to = files::free(&folder.join(files::named(&name)));
        let copied = std::fs::copy(&from, &to);
        let _ = std::fs::remove_file(&from);
        match copied {
            // Once the document has been told of its file.
            Ok(_) => app::on_turn(move || {
                if let Some(page) = app::page(id) {
                    then(&page, to);
                }
            }),
            Err(e) => page.say(&format!("Insert Image failed: {e}")),
        }
    });
    tokio::spawn(async move {
        let file = picked.await.and_then(|f| f.into_iter().next());
        let answer = file.and_then(|f| match f.source {
            FileSource::Path(path) => Some((f.name, path)),
            _ => None,
        });
        app::unpark(token, answer);
    });
}

/// Ask what to call a file in the folder, suggesting `name`, for a file of
/// `kind` (its name and extensions), and whether to write over one already
/// called that; `then` its path, on the handler's turn. Nothing if it is
/// cancelled.
pub fn save_dialog(
    name: &str,
    folder: Option<PathBuf>,
    kind: (&'static str, &'static [&'static str]),
    then: impl FnOnce(PathBuf) + 'static,
) {
    let Some(page) = main_page().and_then(app::page) else {
        return;
    };
    let Some(unit) = page.unit() else { return };
    let id = page.window.id();
    let folder = folder.unwrap_or_else(files::folder);
    let dialog = Dialog::new("Save As")
        .field(name, "Name")
        .buttons("Save", "Cancel");
    let mut then = Some(then);
    page.in_scope(|| {
        unit.open_dialog(dialog, move |answer| {
            let Answer::Ok(typed) = answer else { return };
            let Some(name) = files::typed(&typed, kind.1) else {
                return;
            };
            let Some(then) = then.take() else { return };
            let path = folder.join(name);
            app::on_turn(move || over(id, path, then));
        })
    });
}

/// `then` the path, once the reader says so if there is a file there.
fn over(id: WindowId, path: PathBuf, then: impl FnOnce(PathBuf) + 'static) {
    if !path.exists() {
        return then(path);
    }
    let Some(page) = app::page(id) else { return };
    let Some(unit) = page.unit() else { return };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let dialog = Dialog::new(format!("Replace “{name}”?"))
        .message("There is a file of that name already. Replacing it loses what it holds.")
        .buttons("Replace", "Cancel")
        .destructive();
    let mut then = Some((then, path.clone()));
    page.in_scope(|| {
        unit.open_dialog(dialog, move |answer| {
            if let (Answer::Ok(_), Some((then, path))) = (answer, then.take()) {
                app::on_turn(move || then(path));
            }
        })
    });
}

/// File ▸ New: an untitled document of `format`.
pub fn new_document(format: Format) {
    show(document::Document::untitled(format, false));
}

/// Open Sample Document: an untitled Markdown document holding it.
pub fn open_sample() {
    show(document::Document::untitled(Format::Markdown, true));
}

/// iOS ends an app, and an app does not end itself.
pub fn quit() {}

/// Whether the app quits when its last document window closes: never.
pub const QUITS_WITH_LAST_WINDOW: bool = false;

/// The File menu's keys, from a keyboard of keys: whether `code` with
/// `mods` was one, done.
pub fn shortcut(page: &Page, code: &Code, mods: Modifiers) -> bool {
    let Some(c) = crate::menus::file()
        .into_iter()
        .chain(crate::menus::keyed())
        .filter_map(|n| match n {
            crate::menus::Node::Item(_, c) => Some(c),
            _ => None,
        })
        .find(|c| c.shortcut() == Some((*code, mods)))
    else {
        return false;
    };
    app::post(AppEvent::Command(page.window.id(), c));
    true
}

/// Where the app keeps its resources, the sample and its pictures: the
/// bundle, whose files lie beside the binary.
pub fn resources() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

/// The bundled sample document's text.
pub fn sample() -> String {
    std::fs::read_to_string(resources().join("Sample.md"))
        .unwrap_or_else(|_| "# flower\n\nThe sample document is missing from the bundle.\n".into())
}

fn application() -> Retained<AnyObject> {
    // SAFETY: a class method of no arguments, which UIKit answers with the
    // app once `UIApplicationMain` has run, as it has whenever a page or a
    // notification calls here.
    unsafe { msg_send![class!(UIApplication), sharedApplication] }
}

/// Hand a URL to the app the system opens it with. A file has none: another
/// app cannot read this one's.
pub fn open_url(what: &str) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(what)) else {
        return;
    };
    // SAFETY: the arguments are of the types the method takes, and its
    // completion handler may be null.
    unsafe {
        let options: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
        let none = std::ptr::null_mut::<AnyObject>();
        let _: () = msg_send![
            &*application(), openURL: &*url, options: &*options, completionHandler: none
        ];
    }
}

/// The emoji picker is the keyboard's own.
pub fn character_palette() {}

/// Put the soft keyboard away. The next tap on the document raises it.
pub fn lower_keyboard(page: &Page) {
    use dioxus_native::winit::window::ImeRequest;
    let _ = page.window.request_ime_update(ImeRequest::Disable);
}

/// The menus have new items: none to rebuild, since the app's menus are
/// drawn from `menus.rs` each time one opens.
pub fn menus_changed() {}

/// Every font family installed, hidden ones (a leading `.`) aside.
pub fn font_families() -> Vec<String> {
    let mut collection = parley::fontique::Collection::new(parley::fontique::CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    let mut names: Vec<String> = collection
        .family_names()
        .filter(|n| !n.starts_with('.'))
        .map(String::from)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

/// The app's user defaults, by string.
pub mod defaults {
    use objc2_foundation::{NSString, NSUserDefaults};

    /// The value under `key`, as a string: a Bool reads as "0" or "1".
    pub fn string(key: &str) -> Option<String> {
        NSUserDefaults::standardUserDefaults()
            .stringForKey(&NSString::from_str(key))
            .map(|s| s.to_string())
    }

    pub fn set(key: &str, value: &str) {
        // SAFETY: a string is a property list, which is all a default may be.
        unsafe {
            NSUserDefaults::standardUserDefaults()
                .setObject_forKey(Some(&NSString::from_str(value)), &NSString::from_str(key))
        };
    }

    pub fn set_bool(key: &str, value: bool) {
        NSUserDefaults::standardUserDefaults().setBool_forKey(value, &NSString::from_str(key));
    }

    pub fn remove(key: &str) {
        NSUserDefaults::standardUserDefaults().removeObjectForKey(&NSString::from_str(key));
    }
}

/// The general pasteboard, with the HTML flavour beside the text, as the
/// editor publishes both.
pub mod clipboard {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};

    const TEXT: &str = "public.utf8-plain-text";
    const HTML: &str = "public.html";

    fn board() -> Option<Retained<AnyObject>> {
        // SAFETY: a class method of no arguments.
        unsafe { msg_send![class!(UIPasteboard), generalPasteboard] }
    }

    /// One item, in both flavours.
    pub fn write(text: &str, html: Option<&str>) -> Result<(), String> {
        let board = board().ok_or("there is no pasteboard")?;
        let flavours: Vec<(Retained<NSString>, Retained<NSString>)> = std::iter::once((TEXT, text))
            .chain(html.map(|h| (HTML, h)))
            .map(|(k, v)| (NSString::from_str(k), NSString::from_str(v)))
            .collect();
        let keys: Vec<&NSString> = flavours.iter().map(|(k, _)| &**k).collect();
        let values: Vec<&NSString> = flavours.iter().map(|(_, v)| &**v).collect();
        let items = NSArray::from_retained_slice(&[NSDictionary::from_slices(&keys, &values)]);
        // SAFETY: an array of dictionaries from types' names to strings, as
        // the property takes.
        let _: () = unsafe { msg_send![&*board, setItems: &*items] };
        Ok(())
    }

    /// The pasteboard keeps what was copied after the app is gone.
    pub fn release() {}

    pub fn read() -> flower_doc_editor::Clipboard {
        let Some(board) = board() else {
            return flower_doc_editor::Clipboard::default();
        };
        // SAFETY: a property that is a string or nil, and a method that
        // takes a type's name and answers with data or nil.
        let (text, html): (Option<Retained<NSString>>, Option<Retained<NSData>>) = unsafe {
            let html = NSString::from_str(HTML);
            (
                msg_send![&*board, string],
                msg_send![&*board, dataForPasteboardType: &*html],
            )
        };
        flower_doc_editor::Clipboard {
            text: text.map(|s| s.to_string()),
            html: html.and_then(|d| String::from_utf8(d.to_vec()).ok()),
        }
    }
}
