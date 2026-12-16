//! What the browser hears of the pointer and the window, as winit's events
//! (the `dom` feature): the page shown is told them before its own
//! elements are, as a window's page is told winit's before Blitz is
//! ([`crate::page::Page::window_event`]).
//!
//! The elements then hear the browser's own events, through dioxus-web:
//! what is here is what the app reads off the window itself, which is
//! where a finger is, where the pointer last was, that a press has ended,
//! and a data file's wheel. And what the browser would do by itself and
//! the app does its own way is stopped: its menu, its zoom, and a press
//! taking the focus from the text field the page is typed in through.

use dioxus_native::winit::dpi::PhysicalPosition;
use dioxus_native::winit::event::{
    ButtonSource, ElementState, FingerId, MouseButton, MouseScrollDelta, PointerSource,
    ScrollSource, TouchPhase, WindowEvent,
};
use dioxus_native::winit::keyboard::ModifiersState;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{AddEventListenerOptions, MouseEvent, PointerEvent, WheelEvent};

use super::field::page;
use crate::app;

/// Tell the page shown of `event`.
fn tell(event: WindowEvent) {
    if let Some(page) = page() {
        page.window_event(&event, ModifiersState::default());
        page.after_event(&event);
    }
    // The elements under the pointer hear it after this, and may change
    // what the chrome shows.
    app::wake();
}

fn at(e: &MouseEvent) -> PhysicalPosition<f64> {
    PhysicalPosition::new(e.client_x() as f64, e.client_y() as f64)
}

fn finger(e: &PointerEvent) -> Option<FingerId> {
    (e.pointer_type() == "touch").then(|| FingerId::from_raw(e.pointer_id() as usize))
}

fn moved(e: &PointerEvent) {
    tell(WindowEvent::PointerMoved {
        device_id: None,
        position: at(e),
        primary: e.is_primary(),
        source: match finger(e) {
            Some(finger_id) => PointerSource::Touch {
                finger_id,
                force: None,
            },
            None => PointerSource::Mouse,
        },
    });
}

fn button(e: &PointerEvent, state: ElementState) {
    tell(WindowEvent::PointerButton {
        device_id: None,
        state,
        position: at(e),
        primary: e.is_primary(),
        button: match finger(e) {
            Some(finger_id) => ButtonSource::Touch {
                finger_id,
                force: None,
            },
            None => ButtonSource::Mouse(match e.button() {
                1 => MouseButton::Middle,
                2 => MouseButton::Right,
                _ => MouseButton::Left,
            }),
        },
        is_macos_activation_click: false,
    });
}

fn wheel(e: &WheelEvent) {
    // A trackpad's pinch is a wheel with Ctrl held, and the browser's own
    // answer to it is to zoom the whole page.
    if e.ctrl_key() {
        e.prevent_default();
    }
    let (dx, dy) = (-e.delta_x(), -e.delta_y());
    tell(WindowEvent::MouseWheel {
        device_id: None,
        delta: if e.delta_mode() == WheelEvent::DOM_DELTA_PIXEL {
            MouseScrollDelta::PixelDelta(PhysicalPosition::new(dx, dy))
        } else {
            MouseScrollDelta::LineDelta(dx as f32, dy as f32)
        },
        phase: TouchPhase::Moved,
        source: ScrollSource::Unknown,
    });
}

/// Whether what is under `e` is a text field of the page's own, whose
/// presses and menu are the browser's.
fn on_field(e: &MouseEvent) -> bool {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT"))
}

/// Hear the window, on the way down to what is under the pointer.
pub fn listen() {
    let Some(window) = web_sys::window() else {
        return;
    };
    fn hear<E: wasm_bindgen::convert::FromWasmAbi + JsCast + 'static>(
        target: &web_sys::EventTarget,
        name: &str,
        f: impl FnMut(E) + 'static,
    ) {
        let options = AddEventListenerOptions::new();
        options.set_capture(true);
        // A wheel's and a finger's are not asked by default whether they
        // are to go on.
        options.set_passive(false);
        let mut f = f;
        let f = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| f(e.unchecked_into()));
        let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
            name,
            f.as_ref().unchecked_ref(),
            &options,
        );
        f.forget();
    }
    hear(&window, "pointermove", |e: PointerEvent| moved(&e));
    hear(&window, "pointerdown", |e: PointerEvent| {
        button(&e, ElementState::Pressed)
    });
    for name in ["pointerup", "pointercancel"] {
        hear(&window, name, |e: PointerEvent| {
            button(&e, ElementState::Released)
        });
    }
    hear(&window, "wheel", |e: WheelEvent| wheel(&e));
    hear(&window, "mousedown", |e: MouseEvent| {
        if !on_field(&e) {
            e.prevent_default();
        }
    });
    hear(&window, "contextmenu", |e: MouseEvent| {
        if !on_field(&e) {
            e.prevent_default();
        }
    });
    hear(&window, "resize", |_: web_sys::Event| {
        app::on_turn(app::resized)
    });
    if let Ok(Some(dark)) = window.match_media("(prefers-color-scheme: dark)") {
        hear(&dark, "change", |_: web_sys::Event| {
            app::on_turn(|| app::recoloured(super::system_dark()))
        });
    }
}
