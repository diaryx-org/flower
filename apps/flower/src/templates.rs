//! The templates a document can be set in: twig-export's own; a person's
//! own, a file of settings each in the app's folder of them ([`folder`]);
//! and any installed in its folder of packages ([`packages`]).
//!
//! A person's own is data (`twig_export::data`), with no code in it. It is
//! made from the template in use ([`prompt_new`]) and edited in a window as
//! any data file is, and a document set in it is set again when the file is
//! saved ([`look_again`]).
//!
//! A template is installed from Typst Universe, found in its list
//! (`panels.rs`), by its spec ([`install`]): the package, and every package
//! it imports, fetched once, into the folder; made one twig-export can call
//! by an adapter twig-export writes from its starter; then checked, by
//! setting a sample in each of its layouts. Only one that sets is listed.
//! After that, a document is set offline, the same way every time.
//!
//! An installed template is someone else's code, run over the reader's
//! document. Typst keeps a package to its own files, so it reads nothing of
//! the reader's, and gives it no way to reach the network; and it is set in
//! another process (`typeset.rs`), which a template that loops or eats
//! memory takes down without taking the app.
//!
//! The list itself, and the built-ins, are flower-pages's
//! (`flower_pages::templates`): the app hands it the rest ([`installed`])
//! when it starts (`lib.rs`).

use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::RwLock;

#[cfg(not(target_arch = "wasm32"))]
use twig_export::templates as tx;
use twig_export::templates::Spec;

pub use flower_pages::templates::{Entry, all, entry};

/// The folder templates are installed in, laid out as Typst's own: the
/// app's data folder's `packages`.
pub fn packages() -> PathBuf {
    data_dir().join("packages")
}

/// The folder of the person's own templates, a file each: the app's data
/// folder's `templates`.
#[cfg(not(target_arch = "wasm32"))]
pub fn folder() -> PathBuf {
    data_dir().join("templates")
}

#[cfg(target_vendor = "apple")]
fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Library/Application Support/Flower")
}

#[cfg(not(any(target_vendor = "apple", target_arch = "wasm32")))]
fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default()
        .join("flower")
}

/// A tab has no folder to install a template in.
#[cfg(target_arch = "wasm32")]
fn data_dir() -> PathBuf {
    PathBuf::new()
}

/// A tab has twig-export's own templates, and no others.
#[cfg(target_arch = "wasm32")]
pub fn installed() -> Vec<Entry> {
    Vec::new()
}

#[cfg(not(target_arch = "wasm32"))]
static INSTALLED: RwLock<Option<Vec<Entry>>> = RwLock::new(None);

/// What the form asks for a template of Typst Universe's. Those declare
/// nothing, so it is what every adapter looks for in the frontmatter,
/// under whatever name its template has for it.
#[cfg(not(target_arch = "wasm32"))]
fn said_of_any() -> Vec<flower_pages::templates::Field> {
    [
        ("title", "Title"),
        ("author", "Author"),
        ("date", "Date"),
        ("abstract", "Abstract"),
    ]
    .map(|(key, label)| flower_pages::templates::Field {
        key: key.into(),
        label: label.into(),
        example: None,
    })
    .into()
}

/// The person's own templates, then those installed, each by label, read
/// from their folders the first time asked.
#[cfg(not(target_arch = "wasm32"))]
pub fn installed() -> Vec<Entry> {
    if let Some(found) = INSTALLED.read().ok().and_then(|g| g.clone()) {
        return found;
    }
    let mut found: Vec<Entry> = tx::installed(&packages())
        .into_iter()
        .filter_map(|t| {
            let twig = t.manifest.twig()?;
            Some(Entry {
                key: t.spec.to_string(),
                label: twig.label.clone(),
                reflows: t.manifest.sets("reflow"),
                builtin: false,
                fields: said_of_any(),
            })
        })
        .collect();
    found.extend(tx::data(&folder()).into_iter().map(|(name, _, read)| {
        let key = tx::data_spec(&name);
        // One with a mistake in it is listed still, by its file's name: the
        // document's view says what the mistake is.
        let (label, fields) = read.map_or((name, Vec::new()), |t| (t.label, t.fields));
        Entry {
            key,
            label,
            reflows: true,
            builtin: false,
            fields,
        }
    }));
    found.sort_by(|a, b| {
        (!tx::is_data(&a.key), &a.label, &a.key).cmp(&(!tx::is_data(&b.key), &b.label, &b.key))
    });
    if let Ok(mut g) = INSTALLED.write() {
        *g = Some(found.clone());
    }
    found
}

