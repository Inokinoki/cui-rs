//! HTML `<canvas>` runner for `wasm32-unknown-emscripten`.
//!
//! Mounts a CUI context directly onto a browser `<canvas>` element, drives
//! `requestAnimationFrame` on demand (sleeping when idle, waking on input,
//! animations or [`Ui::request_wakeup`](crate::Ui::request_wakeup)), and blits
//! frames using CUI's incremental software rasterizer.

use crate::arena::Arena;
use crate::{cstring, viewport_ok, Accent, ThemeMode, Ui};
use core::cell::{Cell, RefCell};
use core::ffi::{c_char, c_int, c_void, CStr};
use core::marker::PhantomData;
use core::ptr;
use cui_sys as ffi;

/// Options for mounting CUI on an HTML `<canvas>`.
#[derive(Clone, Debug, Default)]
pub struct CanvasDesc<'a> {
    /// CSS selector for the target `<canvas>` (e.g. `"#canvas"`).
    /// `None` targets `"#canvas"` and falls back to the first `<canvas>` in
    /// the document.
    pub selector: Option<&'a str>,
    /// Page title (`document.title`); `None` leaves it unchanged.
    pub title: Option<&'a str>,
    /// Initial theme mode.
    pub theme: ThemeMode,
    /// Initial accent color.
    pub accent: Accent,
    /// Follow the browser's `prefers-color-scheme: dark` setting, including
    /// live changes.
    pub follow_system_theme: bool,
    /// Draw every `requestAnimationFrame` even when idle.
    pub continuous: bool,
}

/// An interactive CUI app mounted on an HTML `<canvas>`.
///
/// Dropping a `Canvas` detaches all DOM event listeners, cancels pending
/// animation frames and timers, and destroys the CUI context. For top-level
/// `main()` entry points where the UI should live as long as the page, use
/// [`Canvas::run`] or call [`Canvas::keep_alive`].
pub struct Canvas {
    inner: *mut CanvasInner,
    _not_send_sync: PhantomData<*mut ()>,
}

#[repr(C)]
struct WebCallbacks {
    user: *mut c_void,
    alloc_scratch: unsafe extern "C" fn(*mut c_void, usize) -> *mut u8,
    on_frame: unsafe extern "C" fn(*mut c_void, f64),
    on_resize: unsafe extern "C" fn(*mut c_void, f32, f32, f32),
    on_pointer_move: unsafe extern "C" fn(*mut c_void, f32, f32),
    on_pointer_button: unsafe extern "C" fn(*mut c_void, c_int, c_int, f32, f32),
    on_pointer_leave: unsafe extern "C" fn(*mut c_void),
    on_wheel: unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32),
    on_key: unsafe extern "C" fn(*mut c_void, c_int, c_int, c_int),
    on_text: unsafe extern "C" fn(*mut c_void, *const u8, usize),
    on_paste: unsafe extern "C" fn(*mut c_void, *const u8, usize, c_int),
    on_focus: unsafe extern "C" fn(*mut c_void, c_int),
    on_theme: unsafe extern "C" fn(*mut c_void, c_int),
}

extern "C" {
    fn cui_web_mount(
        selector: *const c_char,
        cb: *const WebCallbacks,
        out_w: *mut f32,
        out_h: *mut f32,
        out_dpr: *mut f32,
    ) -> c_int;
    fn cui_web_unmount(handle: c_int);
    fn cui_web_schedule_frame(handle: c_int);
    fn cui_web_schedule_wakeup(handle: c_int, delay_ms: f64);
    fn cui_web_get_metrics(handle: c_int, out_w: *mut f32, out_h: *mut f32, out_dpr: *mut f32);
    fn cui_web_present(
        handle: c_int,
        rgba: *const u8,
        w: c_int,
        h: c_int,
        dx: c_int,
        dy: c_int,
        dw: c_int,
        dh: c_int,
    );
    fn cui_web_set_cursor(handle: c_int, cursor: c_int);
    fn cui_web_set_clipboard(utf8: *const c_char);
    fn cui_web_set_title(utf8: *const c_char);
    fn cui_web_system_dark() -> c_int;
    fn cui_web_open_url(utf8: *const c_char) -> c_int;
    fn cui_web_draw_emoji(utf8: *const c_char, len: c_int, px: c_int, rgba: *mut u8) -> c_int;
    fn cui_web_now_ms() -> f64;
    fn cui_web_is_focused(handle: c_int) -> c_int;
}

