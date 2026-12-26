//! Linux and Windows: no document system, menu bar or spelling service the
//! app can lean on, so it keeps its files itself.
//!
//! - [`document`]: `Document`, a file read and written by the app, which
//!   asks before a window with unsaved changes closes.
//! - [`print`](mod@print): Export as PDF, through the system's save dialog.
//! - [`recents`]: File ▸ Open Recent, the documents last opened or saved.
//! - [`spelling`] and [`lookup`]: neither, yet; each answers as a system
//!   with no checker and no dictionary would.
//!
//! And here: the File menu's commands, which the Mac's menu bar gives the
//! document system, and their keys ([`shortcut`]), since there is no menu
//! bar to own them; the system's Open and Save dialogs, Blitz's
//! (`blitz_shell::choose_paths`, the XDG desktop portal on Linux); the clipboard, through `arboard`; and the settings, in
//! a file under the user's config folder.
//!
//! Only Linux has been run. Windows compiles the same code, untried.

pub mod document;
pub mod lookup;
pub mod print;
pub mod recents;
pub mod spelling;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use blitz_traits::files::{Accept, FileRequest, SaveRequest};
use dioxus::html::{Code, Modifiers};
use dioxus_native::winit::window::{WindowAttributes, WindowId};
use flower_doc::Format;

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

/// A document window's attributes: the window manager's own title bar.
pub fn document_window(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

/// The app's name to the desktop, which every window carries: a Wayland
/// app id, an X11 class. A desktop finds the app's entry
/// (`org.diaryx.flower.desktop`, which `scripts/install-linux.sh` writes) by
/// it, and so the icon for the window in a dock or a switcher.
pub const APP_ID: &str = "org.diaryx.flower";

/// A window's attributes, any window's: named as the app's to the desktop.
pub fn identified(attributes: WindowAttributes) -> WindowAttributes {
    #[cfg(target_os = "linux")]
    {
        use dioxus_native::winit::platform::{wayland, x11};
        let named: Box<dyn dioxus_native::winit::window::PlatformWindowAttributes> =
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                Box::new(wayland::WindowAttributesWayland::default().with_name(APP_ID, ""))
            } else {
                Box::new(x11::WindowAttributesX11::default().with_name(APP_ID, APP_ID))
            };
        attributes.with_platform_attributes(named)
    }
    #[cfg(not(target_os = "linux"))]
    attributes
}

/// The page in the window that last had focus.
pub fn main_page() -> Option<WindowId> {
    app::last_focused().filter(|id| app::is_open(*id))
}

/// Before the loop runs: nothing to set up.
pub fn start() {}

/// The loop is running: open what the command line names, or an untitled
/// document — an app with no window here has nothing to show it is running.
pub fn launched() {
    let mut opened = false;
    if std::env::args().any(|a| a == "--sample") {
        open_sample();
        opened = true;
    }
    for file in std::env::args().skip(1).filter(|a| !a.starts_with('-')) {
        opened |= open_file(Path::new(&file));
    }
    if !opened {
        new_document(Format::Markdown);
    }
}