/// Read the folders again, after an install.
#[cfg(not(target_arch = "wasm32"))]
pub fn reload() {
    if let Ok(mut g) = INSTALLED.write() {
        *g = None;
    }
    crate::menus::changed();
}

/// What the reader gives to install a template: a spec (`@preview/name:1.0.0`),
/// or a bare Universe name with its version (`name:1.0.0`).
pub fn spec_of(text: &str) -> Option<Spec> {
    let text = text.trim();
    Spec::parse(text).or_else(|| Spec::parse(&format!("@preview/{text}")))
}

/// Install the template `spec`: fetch it and what it imports, adapt it if
/// it is a Universe template, and check it sets. Answers the key a setting
/// names it by. Blocks on the network: call it off the UI's thread.
#[cfg(not(target_arch = "wasm32"))]
pub fn install(spec: &Spec) -> Result<String, String> {
    let dir = packages();
    std::fs::create_dir_all(&dir).map_err(|e| format!("making {}: {e}", dir.display()))?;
    twig_export::install::install(spec, &dir, Fetch::new()?).map_err(|e| format!("{e:#}"))?;
    let at = spec.dir_in(&dir);
    let toml = std::fs::read_to_string(at.join("typst.toml")).map_err(|e| e.to_string())?;
    let manifest = tx::Manifest::parse(&toml).map_err(|e| format!("{e:#}"))?;
    // A package that is a twig-export template already is one as it is; a
    // Universe template is called through an adapter.
    let (key, layouts) = match manifest.twig() {
        Some(t) => (spec.to_string(), t.layouts.clone()),
        None => {
            let adapter = twig_export::adapt::adapt(spec, &at).map_err(|e| format!("{e:#}"))?;
            adapter.write(&dir).map_err(|e| format!("{e:#}"))?;
            (adapter.spec.to_string(), vec!["paged".to_owned()])
        }
    };
    let checked = crate::typeset::check(&key, &layouts);
    if let Err(e) = checked {
        if key != spec.to_string() {
            // The adapter is ours to take back; the package stays fetched.
            if let Some(s) = Spec::parse(&key) {
                let _ = std::fs::remove_dir_all(s.dir_in(&dir));
            }
        }
        return Err(format!("{key} does not set a sample document:\n{e}"));
    }
    reload();
    Ok(key)
}

/// The file of the person's own template `key` names, if it names one.
#[cfg(not(target_arch = "wasm32"))]
pub fn file(key: &str) -> Option<PathBuf> {
    let spec = Spec::parse(key).filter(|_| tx::is_data(key))?;
    tx::data_in(&folder(), &spec.name)
}

/// A person's templates changed since they were last read: read them again,
/// and set again what is set in them. Asked when a file of theirs is saved
/// here, and when a window comes forward, by which another program may have
/// written one.
#[cfg(not(target_arch = "wasm32"))]
pub fn look_again() {
    use std::cell::RefCell;
    type Stamp = Vec<(std::ffi::OsString, Option<std::time::SystemTime>, u64)>;
    thread_local! {
        static SEEN: RefCell<Option<Stamp>> = const { RefCell::new(None) };
    }
    let mut now: Stamp = std::fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((e.file_name(), meta.modified().ok(), meta.len()))
        })
        .collect();
    now.sort();
    let before = SEEN.replace(Some(now.clone()));
    if before.is_none_or(|b| b == now) {
        return;
    }
    refreshed();
}