type FrameCallback = Box<dyn FnMut(&mut Ui)>;

struct CanvasInner {
    handle: Cell<c_int>,
    ctx: *mut ffi::cui_ctx,
    sw: *mut c_void,
    arena: RefCell<Arena>,
    frame_cb: RefCell<FrameCallback>,
    pixels: RefCell<Vec<u8>>,
    scratch: RefCell<Vec<u8>>,
    clipboard: RefCell<Vec<u8>>,
    css_w: Cell<f32>,
    css_h: Cell<f32>,
    dpr: Cell<f32>,
    last_time_ms: Cell<f64>,
    presented_once: Cell<bool>,
    force_present: Cell<bool>,
    continuous: bool,
    follow_system_theme: bool,
    alive: Cell<bool>,
    callback_depth: Cell<u32>,
}

impl Drop for CanvasInner {
    fn drop(&mut self) {
        let handle = self.handle.replace(0);
        if handle != 0 {
            unsafe { cui_web_unmount(handle) };
        }
        unsafe {
            ffi::cui_set_platform(self.ctx, ptr::null());
            ffi::cui_destroy(self.ctx);
            ffi::cui_sw_destroy(self.sw);
        }
    }
}

/// Tracks active callback nesting so a `Canvas` dropped from inside its own
/// callback frees `CanvasInner` only after the outermost callback exits.
struct CallbackGuard {
    inner: *mut CanvasInner,
}

impl CallbackGuard {
    unsafe fn enter(user: *mut c_void) -> Option<Self> {
        if user.is_null() {
            return None;
        }
        let inner = user as *mut CanvasInner;
        let r = &*inner;
        if !r.alive.get() {
            return None;
        }
        r.callback_depth.set(r.callback_depth.get() + 1);
        Some(Self { inner })
    }

    fn inner(&self) -> &CanvasInner {
        unsafe { &*self.inner }
    }
}

impl Drop for CallbackGuard {
    fn drop(&mut self) {
        let should_free = unsafe {
            let r = &*self.inner;
            let depth = r.callback_depth.get() - 1;
            r.callback_depth.set(depth);
            depth == 0 && !r.alive.get()
        };
        if should_free {
            unsafe { drop(Box::from_raw(self.inner)) };
        }
    }
}

/// Ensures `cui_end_frame` and `arena.reset()` run even if the user's frame
/// closure unwinds.
struct FrameGuard<'a> {
    inner: &'a CanvasInner,
    ended: bool,
}

impl Drop for FrameGuard<'_> {
    fn drop(&mut self) {
        if !self.ended {
            unsafe { ffi::cui_end_frame(self.inner.ctx) };
            self.inner.arena.borrow_mut().reset();
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        let inner = self.inner;
        if inner.is_null() {
            return;
        }
        let should_free = unsafe {
            let r = &*inner;
            r.alive.set(false);
            let handle = r.handle.replace(0);
            if handle != 0 {
                cui_web_unmount(handle);
            }
            r.callback_depth.get() == 0
        };
        if should_free {
            unsafe { drop(Box::from_raw(inner)) };
        }
    }
}

