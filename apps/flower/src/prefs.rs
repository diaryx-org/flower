//! Settings: every choice the app keeps (`settings.rs`), in one place: a panel
//! over the window it is asked for from ([`Settings`]), every row a
//! [`unit`](mod@unit) control. A choice is stored at once and every window
//! redraws with it. The toolbar's Aa ▾ is a quicker way to the few changed
//! most.
//!
//! A Mac app runs with no window open, and its Settings… is there still:
//! then, and only then, it is a window of its own (`SettingsPage`).
//!
//! The rows are by what they change. A choice nothing draws with is not
//! among them, though it is stored (`settings.rs`): the body face and the
//! column's width are the editor's own rendering's, and what reads as the
//! document is set by its template.

use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::prelude::*;
use flower_doc_editor::Appearance;
use unit::{Button, Chips, Choice as Pill, Entry, Item, MenuButton, Modal, Select};

use crate::app::{self, AppEvent};
use crate::commands::{Command, Switch};
use crate::page::DocInit;
use crate::platform;
use crate::settings::{Choice, LineSpacing, MONO_FACES, Settings, Template};

/// The panel's width, in CSS pixels, and the size of the window that stands
/// in for it.
const WIDTH: f64 = 520.0;
#[cfg(not(target_arch = "wasm32"))]
pub const SIZE: (f64, f64) = (WIDTH, 600.0);

