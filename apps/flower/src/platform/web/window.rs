//! winit's `Window`, for a page of the DOM (the `dom` feature): what the
//! editor and the pages ask for their size and theme, and tell where the
//! input method is. blitz-tui's `TermWindow`, which is the same for a
//! terminal, for a tab. The scale is always one: the browser scales the
//! page itself, and every length here is in CSS pixels.

use std::fmt;
use std::sync::Mutex;

use dioxus_native::winit::cursor::Cursor;
use dioxus_native::winit::dpi::{PhysicalInsets, PhysicalPosition, PhysicalSize, Position, Size};
use dioxus_native::winit::error::RequestError;
use dioxus_native::winit::icon::Icon;
use dioxus_native::winit::monitor::{Fullscreen, MonitorHandle};
use dioxus_native::winit::raw_window_handle as rwh;
use dioxus_native::winit::window::{
    CursorGrabMode, ImeCapabilities, ImeRequest, ImeRequestError, ResizeDirection, Theme,
    UserAttentionType, Window, WindowButtons, WindowId, WindowLevel, WindowType,
};

/// The tab, as a winit window at a scale of one.
pub struct DomWindow {
    id: WindowId,
    size: Mutex<PhysicalSize<u32>>,
    /// The system's appearance, and the one the reader chose over it.
    system: Mutex<Theme>,
    chosen: Mutex<Option<Theme>>,
    ime: Mutex<Option<ImeCapabilities>>,
}

impl fmt::Debug for DomWindow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DomWindow")
            .field("size", &*self.size.lock().unwrap())
            .finish()
    }
}

impl DomWindow {
    pub fn new(id: WindowId, width: u32, height: u32, dark: bool) -> Self {
        Self {
            id,
            size: Mutex::new(PhysicalSize::new(width.max(1), height.max(1))),
            system: Mutex::new(if dark { Theme::Dark } else { Theme::Light }),
            chosen: Mutex::new(None),
            ime: Mutex::new(None),
        }
    }

    /// The system's appearance changed.
    pub fn set_system(&self, theme: Theme) {
        *self.system.lock().unwrap() = theme;
    }

    pub fn resize(&self, width: u32, height: u32) {
        *self.size.lock().unwrap() = PhysicalSize::new(width.max(1), height.max(1));
    }
}

impl rwh::HasWindowHandle for DomWindow {
    fn window_handle(&self) -> Result<rwh::WindowHandle<'_>, rwh::HandleError> {
        Err(rwh::HandleError::NotSupported)
    }
}

impl rwh::HasDisplayHandle for DomWindow {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        Err(rwh::HandleError::NotSupported)
    }
}