impl Canvas {
    /// Mounts CUI on an HTML `<canvas>` and starts its event-driven animation
    /// loop.
    ///
    /// Returns `None` if no matching `<canvas>` element is found, a 2D context
    /// cannot be acquired, or the CUI context fails to initialize.
    pub fn mount(desc: &CanvasDesc, frame: impl FnMut(&mut Ui) + 'static) -> Option<Canvas> {
        let sw = unsafe { ffi::cui_sw_create() };
        if sw.is_null() {
            return None;
        }
        unsafe {
            ffi::cui_sw_set_threads(sw, 1);
            ffi::cui_sw_set_incremental(sw, true);
        }

        let theme = if desc.follow_system_theme {
            if unsafe { cui_web_system_dark() } != 0 {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            }
        } else {
            desc.theme
        };

        let ctx_desc = ffi::cui_ctx_desc {
            renderer: unsafe { ffi::cui_sw_iface(sw) },
            theme: theme.to_ffi() as u32 as c_int,
            accent: desc.accent.to_ffi() as u32 as c_int,
            ..ffi::cui_ctx_desc::default()
        };
        let ctx = unsafe { ffi::cui_create(&ctx_desc) };
        if ctx.is_null() {
            unsafe { ffi::cui_sw_destroy(sw) };
            return None;
        }

        let inner = Box::into_raw(Box::new(CanvasInner {
            handle: Cell::new(0),
            ctx,
            sw,
            arena: RefCell::new(Arena::new()),
            frame_cb: RefCell::new(Box::new(frame)),
            pixels: RefCell::new(Vec::new()),
            scratch: RefCell::new(Vec::new()),
            clipboard: RefCell::new(vec![0]),
            css_w: Cell::new(0.),
            css_h: Cell::new(0.),
            dpr: Cell::new(1.),
            last_time_ms: Cell::new(unsafe { cui_web_now_ms() }),
            presented_once: Cell::new(false),
            force_present: Cell::new(true),
            continuous: desc.continuous,
            follow_system_theme: desc.follow_system_theme,
            alive: Cell::new(true),
            callback_depth: Cell::new(0),
        }));

        let callbacks = WebCallbacks {
            user: inner as *mut c_void,
            alloc_scratch: cb_alloc_scratch,
            on_frame: cb_frame,
            on_resize: cb_resize,
            on_pointer_move: cb_pointer_move,
            on_pointer_button: cb_pointer_button,
            on_pointer_leave: cb_pointer_leave,
            on_wheel: cb_wheel,
            on_key: cb_key,
            on_text: cb_text,
            on_paste: cb_paste,
            on_focus: cb_focus,
            on_theme: cb_theme,
        };

        let selector = desc.selector.map(cstring);
        let sel_ptr = selector.as_ref().map_or(ptr::null(), |s| s.as_ptr() as *const c_char);
        let (mut css_w, mut css_h, mut dpr) = (0.0f32, 0.0f32, 1.0f32);
        let handle = unsafe { cui_web_mount(sel_ptr, &callbacks, &mut css_w, &mut css_h, &mut dpr) };
        if handle == 0 {
            unsafe { drop(Box::from_raw(inner)) };
            return None;
        }

        if !viewport_ok(css_w, css_h, dpr) {
            css_w = 640.;
            css_h = 400.;
            dpr = 1.;
        }

        unsafe {
            let r = &*inner;
            r.handle.set(handle);
            r.css_w.set(css_w);
            r.css_h.set(css_h);
            r.dpr.set(dpr);

            let plat = ffi::cui_platform_iface {
                user: inner as *mut c_void,
                set_clipboard: Some(plat_set_clipboard),
                get_clipboard: Some(plat_get_clipboard),
                set_cursor: Some(plat_set_cursor),
                set_text_input_rect: None,
                draw_emoji: Some(plat_draw_emoji),
            };
            ffi::cui_set_platform(ctx, &plat);
            ffi::cui_set_viewport(ctx, css_w, css_h, dpr);
            if cui_web_is_focused(handle) != 0 {
                ffi::cui_input_focus(ctx, true);
            }
            if let Some(title) = desc.title {
                let t = cstring(title);
                cui_web_set_title(t.as_ptr() as *const c_char);
            }
            cui_web_schedule_frame(handle);
        }

        Some(Canvas { inner, _not_send_sync: PhantomData })
    }