/// Open `path`: a window of its own, or the one it already has brought
/// forward. Whether a window opened or came forward.
pub fn open_file(path: &Path) -> bool {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let open = app::pages().into_iter().find(|p| {
        p.document()
            .is_some_and(|d| d.file().as_deref() == Some(path.as_path()))
    });
    if let Some(p) = open {
        p.window.focus_window();
        recents::note(&path);
        return true;
    }
    match document::Document::read(&path) {
        Ok(doc) => {
            recents::note(&path);
            app::post(AppEvent::Show(doc));
            true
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

/// File ▸ Open…: the system's open dialog, then each file chosen.
pub fn open_panel() {
    let Some(page) = main_page().and_then(app::page) else {
        return;
    };
    let folder = page
        .document()
        .and_then(|d| d.file())
        .and_then(|f| f.parent().map(Path::to_path_buf));
    let exts = document::TYPES
        .iter()
        .flat_map(|(_, _, e)| e.iter().copied())
        .chain(crate::data::extensions());
    let request = FileRequest {
        multiple: true,
        accept: accept(exts),
        folder,
        title: Some("Open".into()),
        filter_label: Some("Documents and data".into()),
        ..FileRequest::default()
    };
    spawn_dialog(
        "Open",
        blitz_shell::choose_paths(&page.window, request),
        |paths| {
            for p in paths {
                open_file(&p);
            }
        },
    );
}

/// Insert ▸ Image…: the system's open dialog for one picture, from
/// `folder`; `then` the picture chosen, on the handler's turn, if `page` is
/// still open. Nothing if the dialog is cancelled.
pub fn pick_picture(page: &Page, folder: Option<PathBuf>, then: fn(&Page, PathBuf)) {
    let id = page.window.id();
    let request = FileRequest {
        accept: accept(crate::insert::PICTURES.iter().copied()),
        folder,
        title: Some("Insert Image".into()),
        filter_label: Some("Images".into()),
        ..FileRequest::default()
    };
    spawn_dialog(
        "Insert Image",
        blitz_shell::choose_paths(&page.window, request),
        move |paths| {
            if let (Some(path), Some(page)) = (paths.into_iter().next(), app::page(id)) {
                then(&page, path);
            }
        },
    );
}

/// The system's save dialog, suggesting `name` in `folder` for a file of
/// `kind` (its name and extensions); `then` the path chosen, on the
/// handler's turn. Nothing if the dialog is cancelled.
pub fn save_dialog(
    name: &str,
    folder: Option<PathBuf>,
    kind: (&'static str, &'static [&'static str]),
    then: impl FnOnce(PathBuf) + 'static,
) {
    let Some(page) = main_page().and_then(app::page) else {
        return;
    };
    let request = SaveRequest {
        name: name.to_string(),
        folder,
        title: Some("Save".into()),
        accept: accept(kind.1.iter().copied()),
        filter_label: Some(kind.0.into()),
    };
    spawn_dialog(
        "Save",
        blitz_shell::choose_save_path(&page.window, request),
        then,
    );
}

/// Extensions as a picker's types.
fn accept<'a>(exts: impl IntoIterator<Item = &'a str>) -> Vec<Accept> {
    exts.into_iter()
        .map(|e| Accept::Extension(e.to_lowercase()))
        .collect()
}

/// Wait for a dialog off the handler, so the windows keep drawing while it
/// is up, and hand what was chosen to `then` on the handler's turn; nothing
/// for a cancel. Where there was no dialog to ask, the front window says
/// why (`what` failed: …).
fn spawn_dialog<T: Send + 'static>(
    what: &'static str,
    dialog: blitz_shell::Choosing<T>,
    then: impl FnOnce(T) + 'static,
) {
    let token = app::park(
        move |answer: Result<Option<T>, blitz_shell::NoPicker>| match answer {
            Ok(Some(chosen)) => then(chosen),
            Ok(None) => {}
            Err(e) => {
                eprintln!("{what}: {e}");
                if let Some(p) = main_page().and_then(app::page) {
                    p.say(&format!("{what} failed: {e}"));
                }
            }
        },
    );
    tokio::spawn(async move {
        let answer = dialog.await;
        app::unpark(token, answer);
    });
}

/// File ▸ New: an untitled document of `format`.
pub fn new_document(format: Format) {
    app::post(AppEvent::Show(document::Document::untitled(format, false)));
}

/// Help ▸ Open Sample Document: an untitled Markdown document holding it.
pub fn open_sample() {
    app::post(AppEvent::Show(document::Document::untitled(
        Format::Markdown,
        true,
    )));
}

/// File ▸ Quit: each document window asked to close, as its close button
/// would; the app quits when the last has gone.
pub fn quit() {
    for p in app::pages() {
        p.close_requested();
    }
}

/// Whether the app quits when its last document window closes: it does,
/// since without a menu bar nothing would be left to reach it by.
pub const QUITS_WITH_LAST_WINDOW: bool = true;

/// The keys of the commands the Mac's menu bar would answer, and the
/// editor does not: whether `code` with `mods` was one, done.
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
    let id = page.window.id();
    app::post(AppEvent::Command(id, c));
    true
}

/// Where the app keeps its resources — the sample and its pictures, side
/// by side: `resources` beside the binary when installed, the app's own
/// when run from `cargo run`.
pub fn resources() -> PathBuf {
    let installed = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("resources")));
    match installed {
        Some(dir) if dir.join("Sample.md").exists() => dir,
        _ => crate::manifest_dir().join("resources/Media"),
    }
}

