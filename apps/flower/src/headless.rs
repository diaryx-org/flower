//! Pages laid out by Blitz with no window, for tests: a page's markup is
//! built, polled and laid out as a window's would be, so what breaks Blitz's
//! layout breaks here, in a test, rather than in the app under a reader.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::Arc;
use std::task::{Context, Waker};

use blitz_dom::DocumentConfig;
use blitz_shell::BlitzShellProvider;
use blitz_traits::shell::{ColorScheme, Viewport};
use dioxus::prelude::*;
use dioxus_native::DioxusDocument;
use dioxus_native::winit::window::Window;
use dioxus_vdom::{ScopeId, VirtualDom};
use unit::Unit;

use crate::offscreen::HostedWindow;

/// A page of `root`, `width` × `height` CSS pixels, built and laid out.
pub fn page(root: fn() -> Element, width: f64, height: f64) -> DioxusDocument {
    page_with(root, width, height, DocumentConfig::default())
}

/// [`page`], made with `config`: a test's own fetches, say.
pub fn page_with(
    root: fn() -> Element,
    width: f64,
    height: f64,
    config: DocumentConfig,
) -> DioxusDocument {
    let window = Arc::new(HostedWindow::new(
        NonNull::dangling(),
        width,
        height,
        1.0,
        false,
    ));
    let as_dyn: Arc<dyn Window> = window.clone();
    let proxy = crate::app::proxy();
    let vdom = VirtualDom::new(root);
    let mut document = DioxusDocument::new(vdom, config);
    {
        let w = as_dyn.clone();
        document
            .vdom
            .in_scope(ScopeId::ROOT, move || provide_context(w));
    }
    {
        let size = window.surface_size();
        let mut inner = document.inner.borrow_mut();
        inner.set_viewport(Viewport::new(
            size.width,
            size.height,
            1.0,
            ColorScheme::Light,
        ));
        let id = inner.id();
        inner.set_shell_provider(Arc::new(BlitzShellProvider::new(as_dyn, proxy, id)));
    }
    document.initial_build();
    settle(&mut document);
    document
}

/// Poll the page and lay it out, as a window's turn and its next frame do.
pub fn settle(document: &mut DioxusDocument) {
    for _ in 0..3 {
        blitz_dom::Document::poll(document, Some(Context::from_waker(Waker::noop())));
        document.inner.borrow_mut().resolve(0.0);
    }
}

thread_local! {
    /// The [`Unit`] the last page made, for a test to open its menus.
    pub static UNIT: RefCell<Option<Unit>> = const { RefCell::new(None) };
}

#[cfg(test)]
mod tests {
    use unit::{Dialog, Entry, Item, Keys, UnitRoot, use_unit};

    use super::*;

    #[allow(non_snake_case)]
    fn UnitPage() -> Element {
        rsx! {
            UnitRoot { keys: Keys::Host,
                Keep {}
                div { style: "height: 40px", "a toolbar" }
                p { "Some text under it." }
            }
        }
    }

    #[allow(non_snake_case)]
    fn Keep() -> Element {
        let unit = use_unit();
        use_hook(|| UNIT.with_borrow_mut(|u| *u = Some(unit)));
        rsx! {}
    }

    fn entries() -> Vec<Entry> {
        vec![
            Item::new(0, "Body").shortcut("⌃0").into(),
            Item::new(1, "Heading 1").checked(true).into(),
            Entry::Separator,
            Entry::submenu("More", vec![Item::new(2, "Verse").into()]),
        ]
    }

    fn unit() -> Unit {
        UNIT.with_borrow(|u| u.expect("the page made its unit"))
    }