    /// Mounts CUI on an HTML `<canvas>` and keeps it running for the lifetime
    /// of the page. Returns `false` if mounting failed (for instance, no
    /// `<canvas>` element matched `desc.selector`).
    pub fn run(desc: &CanvasDesc, frame: impl FnMut(&mut Ui) + 'static) -> bool {
        match Self::mount(desc, frame) {
            Some(canvas) => {
                canvas.keep_alive();
                true
            }
            None => false,
        }
    }

    /// Releases ownership of the handle without unmounting the canvas, so the
    /// mounted app stays alive after the caller returns (such as at the end of
    /// `main`).
    pub fn keep_alive(self) {
        core::mem::forget(self);
    }

    /// Requests a redraw on the next animation frame.
    pub fn request_redraw(&self) {
        let inner = unsafe { &*self.inner };
        let handle = inner.handle.get();
        if handle != 0 {
            unsafe { cui_web_schedule_frame(handle) };
        }
    }

    /// Updates the browser page title (`document.title`).
    pub fn set_title(&self, title: &str) {
        let t = cstring(title);
        unsafe { cui_web_set_title(t.as_ptr() as *const c_char) };
    }

    /// Switches the theme mode with CUI's smooth transition.
    pub fn set_theme(&self, mode: ThemeMode) {
        let inner = unsafe { &*self.inner };
        unsafe { ffi::cui_set_theme(inner.ctx, mode.to_ffi()) };
        self.request_redraw();
    }

    /// Switches the accent color.
    pub fn set_accent(&self, accent: Accent) {
        let inner = unsafe { &*self.inner };
        unsafe { ffi::cui_set_accent(inner.ctx, accent.to_ffi()) };
        self.request_redraw();
    }

    /// Opens a URL in a new browser tab (`window.open`).
    pub fn open_url(url: &str) -> bool {
        let u = cstring(url);
        unsafe { cui_web_open_url(u.as_ptr() as *const c_char) != 0 }
    }
}

fn schedule(inner: &CanvasInner) {
    let handle = inner.handle.get();
    if handle != 0 {
        unsafe { cui_web_schedule_frame(handle) };
    }
}

fn copy_sanitized_cstr(dst: &mut Vec<u8>, bytes: &[u8]) {
    dst.clear();
    dst.reserve(bytes.len() + 1);
    for &b in bytes {
        if b != 0 {
            dst.push(b);
        }
    }
    dst.push(0);
}

unsafe extern "C" fn cb_alloc_scratch(user: *mut c_void, len: usize) -> *mut u8 {
    let Some(guard) = CallbackGuard::enter(user) else {
        return ptr::null_mut();
    };
    let mut buf = guard.inner().scratch.borrow_mut();
    buf.resize(len, 0);
    buf.as_mut_ptr()
}