/// Read the templates again, and draw every window by them.
#[cfg(not(target_arch = "wasm32"))]
fn refreshed() {
    reload();
    flower_pages::templates::changed();
    crate::platform::menus_changed();
    crate::app::post(crate::app::AppEvent::SettingsChanged);
}

/// Set documents in the template `key` from now on.
pub fn choose(key: &str) {
    if let Some(template) = crate::settings::Template::parse(key) {
        crate::app::set_settings(crate::settings::Settings {
            template,
            ..crate::app::settings()
        });
    }
}

/// Make a template named `label` in `folder`, a copy of the one `from`
/// names: its file, or a built-in's; Classic's, for a template that is
/// Typst, which has no settings to copy. Answers the new file and its key.
#[cfg(not(target_arch = "wasm32"))]
fn create(folder: &std::path::Path, label: &str, from: &str) -> Result<(PathBuf, String), String> {
    let own = Spec::parse(from)
        .filter(|_| tx::is_data(from))
        .and_then(|s| tx::data_in(folder, &s.name));
    let (text, extension) = match &own {
        Some(path) => (
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?,
            path.extension()
                .and_then(|e| e.to_str())
                .unwrap_or("toml")
                .to_owned(),
        ),
        None => {
            let b = tx::builtin(from)
                .or_else(|| tx::builtin(flower_pages::templates::FALLBACK))
                .ok_or("there is no template to copy")?;
            (b.file.to_owned(), "toml".to_owned())
        }
    };
    let mut model = crate::data::model(&text, &extension)?;
    model.set_value_at(
        &[flower_data::Seg::Key("label".into())],
        fig::Value::Str(label.to_owned()),
    );
    let stem = slug(label);
    let name = (1..)
        .map(|n| match n {
            1 => stem.clone(),
            n => format!("{stem}-{n}"),
        })
        .find(|name| tx::data_in(folder, name).is_none())
        .expect("a name not taken");
    let path = folder.join(format!("{name}.{extension}"));
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&path, model.source_snapshot()))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((path, tx::data_spec(&name)))
}

/// A label as a file's name, and a package's: letters, digits and `-`,
/// starting with a letter.
#[cfg(not(target_arch = "wasm32"))]
fn slug(label: &str) -> String {
    let words: Vec<String> = label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let s = words.join("-");
    if s.starts_with(|c: char| c.is_ascii_alphabetic()) {
        s
    } else if s.is_empty() {
        "template".into()
    } else {
        format!("template-{s}")
    }
}

/// View ▸ Template ▸ New Template…: ask its name, make it from the template
/// in use, set documents in it, and open its settings in a window.
#[cfg(not(target_arch = "wasm32"))]
pub fn prompt_new(page: &crate::page::Page) {
    use unit::{Answer, Dialog};
    let Some(unit) = page.unit() else { return };
    let id = page.window.id();
    let from = crate::app::settings().template.key().to_owned();
    let copied = entry(&from).filter(|e| tx::is_data(&e.key));
    let message = match copied {
        Some(e) => format!(
            "It starts as a copy of {}. Its settings open in a window of their own; \
             save them there, and your document follows.",
            e.label
        ),
        None => "It starts as a copy of Classic: the template you are using is written in \
                 Typst, and has no settings to copy. Its settings open in a window of their \
                 own; save them there, and your document follows."
            .to_owned(),
    };
    let dialog = Dialog::new("New Template")
        .message(message)
        .field("", "My Template")
        .buttons("Create", "Cancel");
    page.in_scope(|| {
        unit.open_dialog(dialog, move |answer| {
            let Answer::Ok(text) = answer else { return };
            let label = match text.trim() {
                "" => "My Template".to_owned(),
                t => t.to_owned(),
            };
            let from = from.clone();
            crate::app::on_turn(move || match create(&folder(), &label, &from) {
                Ok((path, key)) => {
                    refreshed();
                    choose(&key);
                    crate::platform::open_file(&path);
                }
                Err(e) => alert(id, "The Template Was Not Made", e),
            });
        })
    });
}