    #[test]
    fn a_menu_opens_closes_and_opens_again_without_breaking_layout() {
        let mut doc = page(UnitPage, 600.0, 400.0);
        let rt = doc.vdom.runtime();
        for _ in 0..3 {
            rt.in_scope(ScopeId::ROOT, || {
                let l = unit();
                l.set_viewport(600.0, 400.0);
                l.open_menu(entries(), (20.0, 40.0), 26.0, |_| {});
            });
            settle(&mut doc);
            rt.in_scope(ScopeId::ROOT, || unit().close());
            settle(&mut doc);
        }
    }

    #[test]
    fn a_dialog_opens_and_closes_without_breaking_layout() {
        let mut doc = page(UnitPage, 600.0, 400.0);
        let rt = doc.vdom.runtime();
        rt.in_scope(ScopeId::ROOT, || {
            unit().open_dialog(Dialog::new("Link").field("x", "https://"), |_| {})
        });
        settle(&mut doc);
        rt.in_scope(ScopeId::ROOT, || unit().close());
        settle(&mut doc);
    }
}

/// Blitz's, not flower's: a box shown (`display: none` to `block`) in the
/// same frame as rows arrive in an absolutely positioned child of it lays
/// out, and so does the next frame. It holds only because the Blitz fork's
/// `leaf` branch has a removed node forgotten by its layout parent: a freed
/// node left in the layout tree panics every layout after it, and an overlay
/// could not be hidden.
#[cfg(test)]
mod blitz {
    use super::*;

    thread_local! {
        static STEP: RefCell<Option<Signal<u32>>> = const { RefCell::new(None) };
    }

    #[allow(non_snake_case)]
    fn Overlay() -> Element {
        let n = use_signal(|| 0u32);
        use_hook(|| STEP.with_borrow_mut(|x| *x = Some(n)));
        let open = n() % 2 == 1;
        let d = if open { "block" } else { "none" };
        let rows = if open { 3 } else { 0 };
        rsx! {
            div { "page" }
            div { style: "position: fixed; left: 0; top: 0; right: 0; bottom: 0; display: {d}",
                div { style: "position: absolute; left: 10px; top: 10px",
                    for i in 0..rows { div { style: "display: flex", span { "item {i}" } } }
                }
            }
        }
    }

    #[test]
    fn showing_a_box_as_rows_arrive_in_its_absolute_child_lays_out() {
        let mut doc = page(Overlay, 600.0, 400.0);
        let rt = doc.vdom.runtime();
        for n in 1..4 {
            rt.in_scope(ScopeId::ROOT, || {
                let mut s = STEP.with_borrow(|s| s.unwrap());
                s.set(n);
            });
            settle(&mut doc);
        }
    }

    thread_local! {
        static PICTURE: RefCell<Option<Signal<&'static str>>> = const { RefCell::new(None) };
    }

    #[allow(non_snake_case)]
    fn OnePiece() -> Element {
        let svg = use_signal(|| WIDE);
        use_hook(|| PICTURE.with_borrow_mut(|p| *p = Some(svg)));
        let url = flower_pages::data_url(svg());
        rsx! {
            style { {flower_pages::CSS} }
            div { class: "pages",
                img { id: "piece", class: "piece", src: "{url}", alt: "",
                    style: "left: 0px; top: 0px; width: 200px" }
            }
        }
    }

    const WIDE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="20" viewBox="0 0 100 20"></svg>"#;
    const TALL: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40" viewBox="0 0 100 40"></svg>"#;

    /// The window's fetches, but for those asked for while it is shut,
    /// which wait until it is opened: a test decides when a picture lands.
    struct Gate {
        inner: Arc<dyn blitz_traits::net::NetProvider>,
        held: std::sync::Mutex<Option<Vec<Held>>>,
    }

    type Held = (
        usize,
        blitz_traits::net::Request,
        Box<dyn blitz_traits::net::NetHandler>,
    );

    impl Gate {
        fn shut(&self) {
            *self.held.lock().unwrap() = Some(Vec::new());
        }