unsafe extern "C" fn cb_frame(user: *mut c_void, now_ms: f64) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    let handle = inner.handle.get();
    if handle == 0 {
        return;
    }

    let (mut w, mut h, mut dpr) = (0.0f32, 0.0f32, 1.0f32);
    cui_web_get_metrics(handle, &mut w, &mut h, &mut dpr);
    if w < 1.0 || h < 1.0 || !viewport_ok(w, h, dpr) {
        return;
    }
    if (w - inner.css_w.get()).abs() > 0.25
        || (h - inner.css_h.get()).abs() > 0.25
        || (dpr - inner.dpr.get()).abs() > 0.001
    {
        inner.css_w.set(w);
        inner.css_h.set(h);
        inner.dpr.set(dpr);
        ffi::cui_set_viewport(inner.ctx, w, h, dpr);
        inner.force_present.set(true);
    }

    let prev_ms = inner.last_time_ms.replace(now_ms);
    let raw_dt = if inner.presented_once.get() { ((now_ms - prev_ms) / 1000.0) as f32 } else { 1.0 / 60.0 };
    let dt = if raw_dt.is_finite() { raw_dt.clamp(1.0 / 240.0, 0.1) } else { 1.0 / 60.0 };

    let Ok(mut frame_cb) = inner.frame_cb.try_borrow_mut() else {
        return;
    };

    ffi::cui_begin_frame(inner.ctx, dt);
    let mut fg = FrameGuard { inner, ended: false };
    {
        let arena = inner.arena.borrow();
        let mut ui = Ui::new(inner.ctx, &arena);
        (frame_cb)(&mut ui);
    }
    drop(frame_cb);

    ffi::cui_end_frame(inner.ctx);
    fg.ended = true;

    let dd = ffi::cui_get_draw_data(inner.ctx);
    if !dd.is_null() {
        let (pw, ph) = ((*dd).width_px, (*dd).height_px);
        if pw > 0 && ph > 0 && pw <= 1 << 15 && ph <= 1 << 15 {
            if let (Some(len), Some(stride)) = (
                (pw as usize).checked_mul(ph as usize).and_then(|n| n.checked_mul(4)),
                pw.checked_mul(4),
            ) {
                let mut pixels = inner.pixels.borrow_mut();
                if pixels.len() != len {
                    pixels.resize(len, 0);
                    inner.force_present.set(true);
                }
                ffi::cui_sw_render(
                    inner.sw,
                    dd,
                    pixels.as_mut_ptr() as *mut c_void,
                    pw,
                    ph,
                    stride,
                    0, // CUI_SW_RGBA
                );
                let (mut dx, mut dy, mut dw, mut dh) = (0i32, 0i32, 0i32, 0i32);
                let changed = ffi::cui_sw_last_damage(inner.sw, &mut dx, &mut dy, &mut dw, &mut dh);
                let force = inner.force_present.replace(false);
                let first = !inner.presented_once.replace(true);
                let cur_handle = inner.handle.get();
                if cur_handle != 0 {
                    if force || first {
                        cui_web_present(cur_handle, pixels.as_ptr(), pw, ph, 0, 0, pw, ph);
                    } else if changed && dw > 0 && dh > 0 {
                        cui_web_present(cur_handle, pixels.as_ptr(), pw, ph, dx, dy, dw, dh);
                    }
                }
            }
        }
    }

    inner.arena.borrow_mut().reset();

    if !inner.alive.get() {
        return;
    }
    let cur_handle = inner.handle.get();
    if cur_handle == 0 {
        return;
    }
    if inner.continuous || ffi::cui_needs_redraw(inner.ctx) {
        cui_web_schedule_frame(cur_handle);
    } else {
        let wake = ffi::cui_next_wakeup(inner.ctx);
        if wake == 0.0 {
            cui_web_schedule_frame(cur_handle);
        } else if wake > 0.0 && wake.is_finite() {
            cui_web_schedule_wakeup(cur_handle, (wake as f64) * 1000.0);
        }
    }
}

unsafe extern "C" fn cb_resize(user: *mut c_void, css_w: f32, css_h: f32, dpr: f32) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    if !viewport_ok(css_w, css_h, dpr) {
        return;
    }
    inner.css_w.set(css_w);
    inner.css_h.set(css_h);
    inner.dpr.set(dpr);
    ffi::cui_set_viewport(inner.ctx, css_w, css_h, dpr);
    inner.force_present.set(true);
    schedule(inner);
}

unsafe extern "C" fn cb_pointer_move(user: *mut c_void, x: f32, y: f32) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    ffi::cui_input_mouse_move(inner.ctx, x, y);
    schedule(inner);
}

unsafe extern "C" fn cb_pointer_button(user: *mut c_void, button: c_int, down: c_int, x: f32, y: f32) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    ffi::cui_input_mouse_move(inner.ctx, x, y);
    ffi::cui_input_mouse_button(inner.ctx, button, down != 0);
    schedule(inner);
}