/// The bundled sample document's text.
pub fn sample() -> String {
    let dev = crate::manifest_dir().join("resources/Sample.md");
    std::fs::read_to_string(resources().join("Sample.md"))
        .or_else(|_| std::fs::read_to_string(dev))
        .unwrap_or_else(|_| "# flower\n\nThe sample document is missing.\n".into())
}

/// Hand a URL, or a file, to the app the system opens it with.
pub fn open_url(what: &str) {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = std::process::Command::new("xdg-open");
    if let Err(e) = cmd.arg(what).spawn() {
        eprintln!("open {what}: {e}");
    }
}

/// The emoji and symbols picker: the system's own shortcut opens it, where
/// there is one.
pub fn character_palette() {}

/// Put the soft keyboard away. The next tap on the document raises it.
pub fn lower_keyboard(page: &Page) {
    use dioxus_native::winit::window::ImeRequest;
    let _ = page.window.request_ime_update(ImeRequest::Disable);
}

/// The menus have new items: none to rebuild, since the app's menus are
/// drawn from `menus.rs` each time one opens.
pub fn menus_changed() {}

/// Every font family installed.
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

/// The app's settings, in a file: `<config>/flower/settings`, a line per key,
/// the key and its value separated by a tab.
pub mod defaults {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    /// The app's folder under the user's config folder, `<config>/flower`.
    pub fn folder() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("flower"))
    }

    fn file() -> Option<PathBuf> {
        folder().map(|f| f.join("settings"))
    }

    fn load() -> BTreeMap<String, String> {
        let text = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .unwrap_or_default();
        parse(&text)
    }

    fn parse(text: &str) -> BTreeMap<String, String> {
        text.lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn store(map: &BTreeMap<String, String>) {
        let Some(f) = file() else { return };
        let text: String = map
            .iter()
            .map(|(k, v)| format!("{k}\t{}\n", v.replace(['\t', '\n'], " ")))
            .collect();
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&f, text) {
            eprintln!("{}: {e}", f.display());
        }
    }

    /// The value under `key`, as a string: a Bool reads as "0" or "1".
    pub fn string(key: &str) -> Option<String> {
        load().remove(key)
    }

    pub fn set(key: &str, value: &str) {
        let mut map = load();
        map.insert(key.into(), value.into());
        store(&map);
    }

    pub fn set_bool(key: &str, value: bool) {
        set(key, if value { "1" } else { "0" });
    }

    pub fn remove(key: &str) {
        let mut map = load();
        if map.remove(key).is_some() {
            store(&map);
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn a_line_is_a_key_and_its_value() {
            let map =
                super::parse("display.paper\ta4\nbroken line\ndisplay.body\tIowan Old Style\n");
            assert_eq!(map.get("display.paper").map(String::as_str), Some("a4"));
            assert_eq!(
                map.get("display.body").map(String::as_str),
                Some("Iowan Old Style")
            );
            assert_eq!(map.len(), 2);
        }
    }
}

/// The system clipboard, with the HTML flavour beside the text, as the
/// editor publishes both.
///
/// One clipboard for the life of the app: on X11 the copied text is served
/// by the app that owns the selection, and dropping the last
/// `arboard::Clipboard` gives that up — with no clipboard manager to take
/// it, what was copied (or cut, and so gone from the document) would be
/// gone. [`clipboard::release`] hands it over at quit.
pub mod clipboard {
    use std::cell::RefCell;

    thread_local! {
        static BOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
    }

    /// `f` with the app's clipboard, made the first time it is asked for.
    fn with<R>(f: impl FnOnce(&mut arboard::Clipboard) -> R) -> Result<R, String> {
        BOARD.with_borrow_mut(|b| {
            if b.is_none() {
                *b = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
            }
            Ok(f(b.as_mut().expect("made above")))
        })
    }

    pub fn write(text: &str, html: Option<&str>) -> Result<(), String> {
        with(|board| match html {
            Some(html) => board.set_html(html, Some(text)),
            None => board.set_text(text),
        })?
        .map_err(|e| e.to_string())
    }

    pub fn read() -> flower_doc_editor::Clipboard {
        with(|board| flower_doc_editor::Clipboard {
            text: board.get_text().ok(),
            html: board.get().html().ok(),
        })
        .unwrap_or_default()
    }

    /// The app is quitting: give what was copied to a clipboard manager,
    /// where there is one, before the selection's owner goes.
    pub fn release() {
        BOARD.with_borrow_mut(|b| drop(b.take()));
    }
}