impl Window for DomWindow {
    fn window_type(&self) -> WindowType {
        WindowType::default()
    }
    fn id(&self) -> WindowId {
        self.id
    }
    fn scale_factor(&self) -> f64 {
        1.0
    }
    /// The browser draws what changed, when it changed.
    fn request_redraw(&self) {}
    fn pre_present_notify(&self) {}
    fn reset_dead_keys(&self) {}
    fn surface_position(&self) -> PhysicalPosition<i32> {
        PhysicalPosition::new(0, 0)
    }
    fn outer_position(&self) -> Result<PhysicalPosition<i32>, RequestError> {
        Ok(PhysicalPosition::new(0, 0))
    }
    fn set_outer_position(&self, _position: Position) {}
    fn surface_size(&self) -> PhysicalSize<u32> {
        *self.size.lock().unwrap()
    }
    fn request_surface_size(&self, _size: Size) -> Option<PhysicalSize<u32>> {
        None
    }
    fn outer_size(&self) -> PhysicalSize<u32> {
        self.surface_size()
    }
    fn safe_area(&self) -> PhysicalInsets<u32> {
        PhysicalInsets::new(0, 0, 0, 0)
    }
    fn set_min_surface_size(&self, _min_size: Option<Size>) {}
    fn set_max_surface_size(&self, _max_size: Option<Size>) {}
    fn surface_resize_increments(&self) -> Option<PhysicalSize<u32>> {
        None
    }
    fn set_surface_resize_increments(&self, _increments: Option<Size>) {}
    fn set_title(&self, _title: &str) {}
    fn set_transparent(&self, _transparent: bool) {}
    fn set_blur(&self, _blur: bool) {}
    fn set_visible(&self, _visible: bool) {}
    fn is_visible(&self) -> Option<bool> {
        Some(true)
    }
    fn set_resizable(&self, _resizable: bool) {}
    fn is_resizable(&self) -> bool {
        true
    }
    fn set_enabled_buttons(&self, _buttons: WindowButtons) {}
    fn enabled_buttons(&self) -> WindowButtons {
        WindowButtons::all()
    }
    fn set_minimized(&self, _minimized: bool) {}
    fn is_minimized(&self) -> Option<bool> {
        Some(false)
    }
    fn set_maximized(&self, _maximized: bool) {}
    fn is_maximized(&self) -> bool {
        false
    }
    fn set_fullscreen(&self, _fullscreen: Option<Fullscreen>) {}
    fn fullscreen(&self) -> Option<Fullscreen> {
        None
    }
    fn set_decorations(&self, _decorations: bool) {}
    fn is_decorated(&self) -> bool {
        false
    }
    fn set_window_level(&self, _level: WindowLevel) {}
    fn set_window_icon(&self, _window_icon: Option<Icon>) {}
    /// The input method is the page's text field's (`field.rs`).
    fn request_ime_update(&self, request: ImeRequest) -> Result<(), ImeRequestError> {
        match request {
            ImeRequest::Enable(enable) => {
                let (caps, _) = enable.into_raw();
                *self.ime.lock().unwrap() = Some(caps);
            }
            ImeRequest::Disable => *self.ime.lock().unwrap() = None,
            _ => {}
        }
        Ok(())
    }
    fn ime_capabilities(&self) -> Option<ImeCapabilities> {
        *self.ime.lock().unwrap()
    }
    fn focus_window(&self) {}
    fn has_focus(&self) -> bool {
        true
    }
    fn request_user_attention(&self, _request_type: Option<UserAttentionType>) {}
    fn set_theme(&self, theme: Option<Theme>) {
        *self.chosen.lock().unwrap() = theme;
    }
    fn theme(&self) -> Option<Theme> {
        Some((*self.chosen.lock().unwrap()).unwrap_or(*self.system.lock().unwrap()))
    }
    fn set_content_protected(&self, _protected: bool) {}
    fn title(&self) -> String {
        String::new()
    }
    fn set_cursor(&self, _cursor: Cursor) {}
    fn set_cursor_position(&self, _position: Position) -> Result<(), RequestError> {
        Ok(())
    }
    fn set_cursor_grab(&self, _mode: CursorGrabMode) -> Result<(), RequestError> {
        Ok(())
    }
    fn set_cursor_visible(&self, _visible: bool) {}
    fn drag_window(&self) -> Result<(), RequestError> {
        Ok(())
    }
    fn drag_resize_window(&self, _direction: ResizeDirection) -> Result<(), RequestError> {
        Ok(())
    }
    fn show_window_menu(&self, _position: Position) {}
    fn set_cursor_hittest(&self, _hittest: bool) -> Result<(), RequestError> {
        Ok(())
    }
    fn current_monitor(&self) -> Option<MonitorHandle> {
        None
    }
    fn available_monitors(&self) -> Box<dyn Iterator<Item = MonitorHandle>> {
        Box::new(std::iter::empty())
    }
    fn primary_monitor(&self) -> Option<MonitorHandle> {
        None
    }
    fn rwh_06_display_handle(&self) -> &dyn rwh::HasDisplayHandle {
        self
    }
    fn rwh_06_window_handle(&self) -> &dyn rwh::HasWindowHandle {
        self
    }
}