/// View ▸ Template ▸ Edit Template: the settings of the template in use, one
/// of the person's own, in a window.
#[cfg(not(target_arch = "wasm32"))]
pub fn edit() {
    if let Some(path) = file(crate::app::settings().template.key()) {
        crate::platform::open_file(&path);
    }
}

/// A notice in the window `id`.
#[cfg(not(target_arch = "wasm32"))]
fn alert(id: dioxus_native::winit::window::WindowId, title: &str, message: String) {
    let Some(page) = crate::app::page(id) else {
        return;
    };
    let Some(unit) = page.unit() else { return };
    let dialog = unit::Dialog::new(title).message(message).alert("OK");
    page.in_scope(|| unit.open_dialog(dialog, |_| {}));
}

/// The templates on Typst Universe that this Typst sets, fetched: its index,
/// read. Blocks on the network: call it off the UI's thread.
#[cfg(not(target_arch = "wasm32"))]
pub fn universe() -> Result<Vec<twig_export::universe::Listing>, String> {
    let response = Fetch::new()?
        .0
        .get(twig_export::universe::INDEX)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .map_err(|e| e.to_string())?;
    twig_export::universe::templates(&response).map_err(|e| format!("{e:#}"))
}

/// What fetches a package: the app's HTTP client.
#[cfg(not(target_arch = "wasm32"))]
struct Fetch(reqwest::blocking::Client);

#[cfg(not(target_arch = "wasm32"))]
impl Fetch {
    fn new() -> Result<Fetch, String> {
        reqwest::blocking::Client::builder()
            .user_agent(concat!("Flower/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map(Fetch)
            .map_err(|e| e.to_string())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl twig_export::install::Downloader for Fetch {
    fn stream(
        &self,
        _key: &dyn std::any::Any,
        url: &str,
    ) -> std::io::Result<(Option<usize>, Box<dyn std::io::Read>)> {
        let response = self.0.get(url).send().map_err(std::io::Error::other)?;
        match response.status() {
            s if s == reqwest::StatusCode::NOT_FOUND => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                url.to_owned(),
            )),
            s if !s.is_success() => Err(std::io::Error::other(format!("{url}: {s}"))),
            _ => {
                let len = response.content_length().map(|l| l as usize);
                Ok((len, Box::new(response)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_universe_name_is_given_its_namespace() {
        assert_eq!(
            spec_of(" charged-ieee:0.1.4 ")
                .map(|s| s.to_string())
                .as_deref(),
            Some("@preview/charged-ieee:0.1.4")
        );
        assert_eq!(
            spec_of("@local/x:1.0.0").map(|s| s.to_string()).as_deref(),
            Some("@local/x:1.0.0")
        );
        assert_eq!(spec_of("charged-ieee"), None);
    }

    #[test]
    fn a_new_template_is_a_copy_under_its_own_name() {
        let dir = std::env::temp_dir().join(format!("flower-new-template-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (path, key) = create(&dir, "Ms. Finch's “Essays”", "mla").unwrap();
        assert_eq!(path, dir.join("ms-finch-s-essays.toml"));
        assert_eq!(key, "@data/ms-finch-s-essays:0.1.0");
        let made = tx::read_data(&path).unwrap();
        assert_eq!(made.label, "Ms. Finch's “Essays”");
        // All else is as it was, its comments too.
        let was = tx::builtin("mla").unwrap();
        assert_eq!(made.fields, was.data().fields);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text.lines().skip(1).collect::<Vec<_>>(),
            was.file.lines().skip(1).collect::<Vec<_>>()
        );
        // The same name again is another file; a copy of a copy, a copy.
        let (_, second) = create(&dir, "Ms Finch s Essays", &key).unwrap();
        assert_eq!(second, "@data/ms-finch-s-essays-2:0.1.0");
        // A Typst template has no settings to copy.
        let (path, key) = create(&dir, "2027", "@adapted/x:1.0.0").unwrap();
        assert_eq!(key, "@data/template-2027:0.1.0");
        assert!(std::fs::read_to_string(path).unwrap().contains("[screen]"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
