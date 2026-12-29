//! A document window's pages, as the window hosts them: the Reflow and
//! Pages views, and the preview beside the source, are flower-pages's
//! ([`flower_pages::Pages`]); this is what they ask of the window.
//!
//! The window's area is what its bars leave ([`crate::page::Page::room`]),
//! and the pages are drawn on under them, where they are glass;
//! the pages are set in the display choices at the window's own zoom; a
//! setting finished on the worker is taken on the handler's turn
//! ([`app::park`]); and a press on the pages is the editor's on the
//! handler's turn too, not inside Blitz's event, where the editor's
//! document may be held.

use std::cell::Cell;

use dioxus_native::winit::window::WindowId;
use flower_doc_editor::{Editor, Pointer};
use flower_pages::{Area, Choices};

use crate::app::{self, AppEvent};

/// What a window's pages ask of it, by the window's id: given once the
/// window is made.
#[derive(Default)]
pub struct Desk {
    pub id: Cell<Option<WindowId>>,
}

impl Desk {
    fn page(&self) -> Option<std::rc::Rc<crate::page::Page>> {
        app::page(self.id.get()?)
    }
}

impl flower_pages::Host for Desk {
    fn editor(&self) -> Option<Editor> {
        self.page()?.editor()
    }

    fn in_scope(&self, f: &mut dyn FnMut()) {
        if let Some(page) = self.page() {
            page.in_scope(f);
        }
    }

    fn area(&self) -> Area {
        let Some(page) = self.page() else {
            return Area::default();
        };
        let (width, height) = page.size();
        let room = page.room();
        // The pages leave the editor's status line its row, and under a
        // finger it has none.
        let edits = page.pages().is_some_and(|p| p.mode().edits());
        let status = if edits && crate::page::touch() {
            flower_doc_editor::STATUS
        } else {
            0.0
        };
        Area {
            left: room.left,
            top: room.top,
            width: (width - room.left - room.right).max(0.0),
            height: height - room.top + status,
            under: room.bottom,
            over: room.top,
            column: None,
            notes_beside: false,
        }
    }

    /// The display choices', or the system's.
    fn dark(&self) -> bool {
        use dioxus_native::winit::window::Theme;
        match app::settings().appearance {
            flower_doc_editor::Appearance::Dark => true,
            flower_doc_editor::Appearance::Light => false,
            flower_doc_editor::Appearance::System => self
                .page()
                .is_some_and(|p| p.window.theme() == Some(Theme::Dark)),
        }
    }

    fn choices(&self) -> Choices {
        let settings = app::settings();
        Choices {
            template: settings.template.clone(),
            size: settings.size.px(),
            zoom: self
                .page()
                .and_then(|p| p.shell().map(|s| s.zoom.get()))
                .unwrap_or(1.0),
            paper: settings.paper.size(),
            paper_size: None,
        }
    }

    fn park(&self, then: Box<dyn FnOnce()>) -> Box<dyn FnOnce() + Send> {
        let token = app::park(move |()| then());
        Box::new(move || app::unpark(token, ()))
    }

    fn redraw(&self) {
        if let Some(page) = self.page() {
            page.window.request_redraw();
        }
    }

    /// Placed again, the toolbar's tools and the menus' ticks follow.
    fn switched(&self) {
        let Some(page) = self.page() else { return };
        page.place();
        if let Some(s) = page.shell() {
            s.stale.set(true);
        }
        page.sync();
    }

    /// In the status line, before the word count.
    fn counted(&self, pages: Option<usize>) {
        let aside = pages.map(|n| match n {
            1 => "1 page".to_string(),
            n => format!("{n} pages"),
        });
        if let Some(page) = self.page() {
            page.with_editor(|ed, _| ed.set_aside(aside));
        }
    }