        /// Send what waited, and say how many there were.
        fn open(&self) -> usize {
            let held = self.held.lock().unwrap().take().unwrap_or_default();
            let n = held.len();
            for (doc, request, handler) in held {
                self.inner.fetch(doc, request, handler);
            }
            n
        }
    }

    impl blitz_traits::net::NetProvider for Gate {
        fn fetch(
            &self,
            doc: usize,
            request: blitz_traits::net::Request,
            handler: Box<dyn blitz_traits::net::NetHandler>,
        ) {
            let mut held = self.held.lock().unwrap();
            match held.as_mut() {
                Some(held) => held.push((doc, request, handler)),
                None => {
                    drop(held);
                    self.inner.fetch(doc, request, handler);
                }
            }
        }
    }

    /// A piece's box is as high as the picture it draws: a node given a
    /// taller picture keeps the old one's height, not stretching it, until
    /// the new one is loaded.
    #[test]
    fn a_piece_keeps_its_pictures_shape_until_the_next_is_loaded() {
        let (net, _) = crate::app::net(Arc::new(|_| {}));
        let gate = Arc::new(Gate {
            inner: net,
            held: std::sync::Mutex::new(None),
        });
        let config = blitz_dom::DocumentConfig {
            net_provider: Some(gate.clone()),
            ..Default::default()
        };
        let mut doc = page_with(OnePiece, 600.0, 400.0, config);
        let height = |doc: &mut dioxus_native::DioxusDocument| {
            let inner = doc.inner.borrow();
            let id = inner.get_element_by_id("piece").expect("the piece");
            inner.get_node(id).unwrap().final_layout().size.height
        };
        let wait = |doc: &mut dioxus_native::DioxusDocument, want: f32| {
            let start = std::time::Instant::now();
            while height(doc) != want && start.elapsed().as_secs() < 5 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                settle(doc);
            }
            height(doc)
        };
        assert_eq!(wait(&mut doc, 40.0), 40.0);
        // The new picture is held until the old one's height is checked:
        // loaded on its own thread, it could otherwise land first.
        gate.shut();
        let rt = doc.vdom.runtime();
        rt.in_scope(dioxus_vdom::ScopeId::ROOT, || {
            PICTURE.with_borrow(|p| p.unwrap()).set(TALL);
        });
        // Rendered, its new picture not yet loaded: the old one's height.
        blitz_dom::Document::poll(
            &mut doc,
            Some(std::task::Context::from_waker(std::task::Waker::noop())),
        );
        doc.inner.borrow_mut().resolve(0.0);
        assert_eq!(height(&mut doc), 40.0);
        assert_eq!(gate.open(), 1, "the new picture was asked for and held");
        assert_eq!(wait(&mut doc, 80.0), 80.0);
    }
}

/// Two editors drawn at once, one slid over the other, as two pages are
/// while the reader goes from one to the other.
#[cfg(test)]
mod two {
    use dioxus::html::{Code, Key, Modifiers};
    use flower_doc::Doc;
    use flower_doc_editor::{Bounds, Editor, Host, Look, TEXT_ID, use_editor};

    use super::*;

    thread_local! {
        static EDITORS: RefCell<Vec<Editor>> = const { RefCell::new(Vec::new()) };
        static ASIDE: RefCell<Option<Signal<f64>>> = const { RefCell::new(None) };
    }

    struct Page {
        live: bool,
    }

    impl Host for Page {
        fn live(&self) -> bool {
            self.live
        }
    }

    #[component]
    fn Text(live: bool, words: &'static str) -> Element {
        let ed = use_editor(
            || Doc::from_source(words.into(), flower_doc::Format::Markdown).unwrap(),
            || Look {
                scroll_bar: true,
                ..Look::default()
            },
            || std::rc::Rc::new(Page { live }) as std::rc::Rc<dyn Host>,
        );
        use_hook(|| {
            ed.set_bounds(Some(Bounds {
                left: 0.0,
                top: 50.0,
                width: 400.0,
                height: 600.0,
            }));
            EDITORS.with_borrow_mut(|e| e.push(ed.clone()));
        });
        ed.render()
    }