unsafe extern "C" fn cb_pointer_leave(user: *mut c_void) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    ffi::cui_input_mouse_leave(inner.ctx);
    schedule(inner);
}

unsafe extern "C" fn cb_wheel(user: *mut c_void, dx: f32, dy: f32, x: f32, y: f32) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    ffi::cui_input_mouse_move(inner.ctx, x, y);
    ffi::cui_input_scroll(inner.ctx, dx, dy);
    schedule(inner);
}

unsafe extern "C" fn cb_key(user: *mut c_void, key: c_int, down: c_int, mods: c_int) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    ffi::cui_input_key(inner.ctx, key, down != 0, mods);
    schedule(inner);
}

unsafe extern "C" fn cb_text(user: *mut c_void, utf8: *const u8, len: usize) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    if utf8.is_null() || len == 0 {
        return;
    }
    let inner = guard.inner();
    let slice = core::slice::from_raw_parts(utf8, len);
    let mut nul = Vec::with_capacity(len + 1);
    copy_sanitized_cstr(&mut nul, slice);
    if nul.len() > 1 {
        ffi::cui_input_text(inner.ctx, nul.as_ptr() as *const c_char);
        schedule(inner);
    }
}

unsafe extern "C" fn cb_paste(user: *mut c_void, utf8: *const u8, len: usize, mods: c_int) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    let slice = if utf8.is_null() || len == 0 { &[] } else { core::slice::from_raw_parts(utf8, len) };
    {
        let mut clip = inner.clipboard.borrow_mut();
        copy_sanitized_cstr(&mut clip, slice);
    }
    let key_v = ffi::cui_key::CUI_KEY_V as u32 as c_int;
    ffi::cui_input_key(inner.ctx, key_v, true, mods);
    ffi::cui_input_key(inner.ctx, key_v, false, mods);
    schedule(inner);
}

unsafe extern "C" fn cb_focus(user: *mut c_void, focused: c_int) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    ffi::cui_input_focus(inner.ctx, focused != 0);
    schedule(inner);
}

unsafe extern "C" fn cb_theme(user: *mut c_void, dark: c_int) {
    let Some(guard) = CallbackGuard::enter(user) else {
        return;
    };
    let inner = guard.inner();
    if inner.follow_system_theme {
        let mode = if dark != 0 { ThemeMode::Dark } else { ThemeMode::Light };
        ffi::cui_set_theme(inner.ctx, mode.to_ffi());
        schedule(inner);
    }
}

unsafe extern "C" fn plat_set_clipboard(user: *mut c_void, utf8: *const c_char) {
    if user.is_null() {
        return;
    }
    let inner = &*(user as *const CanvasInner);
    let mut clip = inner.clipboard.borrow_mut();
    if utf8.is_null() {
        clip.clear();
        clip.push(0);
    } else {
        let bytes = CStr::from_ptr(utf8).to_bytes();
        copy_sanitized_cstr(&mut clip, bytes);
        cui_web_set_clipboard(clip.as_ptr() as *const c_char);
    }
}

unsafe extern "C" fn plat_get_clipboard(user: *mut c_void) -> *const c_char {
    if user.is_null() {
        return ptr::null();
    }
    let inner = &*(user as *const CanvasInner);
    let clip = inner.clipboard.borrow();
    clip.as_ptr() as *const c_char
}

unsafe extern "C" fn plat_set_cursor(user: *mut c_void, cursor: c_int) {
    if user.is_null() {
        return;
    }
    let inner = &*(user as *const CanvasInner);
    let handle = inner.handle.get();
    if handle != 0 {
        cui_web_set_cursor(handle, cursor);
    }
}

unsafe extern "C" fn plat_draw_emoji(
    _user: *mut c_void,
    utf8: *const c_char,
    len: i32,
    px: i32,
    rgba: *mut u8,
) -> bool {
    cui_web_draw_emoji(utf8, len, px, rgba) != 0
}