    fn point(&self, p: Pointer) {
        let Some(id) = self.id.get() else { return };
        app::post(AppEvent::Run(Box::new(move || {
            if let Some(page) = app::page(id) {
                page.with_editor(|ed, _| ed.pointer(p));
            }
        })));
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use flower_doc_editor::{Pointer, Target};
    use flower_pages::{Geometry, PageLines};

    #[test]
    fn the_pages_are_drawn_in_colours_set_for_both_appearances() {
        let all = format!(
            "{}{}",
            flower_doc_editor::stylesheet(&flower_doc_editor::Type::default()),
            flower_pages::CSS
        );
        flower_doc_editor::Palette::of(&all)
            .check()
            .expect("a whole palette");
    }

    /// While the page view gives the editor its lines, ↓, End and ↑ go by
    /// the lines twig-export set, not the editor's rows.
    #[test]
    fn the_editors_keys_move_by_the_pages_lines() {
        use dioxus::html::{Code, Key, Modifiers, NamedKey};
        use dioxus_vdom::ScopeId;

        let src = "First line.\n\nSecond line, longer.\n";
        let layout = flower_pages::pdf::layout(
            src,
            flower_doc::Format::Markdown,
            None,
            &flower_pages::pdf::Type {
                template: crate::settings::Template::default(),
                size: 12.0,
                dark: false,
            },
            flower_pages::pdf::Sheet::Paper(flower_pages::pdf::Paper {
                width: 612.0,
                height: 792.0,
                margin: 72.0,
            }),
            Default::default(),
            &Default::default(),
        )
        .expect("a layout");
        let pages: Vec<_> = layout
            .pages
            .into_iter()
            .map(|p| (p.height, p.glyphs))
            .collect();
        let lines = Rc::new(PageLines::default());
        *lines.geometry.borrow_mut() = Rc::new(Geometry::new(&pages, &[]));
        let (document, ed, _) = crate::sheet::offscreen(
            src,
            flower_doc::Format::Markdown,
            flower_doc_editor::Look::default(),
            Some((800.0, 600.0)),
        )
        .expect("an editor");
        document.vdom.runtime().in_scope(ScopeId::ROOT, || {
            ed.set_lines(Some(lines.clone()));
            ed.doc().select_range(0, 0);
            let press = |key: NamedKey, code: Code| {
                ed.key(Key::Named(key), code, Modifiers::empty());
                ed.doc().caret
            };
            let second = src.find("Second").unwrap();
            assert_eq!(press(NamedKey::ArrowDown, Code::ArrowDown), second);
            let end = second + "Second line, longer.".len();
            assert_eq!(press(NamedKey::End, Code::End), end);
            assert_eq!(press(NamedKey::ArrowUp, Code::ArrowUp), "First line.".len());
        });
    }

    /// A finger that lands on a gliding page stops it, and only that, under
    /// the document as on its text: the tap it lifts as is not a tap in the
    /// blank there, and the next tap is heard.
    #[test]
    fn a_tap_that_stops_a_glide_is_not_one_past_the_end() {
        use dioxus_native::winit::dpi::PhysicalPosition;
        use dioxus_native::winit::event::{ButtonSource, ElementState, FingerId, WindowEvent};
        use dioxus_vdom::ScopeId;

        let src = "First.\n\nSecond.\n";
        let (document, ed, _) = crate::sheet::offscreen(
            src,
            flower_doc::Format::Markdown,
            flower_doc_editor::Look::default(),
            Some((800.0, 600.0)),
        )
        .expect("an editor");
        let finger = |state: ElementState| WindowEvent::PointerButton {
            device_id: None,
            state,
            position: PhysicalPosition::new(10.0, 10.0),
            primary: true,
            button: ButtonSource::Touch {
                finger_id: FingerId::from_raw(0),
                force: None,
            },
            is_macos_activation_click: false,
        };
        let tap = Pointer::Tap {
            at: Target::PastEnd,
            line: 0,
            x: 0.0,
        };
        let now = || {
            let d = ed.doc();
            (d.source.clone(), d.caret)
        };
        document.vdom.runtime().in_scope(ScopeId::ROOT, || {
            // A finger, so the editor hears taps; then a throw, and a finger
            // landing on the glide.
            ed.doc().select_range(0, 0);
            ed.window_event(&finger(ElementState::Pressed));
            ed.window_event(&finger(ElementState::Released));
            ed.start_glide(5.0);
            ed.window_event(&finger(ElementState::Pressed));
            ed.window_event(&finger(ElementState::Released));
            let before = now();
            ed.pointer(tap);
            assert_eq!(now(), before);
            // The next tap there is one: to the end.
            ed.pointer(tap);
            assert_ne!(now(), before);
        });
    }

    /// What a throw waits for between its steps (`clock::frame`) is the
    /// window's next frame, however long that is in coming, and not a timer.
    #[test]
    fn a_throw_steps_once_in_each_frame() {
        use blitz_traits::shell::{FrameCallback, FrameCallbacks, ShellProvider};
        use dioxus::prelude::*;
        use std::cell::Cell;
        use std::rc::Rc;
        use std::sync::Arc;
        use std::task::{Context, Waker};

        #[derive(Default)]
        struct Window(FrameCallbacks);
        impl ShellProvider for Window {
            fn request_frame(&self, callback: FrameCallback) -> bool {
                self.0.push(callback);
                true
            }
        }

        fn page() -> Element {
            let steps = use_context::<Rc<Cell<u32>>>();
            use_hook(|| {
                spawn(async move {
                    loop {
                        flower_doc_editor::clock::frame().await;
                        steps.set(steps.get() + 1);
                    }
                })
            });
            rsx! {}
        }

        let window = Arc::new(Window::default());
        let steps = Rc::new(Cell::new(0_u32));
        let mut vdom = dioxus_vdom::VirtualDom::new(page)
            .with_root_context(window.clone() as Arc<dyn ShellProvider>)
            .with_root_context(steps.clone());
        vdom.rebuild_in_place();
        let mut turn = || {
            let mut cx = Context::from_waker(Waker::noop());
            let _ = std::pin::pin!(vdom.wait_for_work()).poll(&mut cx);
        };
        turn();
        std::thread::sleep(std::time::Duration::from_millis(20));
        turn();
        assert_eq!(steps.get(), 0, "it moved with no frame to be drawn in");
        for frame in 1..=3 {
            assert!(window.0.run(), "it asked for no frame");
            turn();
            turn();
            assert_eq!(steps.get(), frame);
        }
    }

    /// A finger that stays put for a long press takes the word under it,
    /// for the menu the host is then asked for; one that comes straight up
    /// places the caret and takes nothing.
    #[test]
    fn a_fingers_long_press_takes_the_word_under_it() {
        use dioxus_native::winit::dpi::PhysicalPosition;
        use dioxus_native::winit::event::{ButtonSource, ElementState, FingerId, WindowEvent};
        use dioxus_vdom::ScopeId;

        let src = "First word.\n";
        let (document, ed, _) = crate::sheet::offscreen(
            src,
            flower_doc::Format::Markdown,
            flower_doc_editor::Look::default(),
            Some((800.0, 600.0)),
        )
        .expect("an editor");
        let finger = |state: ElementState| WindowEvent::PointerButton {
            device_id: None,
            state,
            position: PhysicalPosition::new(60.0, 40.0),
            primary: true,
            button: ButtonSource::Touch {
                finger_id: FingerId::from_raw(0),
                force: None,
            },
            is_macos_activation_click: false,
        };
        let tap = Pointer::Tap {
            at: Target::Row(0),
            line: 0,
            x: 20.0,
        };
        let selected = || {
            let d = ed.doc();
            d.selection().map(|(s, e)| d.source[s..e].to_string())
        };
        document.vdom.runtime().in_scope(ScopeId::ROOT, || {
            ed.set_touch_menu(true);
            ed.doc().select_range(0, 0);
            // A tap: down and straight up.
            ed.window_event(&finger(ElementState::Pressed));
            ed.window_event(&finger(ElementState::Released));
            ed.pointer(tap);
            assert_eq!(selected(), None);
            // Long enough for another tap there not to be a second one, then
            // a finger that stays.
            std::thread::sleep(std::time::Duration::from_millis(600));
            ed.window_event(&finger(ElementState::Pressed));
            std::thread::sleep(std::time::Duration::from_millis(500));
            ed.window_event(&finger(ElementState::Released));
            ed.pointer(tap);
            assert_eq!(selected().as_deref(), Some("First"));
            // A tap on the selection leaves it selected, for the menu; one
            // off it places the caret.
            std::thread::sleep(std::time::Duration::from_millis(600));
            ed.window_event(&finger(ElementState::Pressed));
            ed.window_event(&finger(ElementState::Released));
            ed.pointer(tap);
            assert_eq!(selected().as_deref(), Some("First"));
            // A tap beside the caret, once the taps that put it there are
            // over, is one on it: the menu, and the caret left where it is.
            ed.doc().select_range(0, 0);
            std::thread::sleep(std::time::Duration::from_millis(600));
            ed.window_event(&finger(ElementState::Pressed));
            ed.window_event(&finger(ElementState::Released));
            ed.pointer(tap);
            let put = ed.doc().caret;
            ed.doc().select_range(put + 1, put + 1);
            std::thread::sleep(std::time::Duration::from_millis(600));
            ed.window_event(&finger(ElementState::Pressed));
            ed.window_event(&finger(ElementState::Released));
            ed.pointer(tap);
            let caret = ed.doc().caret;
            assert_eq!((caret, selected()), (put + 1, None));
            // A handle a host draws itself, taken by a finger: that end
            // goes where it is dragged, and never past the other.
            ed.doc().select_range(0, 5);
            assert!(ed.take_grip(true));
            ed.drag_grip_to(10);
            assert_eq!(selected().as_deref(), Some("First word"));
            ed.drag_grip_to(0);
            assert_eq!(selected().as_deref(), Some("First word"));
            ed.window_event(&finger(ElementState::Released));
            assert!(!ed.dragging_grip());
            // Two taps take a word, and open nothing over it.
            ed.doc().select_range(0, 0);
            std::thread::sleep(std::time::Duration::from_millis(600));
            for _ in 0..2 {
                ed.window_event(&finger(ElementState::Pressed));
                ed.window_event(&finger(ElementState::Released));
                ed.pointer(tap);
            }
            assert_eq!(selected().as_deref(), Some("First"));
            // A host hides the caret where typing would go nowhere, and a
            // document only to be read has none.
            assert!(ed.shows_caret());
            ed.set_idle(true);
            assert!(!ed.shows_caret());
            ed.set_idle(false);
            ed.doc().set_read_only(true);
            assert!(!ed.shows_caret());
            ed.doc().set_read_only(false);
            // A host that shows a menu of its own asks for none of this.
            ed.set_touch_menu(false);
            ed.doc().select_range(0, 0);
            std::thread::sleep(std::time::Duration::from_millis(600));
            ed.window_event(&finger(ElementState::Pressed));
            std::thread::sleep(std::time::Duration::from_millis(500));
            ed.window_event(&finger(ElementState::Released));
            ed.pointer(tap);
            assert_eq!(selected(), None);
        });
    }

    /// A press on the pages is the editor's own: placed at the byte the
    /// page found, and a second on the same line selects the word, by the
    /// editor's counting.
    #[test]
    fn a_press_on_the_pages_is_the_editors() {
        use dioxus_vdom::ScopeId;
        use flower_doc_editor::PressMode;

        let src = "Some words here.\n";
        let (document, ed, _) = crate::sheet::offscreen(
            src,
            flower_doc::Format::Markdown,
            flower_doc_editor::Look::default(),
            Some((800.0, 600.0)),
        )
        .expect("an editor");
        let words = src.find("words").unwrap();
        let press = Pointer::Press {
            at: Target::Offset(words + 2),
            line: 0,
            x: 0.0,
            extend: false,
            mode: PressMode::Place,
        };
        document.vdom.runtime().in_scope(ScopeId::ROOT, || {
            ed.pointer(press);
            assert_eq!(ed.doc().caret, words + 2);
            ed.pointer(press);
            assert_eq!(ed.doc().selection(), Some((words, words + "words".len())));
        });
    }

    /// On a document only to be read, a footnote is followed when the
    /// button comes up, and only by a click: a drag that starts on one
    /// selects its text.
    #[test]
    fn a_reader_can_drag_from_a_footnote() {
        use dioxus_vdom::ScopeId;
        use flower_doc_editor::PressMode;

        let src = "A claim[^1] and more words.\n\n[^1]: Its note.\n";
        let (document, ed, _) = crate::sheet::offscreen(
            src,
            flower_doc::Format::Markdown,
            flower_doc_editor::Look::default(),
            Some((800.0, 600.0)),
        )
        .expect("an editor");
        let on = src.find("[^1]").unwrap() + 2;
        let words = src.find("words").unwrap();
        let note = src.find("[^1]:").unwrap();
        // Each on a line of its own, or the second is a double-click.
        let press = |at: usize, line: usize| Pointer::Press {
            at: Target::Offset(at),
            line,
            x: 0.0,
            extend: false,
            mode: PressMode::Place,
        };
        let drag = |at: usize| Pointer::Drag {
            at: Target::Offset(at),
            line: 0,
            x: 0.0,
        };
        document.vdom.runtime().in_scope(ScopeId::ROOT, || {
            ed.doc().set_read_only(true);
            // Dragged: the text is selected, and stays so.
            ed.pointer(press(on, 0));
            assert!(ed.doc().caret < note, "followed on the press");
            ed.pointer(drag(words));
            ed.pointer(Pointer::Release);
            let (_, end) = ed.doc().selection().expect("a selection");
            assert_eq!(end, words);
            // Dragged away and back: not a click.
            ed.pointer(press(on, 1));
            ed.pointer(drag(words));
            ed.pointer(drag(on + 1));
            ed.pointer(Pointer::Release);
            assert!(ed.doc().caret < note, "a drag followed");
            // Clicked: down to the note.
            ed.pointer(press(on, 2));
            ed.pointer(Pointer::Release);
            assert!(ed.doc().caret >= note, "a click was not followed");
            // A release with no press before it is nobody's click.
            ed.doc().place_caret(on, false);
            ed.pointer(Pointer::Release);
            assert!(ed.doc().caret < note);
        });
    }
}
