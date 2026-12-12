//! The renderer the app's windows draw with: dioxus-native's own, Blitz's
//! `vello-gpu` on wgpu, in a window and in a browser's canvas alike.
//!
//! Until Blitz's fork drew `vello-gpu`'s glyphs from an atlas the windows
//! drew with classic Vello, built here with area antialiasing in place of
//! dioxus-native's sixteen samples, whose edges read as faintly stepped
//! beside the system's text. `vello-gpu` covers a pixel by its exact area
//! as it comes.
//!
//! Shareable as dioxus-native's renderer is: the view and the document's
//! context hold the same one.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use anyrender::{RenderContext, WindowRenderer};
use dioxus_native::DioxusNativeWindowRenderer as Inner;

#[derive(Clone)]
pub struct Renderer {
    inner: Rc<RefCell<Inner>>,
}

impl Renderer {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner::new())),
        }
    }
}

impl RenderContext for Renderer {
    fn try_register_custom_resource(
        &mut self,
        resource: Box<dyn Any>,
    ) -> Result<anyrender::ResourceId, anyrender::RegisterResourceError> {
        self.inner
            .borrow_mut()
            .try_register_custom_resource(resource)
    }

    fn unregister_resource(&mut self, resource_id: anyrender::ResourceId) {
        self.inner.borrow_mut().unregister_resource(resource_id)
    }

    fn renderer_specific_context(&self) -> Option<Box<dyn Any>> {
        self.inner.borrow_mut().renderer_specific_context()
    }
}

impl WindowRenderer for Renderer {
    type ScenePainter<'a>
        = <Inner as WindowRenderer>::ScenePainter<'a>
    where
        Self: 'a;

    fn resume<F: FnOnce() + 'static>(
        &mut self,
        window: Arc<dyn anyrender::WindowHandle>,
        width: u32,
        height: u32,
        on_ready: F,
    ) {
        self.inner
            .borrow_mut()
            .resume(window, width, height, on_ready)
    }

    fn complete_resume(&mut self) -> bool {
        self.inner.borrow_mut().complete_resume()
    }

    fn suspend(&mut self) {
        self.inner.borrow_mut().suspend()
    }

    fn is_active(&self) -> bool {
        self.inner.borrow().is_active()
    }

    fn is_pending(&self) -> bool {
        self.inner.borrow().is_pending()
    }

    fn set_size(&mut self, width: u32, height: u32) {
        self.inner.borrow_mut().set_size(width, height)
    }

    fn render<F: FnOnce(&mut Self::ScenePainter<'_>)>(&mut self, draw_fn: F) {
        self.inner.borrow_mut().render(draw_fn)
    }
}