    #[allow(non_snake_case)]
    fn Pages() -> Element {
        let aside = use_signal(|| 0.0);
        use_hook(|| ASIDE.with_borrow_mut(|a| *a = Some(aside)));
        rsx! {
            unit::UnitRoot { keys: unit::Keys::Host,
                style { {flower_pages::CSS} }
                div { style: "position: absolute; left: 0; top: 0; width: 400px; height: 700px; z-index: 0",
                    Text { live: false, words: "under" }
                }
                div { id: "over", style: "position: absolute; left: 0; top: 0; width: 400px; height: 700px; z-index: 1; transform: translateX({aside}px)",
                    Text { live: true, words: "over" }
                    div { class: "pages", style: "left: 0px; top: 50px; width: 400px; height: 600px" }
                }
            }
        }
    }

    /// What is drawn at a point, outermost first: its ids and classes.
    /// Asked by a hit, which goes by where a transform has put things, as
    /// Blitz's bounding boxes do not.
    fn at(doc: &DioxusDocument, x: f32, y: f32) -> String {
        let inner = doc.inner.borrow();
        let mut found = Vec::new();
        let mut node = inner.hit(x, y).map(|h| h.node_id);
        while let Some(n) = node.and_then(|id| inner.get_node(id)) {
            for name in ["class", "id"] {
                let value = n.element_data().and_then(|e| {
                    e.attrs()
                        .iter()
                        .find(|a| &*a.name.local == name)
                        .map(|a| a.value.to_string())
                });
                found.extend(value);
            }
            node = n.parent;
        }
        found.reverse();
        found.join(" ")
    }

    #[test]
    fn one_of_two_editors_has_the_keys_and_both_move_with_their_boxes() {
        let mut doc = page(Pages, 400.0, 700.0);
        let rt = doc.vdom.runtime();
        let (under, over) = EDITORS.with_borrow(|e| (e[0].clone(), e[1].clone()));
        let words = |ed: &Editor| ed.shared_doc().borrow().source.clone();
        let press = |ed: &Editor| {
            rt.in_scope(ScopeId::ROOT, || {
                ed.key_taken(Key::Character("x".into()), Code::KeyX, Modifiers::empty())
            })
        };
        let texts = |doc: &DioxusDocument| {
            let id = format!("#{TEXT_ID}");
            doc.inner.borrow().query_selector_all(&id).unwrap().len()
        };

        assert!(!press(&under) && press(&over));
        assert_eq!(words(&under).trim(), "under");
        assert_eq!(words(&over).trim(), "xover");
        settle(&mut doc);
        assert_eq!(texts(&doc), 1, "assistive tech has one text");

        // Slid aside, all the one over draws goes with it: its rows, its
        // scroll bar and its pages, and the other is seen where they were.
        let over_at = |doc: &DioxusDocument, x, y| {
            let hit = at(doc, x, y);
            hit.contains("over").then_some(hit)
        };
        assert!(over_at(&doc, 60.0, 300.0).is_some_and(|h| h.contains("pages")));
        rt.in_scope(ScopeId::ROOT, || {
            ASIDE.with_borrow(|a| a.unwrap()).set(120.0);
        });
        settle(&mut doc);
        assert_eq!(over_at(&doc, 60.0, 300.0), None);
        assert!(at(&doc, 60.0, 300.0).contains("flower"));
        assert!(over_at(&doc, 130.0, 300.0).is_some_and(|h| h.contains("pages")));

        // Gone back from: the one under has the keys, in either order.
        rt.in_scope(ScopeId::ROOT, || {
            under.set_live(true);
            over.set_live(false);
        });
        settle(&mut doc);
        assert!(press(&under) && !press(&over));
        assert_eq!(words(&under).trim(), "xunder");
        assert_eq!(texts(&doc), 1);
    }
}
