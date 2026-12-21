//! The panels a template puts over a document's window: what it asks of the
//! document ([`Details`]), written into the frontmatter for the person, and
//! Typst Universe's templates, searched and installed ([`Universe`]).

use dioxus::prelude::*;
use unit::{Callout, Modal, TextField, Tone};

use crate::app;
use crate::page::DocInit;

/// Which panel is up. All but Settings are a document's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Settings,
    Details,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Universe,
}

const CSS: &str = "
.panel-form { display: flex; flex-direction: column; gap: 12px; }
.panel-note { font-size: 12px; opacity: 0.7; line-height: 1.4; }
.universe { display: flex; flex-direction: column; gap: 10px; }
.universe-list { height: 380px; overflow-y: auto; }
.universe-row { display: flex; align-items: center; gap: 12px; padding: 9px 4px;
                border-bottom: 1px solid var(--field-border); }
.universe-what { flex: 1; min-width: 0; }
.universe-name { font-weight: 600; }
.universe-about { font-size: 12px; line-height: 1.35; margin: 2px 0; }
.universe-by { font-size: 11px; opacity: 0.6; }
";

/// Give the keys to the first field in a panel that has just come up. In a
/// browser the field's own `autofocus` does; Blitz's is a feature of a crate
/// Flower builds in common with other apps, and theirs is without it.
fn focus_first(e: &MountedEvent) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(node) = e.data().downcast::<dioxus_native::NodeHandle>() {
        let mut doc = node.doc_mut();
        if let Ok(Some(field)) = doc.query_selector_in(node.node_id(), "input") {
            doc.set_focus_to(field);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = e;
}

#[component]
pub fn Panels(panel: Signal<Option<Panel>>) -> Element {
    let onclose = move |()| panel.clone().set(None);
    rsx! {
        style { {CSS} }
        match panel() {
            Some(Panel::Settings) => rsx! { crate::prefs::SettingsPanel { onclose } },
            Some(Panel::Details) => rsx! { Details { onclose } },
            #[cfg(not(target_arch = "wasm32"))]
            Some(Panel::Universe) => rsx! { Universe { onclose } },
            _ => rsx! {},
        }
    }
}

/// What the template in use asks of a document, a field each, as its
/// frontmatter has it now. Done writes what was changed, as one edit.
#[component]
fn Details(onclose: EventHandler<()>) -> Element {
    let init = use_context::<DocInit>();
    let entry = use_hook(|| crate::templates::entry(app::settings().template.key()));
    let fields = entry.as_ref().map(|e| e.fields.clone()).unwrap_or_default();
    let label = entry.map(|e| e.label).unwrap_or_default();
    let before = use_hook(|| {
        let keys: Vec<String> = fields.iter().map(|f| f.key.clone()).collect();
        let doc = init.doc.borrow();
        crate::front::said(&doc.source, &keys)
    });
    let mut values = use_signal(|| before.clone().unwrap_or_default());
    let mut failed = use_signal(|| before.clone().err());
    let id = dioxus_native::use_window().id();
    let done = {
        let keys: Vec<String> = fields.iter().map(|f| f.key.clone()).collect();
        let before = before.clone();
        move |()| {
            let Ok(before) = &before else { return };
            let changed: Vec<(String, String)> = keys
                .iter()
                .zip(before.iter().zip(values.peek().iter()))
                .filter(|(_, (was, now))| *was != now.trim())
                .map(|(k, (_, now))| (k.clone(), now.trim().to_owned()))
                .collect();
            let next = crate::front::saying(&init.doc.borrow().source, &changed);
            match next {
                Ok(next) => {
                    onclose.call(());
                    app::on_turn(move || {
                        if let Some(page) = app::page(id) {
                            page.with_editor(|ed, _| {
                                ed.doc().replace_source(&next);
                                ed.refresh();
                            });
                        }
                    });
                }
                Err(e) => failed.set(Some(e)),
            }
        }
    };
    rsx! {
        Modal { open: true, onclose, title: "{label}", cancel: "Cancel", done: "Done",
                ondone: done.clone(), max_height: 0.9,
            div { class: "panel-form", onmounted: move |e| focus_first(&e),
                if let Some(e) = failed() {
                    Callout { tone: Tone::Danger, "{e}" }
                }
                for (i, field) in fields.into_iter().enumerate() {
                    TextField {
                        key: "{field.key}",
                        label: "{field.label}",
                        value: values.read().get(i).cloned().unwrap_or_default(),
                        placeholder: field.example.unwrap_or_default(),
                        autofocus: i == 0,
                        disabled: before.is_err(),
                        oninput: move |t| if let Some(v) = values.write().get_mut(i) { *v = t },
                        onsubmit: { let mut done = done.clone(); move |_| done(()) },
                    }
                }
                div { class: "panel-note",
                    "Kept in this document's frontmatter. What you leave blank is left out."
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
use universe::Universe;

#[cfg(not(target_arch = "wasm32"))]
mod universe {
    use std::cell::RefCell;
    use std::rc::Rc;

    use twig_export::templates::Spec;
    use twig_export::universe::{Listing, search};
    use unit::{Button, SearchField};

    use super::*;

    /// The most rows drawn: past them, a longer search says more.
    const ROWS: usize = 60;

    thread_local! {
        /// Universe's list, once fetched, for as long as the app runs.
        static LIST: RefCell<Option<Rc<Vec<Listing>>>> = const { RefCell::new(None) };
    }

    /// Where the list is.
    #[derive(Clone)]
    enum Found {
        Fetching,
        Failed(String),
        Here(Rc<Vec<Listing>>),
    }

    /// Fetch the list on a thread of its own, and put it in `found`.
    fn fetch(id: dioxus_native::winit::window::WindowId, found: Signal<Found>) {
        let token = app::park(move |got: Result<Vec<Listing>, String>| {
            let now = match got {
                Ok(list) => {
                    let list = Rc::new(list);
                    LIST.set(Some(Rc::clone(&list)));
                    Found::Here(list)
                }
                Err(e) => Found::Failed(e),
            };
            tell(id, found, now);
        });
        std::thread::spawn(move || app::unpark(token, crate::templates::universe()));
    }

    /// Set a signal of the panel's from outside its page, if both are still
    /// there: the panel may have been closed since.
    fn tell<T: 'static>(
        id: dioxus_native::winit::window::WindowId,
        mut signal: Signal<T>,
        value: T,
    ) {
        if let Some(page) = app::page(id) {
            page.in_scope(|| {
                if let Ok(mut s) = signal.try_write() {
                    *s = value;
                }
            });
        }
    }

    /// The key a Universe template is set by once it is installed.
    fn installed(spec: &Spec) -> Option<String> {
        let adapted = Spec {
            namespace: twig_export::adapt::NAMESPACE.into(),
            ..spec.clone()
        };
        [adapted, spec.clone()]
            .iter()
            .map(Spec::to_string)
            .find(|key| crate::templates::entry(key).is_some())
    }

    /// Typst Universe's templates, by a search of them, each installed and
    /// chosen by its button.
    #[component]
    pub fn Universe(onclose: EventHandler<()>) -> Element {
        let id = dioxus_native::use_window().id();
        let mut query = use_signal(String::new);
        let mut found = use_signal(|| match LIST.with_borrow(Clone::clone) {
            Some(list) => Found::Here(list),
            None => Found::Fetching,
        });
        // The template being installed, and the last that would not be, with
        // why.
        let mut installing = use_signal(|| None::<Spec>);
        let mut refused = use_signal(|| None::<(Spec, String)>);
        use_hook(|| {
            if matches!(*found.peek(), Found::Fetching) {
                fetch(id, found);
            }
        });
        let install = move |spec: Spec| {
            if installing.peek().is_some() {
                return;
            }
            refused.set(None);
            if let Some(key) = installed(&spec) {
                onclose.call(());
                app::on_turn(move || crate::templates::choose(&key));
                return;
            }
            installing.set(Some(spec.clone()));
            let asked = spec.clone();
            let token = app::park(move |done: Result<String, String>| {
                tell(id, installing, None);
                match done {
                    Ok(key) => {
                        crate::platform::menus_changed();
                        crate::templates::choose(&key);
                        // The panel, unless it was closed and is another.
                        if let Some(page) = app::page(id) {
                            page.in_scope(|| {
                                if installing.try_peek().is_ok() {
                                    onclose.call(());
                                }
                            });
                            let label =
                                crate::templates::entry(&key).map_or(key.clone(), |e| e.label);
                            page.say(&format!("{label} is installed, and in use"));
                        }
                    }
                    Err(e) => tell(id, refused, Some((asked, e))),
                }
            });
            std::thread::spawn(move || app::unpark(token, crate::templates::install(&spec)));
        };
        // A template's name and version, typed whole, is that template,
        // whatever the list says or whether there is one.
        let typed = crate::templates::spec_of(&query.read());
        let body = match &*found.read() {
            Found::Fetching => rsx! { div { class: "panel-note", "Fetching the list…" } },
            Found::Failed(e) => rsx! {
                Callout { tone: Tone::Danger, title: "The list could not be fetched",
                          action: "Try Again",
                          onaction: move |()| { found.set(Found::Fetching); fetch(id, found); },
                    "{e}"
                }
            },
            Found::Here(list) => {
                let matches = search(list, &query.read());
                let count = matches.len();
                let rows: Vec<Listing> = matches.into_iter().take(ROWS).cloned().collect();
                rsx! {
                    for l in rows {
                        Row { key: "{l.spec}", listing: l.clone(), installing: installing(),
                              onpress: { let mut install = install; move |()| install(l.spec.clone()) } }
                    }
                    if count == 0 && typed.is_none() {
                        div { class: "panel-note", "No template has all of those words." }
                    }
                    if count > ROWS {
                        div { class: "panel-note", "{count - ROWS} more: search for one by name or kind." }
                    }
                }
            }
        };
        rsx! {
            Modal { open: true, onclose, title: "Browse Templates", width: 620.0, max_height: 0.95,
                div { class: "universe", onmounted: move |e| focus_first(&e),
                    SearchField { value: query(), autofocus: true, label: "Search templates",
                                  placeholder: "Search Typst Universe: thesis, IEEE, résumé",
                                  oninput: move |t| query.set(t) }
                    if let Some((spec, why)) = refused() {
                        Callout { tone: Tone::Warning, title: "{spec.name} does not fit",
                                  ondismiss: move |()| refused.set(None),
                            "{reason(&why)}"
                        }
                    }
                    div { class: "universe-list",
                        if let Some(spec) = typed {
                            Row { listing: None, spec: spec.clone(), installing: installing(),
                                  onpress: { let mut install = install; move |()| install(spec.clone()) } }
                        }
                        {body}
                    }
                    div { class: "panel-note",
                        "Written by others for Typst. Flower fits each to your document as it installs it, and some do not fit. They set paper; the Reflow view stays in Classic."
                    }
                }
            }
        }
    }

    /// Why a template was not installed, in a line or two: what Typst said
    /// first, without where in the template it said it.
    fn reason(why: &str) -> String {
        let said = why
            .lines()
            .map(str::trim)
            .find_map(|l| l.strip_prefix("- "))
            .unwrap_or(why.lines().next().unwrap_or(why));
        let said: String = said.chars().take(240).collect();
        if why.contains("does not set a sample document") {
            format!("It needs something an ordinary document does not give it. Typst said: {said}")
        } else {
            said
        }
    }

    /// A template in the list: what it is, and the button that installs it,
    /// or sets the document in it.
    #[component]
    fn Row(
        listing: Option<Listing>,
        spec: Option<Spec>,
        installing: Option<Spec>,
        onpress: EventHandler<()>,
    ) -> Element {
        let Some(spec) = spec.or(listing.as_ref().map(|l| l.spec.clone())) else {
            return rsx! {};
        };
        let (a, b, c) = spec.version;
        let by = listing.as_ref().map(|l| {
            [
                l.categories.join(", "),
                l.authors.first().cloned().unwrap_or_default(),
                format!("{a}.{b}.{c}"),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
        });
        let label = if installing.as_ref() == Some(&spec) {
            "Installing…"
        } else if installed(&spec).is_some() {
            "Use"
        } else {
            "Install"
        };
        rsx! {
            div { class: "universe-row",
                div { class: "universe-what",
                    div { class: "universe-name", "{spec.name}" }
                    if let Some(l) = &listing {
                        div { class: "universe-about", "{l.description}" }
                    }
                    div { class: "universe-by", {by.unwrap_or(format!("{a}.{b}.{c}"))} }
                }
                Button { disabled: installing.is_some(),
                         onpress: move |_| onpress.call(()), "{label}" }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_refusal_says_what_typst_said_and_not_where() {
            let why = "@adapted/x:1.0.0 does not set a sample document:\n\
                       @adapted/x:1.0.0, paged: typst failed to compile the generated document:\n  \
                       - assertion failed: Missing 'degree'.\n    in @preview/x:1.0.0/lib.typ:24";
            let said = reason(why);
            assert!(
                said.ends_with("Typst said: assertion failed: Missing 'degree'."),
                "{said}"
            );
            assert_eq!(reason("no network"), "no network");
        }
    }
}