const CSS: &str = "
.prefs { font-size: 13px; line-height: 1.3; }
.prefs .section { margin: 18px 0 4px; font-size: 12px; font-weight: 600; opacity: 0.65; }
.prefs .section:first-child { margin-top: 0; }
.prefs .prow { display: flex; gap: 12px; margin-top: 8px; }
.prefs .plabel { flex: none; width: 104px; text-align: right; padding-top: 3px; }
.prefs .pcontrols { flex: 1; min-width: 0; }
.prefs .buttons { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
.prefs .other { margin-top: 6px; }
.prefs .foot { display: flex; margin-top: 22px; }
.prefs .grow { flex: 1; }
.prefs-window { padding: 18px 22px; }";

/// Settings, over the page.
#[component]
pub fn SettingsPanel(onclose: EventHandler<()>) -> Element {
    rsx! {
        Modal { open: true, onclose, title: "Settings", width: WIDTH, max_height: 0.9,
            Rows { onclose }
        }
    }
}

/// Settings in a window, where there is no page to be over.
#[cfg(not(target_arch = "wasm32"))]
#[allow(non_snake_case)]
pub fn SettingsPage() -> Element {
    use crate::page::{KeepUnit, Made, unit_appearance};
    let made = use_context::<Made>();
    let id = dioxus_native::use_window().id();
    rsx! {
        // unit's own ground: there is no editor's to leave the page to.
        unit::UnitRoot { keys: unit::Keys::Host, appearance: unit_appearance(app::settings().appearance),
            KeepUnit { cell: made.unit.clone() }
            div { class: "prefs-window",
                Rows { onclose: move |()| app::post(AppEvent::Close(id)) }
            }
        }
    }
}

/// A labelled row.
#[component]
fn Row(label: String, children: Element) -> Element {
    rsx! {
        div { class: "prow",
            span { class: "plabel", "{label}" }
            div { class: "pcontrols", {children} }
        }
    }
}

/// One of a short list of choices, as chips.
#[component]
fn Pick<C: Choice>(label: String, chosen: C, onpick: EventHandler<C>) -> Element {
    rsx! {
        Row { label: "{label}",
            Chips { label: "{label}",
                choices: C::ALL.iter().map(|c| Pill::new(c.label())).collect::<Vec<_>>(),
                on: C::ALL.iter().map(|c| *c == chosen).collect::<Vec<_>>(),
                onpick: move |i: usize| onpick.call(C::ALL[i]),
            }
        }
    }
}

#[component]
fn Rows(onclose: EventHandler<()>) -> Element {
    let mut s = use_signal(app::settings);
    // A choice made: the settings copied, changed and stored — the copy
    // taken first, so no read of the signal is held across its write.
    let mut set = move |change: &dyn Fn(&mut Settings)| {
        let mut next = s.peek().clone();
        change(&mut next);
        s.set(next.clone());
        app::set_settings(next);
    };
    let now = s.read().clone();
    rsx! {
        style { {CSS} }
        div { class: "prefs",
            div { class: "section", "Document" }
            Templates { chosen: now.template.clone(), onclose,
                onpick: move |t: Template| set(&|x| x.template = t.clone()) }
            Pick { label: "Text size", chosen: now.size,
                onpick: move |v| set(&|x| x.size = v) }
            Pick { label: "Paper", chosen: now.paper,
                onpick: move |v| set(&|x| x.paper = v) }
            Row { label: "Line breaks",
                Chips { label: "Line breaks",
                    choices: vec![Pill::new("Reflow"), Pill::new("Preserve in new windows")],
                    on: vec![!now.preserve, now.preserve],
                    onpick: move |i: usize| set(&|x| x.preserve = i == 1),
                }
            }
            div { class: "section", "App" }
            Pick { label: "Appearance", chosen: now.appearance,
                onpick: move |v: Appearance| set(&|x| x.appearance = v) }
            div { class: "section", "Source view" }
            CodeFont { chosen: now.mono.clone(),
                onpick: move |f: String| set(&|x| x.mono = f.clone()) }
            Pick { label: "Line spacing", chosen: now.spacing,
                onpick: move |v: LineSpacing| set(&|x| x.spacing = v) }
            // The system's checker's, where there is one.
            if cfg!(target_os = "macos") {
                div { class: "section", "Spelling" }
                Spelling {}
            }
            div { class: "foot",
                span { class: "grow" }
                Button {
                    onpress: move |_| {
                        crate::settings::forget();
                        set(&|x| *x = Settings::default());
                    },
                    "Restore Defaults"
                }
            }
        }
    }
}

/// The template, and what is done with one: its details in this document,
/// and where others come from.
#[component]
fn Templates(
    chosen: Template,
    onpick: EventHandler<Template>,
    onclose: EventHandler<()>,
) -> Element {
    let all: Vec<_> = crate::templates::all()
        .into_iter()
        .filter_map(|e| Some((Template::parse(&e.key)?, e)))
        .collect();
    let selected = all.iter().position(|(t, _)| *t == chosen);
    let choices: Vec<Pill> = all
        .iter()
        .map(|(_, e)| Pill::new(e.label.clone()))
        .collect();
    // The commands are a document's: a data file's window has none.
    let init = try_use_context::<DocInit>();
    let id = dioxus_native::use_window().id();
    let commands: Vec<(&str, Command)> = vec![
        ("Details…", Command::TemplateDetails),
        #[cfg(not(any(target_os = "ios", target_arch = "wasm32")))]
        ("New…", Command::NewTemplate),
        #[cfg(not(any(target_os = "ios", target_arch = "wasm32")))]
        ("Edit", Command::EditTemplate),
        #[cfg(not(any(target_os = "ios", target_arch = "wasm32")))]
        ("Browse…", Command::BrowseTemplates),
    ];
    let chrome = init
        .as_ref()
        .and_then(|i| i.made.chrome.get())
        .map(|c| c.peek().clone());
    // As chosen here, which the app has by now.
    let app_state = app::app_state();
    rsx! {
        Row { label: "Template",
            Select { choices, selected, label: "Template",
                onpick: move |i: usize| if let Some((t, _)) = all.get(i) { onpick.call(t.clone()) } }
            if init.is_some() {
                div { class: "buttons",
                    for (label, command) in commands {
                        Button { key: "{label}",
                            disabled: !crate::commands::status(&command, chrome.as_ref(), &app_state).enabled,
                            // Each opens a panel, a dialog or a window: in
                            // place of this one.
                            onpress: move |_| {
                                onclose.call(());
                                app::post(AppEvent::Command(id, command.clone()));
                            },
                            "{label}"
                        }
                    }
                }
            }
        }
    }
}

/// The code face: chips for the ones systems ship, where installed, and a
/// menu of every family, grouped by letter so that none runs past the
/// window.
#[component]
fn CodeFont(chosen: String, onpick: EventHandler<String>) -> Element {
    let families = use_hook(|| Rc::new(platform::font_families()));
    // The table's faces in its order — the default always — then a chosen
    // face from elsewhere.
    let mut names: Vec<String> = MONO_FACES
        .iter()
        .enumerate()
        .filter(|(i, (n, _))| *i == 0 || *n == chosen || families.iter().any(|f| f == n))
        .map(|(_, (n, _))| n.to_string())
        .collect();
    if !names.contains(&chosen) {
        names.push(chosen.clone());
    }
    let choices: Vec<Pill> = names
        .iter()
        .map(|n| {
            Pill::new(n.clone()).styled(format!(
                "font-family: {}",
                crate::settings::family(MONO_FACES, n, "monospace")
            ))
        })
        .collect();
    let on: Vec<bool> = names.iter().map(|n| *n == chosen).collect();
    let (others, other_names) = by_letter(&families);
    rsx! {
        Row { label: "Code font",
            Chips { label: "Code font", choices, on,
                onpick: move |i: usize| onpick.call(names[i].clone()) }
            if !others.is_empty() {
                div { class: "other",
                    MenuButton { class: "unit-select", entries: others, height: 22.0,
                        onpick: move |i: usize| onpick.call(other_names[i].clone()),
                        "Other ▾"
                    }
                }
            }
        }
    }
}

/// The spelling checker's switches, which the Edit menu has too.
#[component]
fn Spelling() -> Element {
    let mut on = use_signal(platform::spelling::switches);
    const ALL: [(&str, Switch); 5] = [
        ("Check spelling while typing", Switch::WhileTyping),
        ("Correct spelling automatically", Switch::Correct),
        ("Smart quotes", Switch::Quotes),
        ("Smart dashes", Switch::Dashes),
        ("Text replacement", Switch::Replacement),
    ];
    rsx! {
        for (label, which) in ALL {
            Row { key: "{label}", label: "",
                unit::Checkbox { checked: on.read().contains(&which),
                    onchange: move |_| {
                        platform::spelling::toggle(which);
                        on.set(platform::spelling::switches());
                    },
                    "{label}"
                }
            }
        }
    }
}

/// Every family, in a submenu per first letter: the entries, and the
/// family each item's id names.
fn by_letter(families: &[String]) -> (Vec<Entry>, Vec<String>) {
    let mut groups: BTreeMap<char, Vec<&String>> = BTreeMap::new();
    for f in families {
        let first = f.chars().next().map_or('#', |c| c.to_ascii_uppercase());
        let key = if first.is_ascii_alphabetic() {
            first
        } else {
            '#'
        };
        groups.entry(key).or_default().push(f);
    }
    let mut names = Vec::new();
    let entries = groups
        .into_iter()
        .map(|(letter, fs)| {
            let items = fs
                .into_iter()
                .map(|f| {
                    names.push(f.clone());
                    Item::new(names.len() - 1, f.clone()).into()
                })
                .collect();
            Entry::submenu(letter.to_string(), items)
        })
        .collect();
    (entries, names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_are_grouped_by_their_first_letter() {
        let fs: Vec<String> = ["Avenir", "Arial", "Baskerville", "8bit"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (entries, names) = by_letter(&fs);
        assert_eq!(entries.len(), 3);
        let Entry::Submenu {
            label, entries: a, ..
        } = &entries[1]
        else {
            panic!()
        };
        assert_eq!(label, "A");
        assert_eq!(a.len(), 2);
        assert_eq!(names.len(), 4);
    }
}
