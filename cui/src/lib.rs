//! # cui — safe Rust bindings for CUI
//!
//! [`CUI`](https://github.com/yappologistic/CUI) is an immediate-mode UI
//! library written in C99: you describe the screen with function calls every
//! frame, and CUI lays it out, handles input and draws it. This crate wraps
//! the C API one-to-one, so the C documentation and examples translate
//! directly:
//!
//! | C | Rust |
//! |---|---|
//! | `cui_button(ui, "Save")` | `ui.button("Save")` |
//! | `cui_button(ui, "Save", .variant = CUI_BUTTON_PRIMARY)` | `ui.button_with("Save", &Button { variant: ButtonVariant::Primary, ..Default::default() })` |
//! | `cui_column(ui, .gap = 16) { ... }` | `ui.column(&Column { gap: 16., ..Default::default() }, \|ui\| { ... })` |
//! | `cui_input(ui, "id", buf, sizeof buf)` | `ui.input("id", &mut my_string)` |
//!
//! The app owns its state in plain variables; widgets read and write it
//! through references and return what happened this frame:
//!
//! ```no_run
//! # #[cfg(feature = "app")] { // the window layer; without the `app` feature only cui-sys's ctx API exists
//! # use cui::{App, AppDesc, Button, ButtonVariant, Column, Row, Size};
//!
//! let mut app = App::new(&AppDesc { title: Some("Hello"), width: 420, height: 300, ..Default::default() })
//!     .expect("could not create window");
//! let mut notifications = true;
//! let mut clicks = 0;
//!
//! while app.frame() {
//!     let mut ui = app.ui();
//!     ui.column(&Column { pad: 32., gap: 16., width: Size::FILL, ..Default::default() }, |ui| {
//!         ui.heading("Hello, CUI", 2);
//!         ui.switch("Notifications", &mut notifications);
//!         ui.row(&Row { gap: 8., ..Default::default() }, |ui| {
//!             if ui.button_with("Click me", &Button { variant: ButtonVariant::Primary, ..Default::default() }) {
//!                 clicks += 1;
//!             }
//!             ui.text(format!("Clicked {clicks} times"));
//!         });
//!     });
//! }
//! # }
//! ```
//!
//! Strings passed to widgets may be temporaries: they are copied into a
//! per-frame arena that lives exactly as long as CUI needs them. The
//! exceptions are strings C keeps as they stand and reads again when the
//! frame is *drawn*, after your code has returned — make them `'static`
//! literals or hand them through [`Ui::cstr`](crate::Ui::cstr) (or
//! [`Ui::arena`](crate::Ui::arena)'s `cstr_array`, for label arrays),
//! whose arena outlives the draw:
//!
//! - strings inside the raw `cui_*` item structs some widgets take by
//!   slice (`bar_list`'s `label`, `scatter_chart`'s `name`, …);
//! - string fields inside some widgets' raw `opts`, which C copies into
//!   its paint data and dereferences at draw time: `heatmap`'s
//!   `row_labels` and `col_labels`, and the `format` (with
//!   `calendar_heatmap`'s `unit`) of the small charts — `heatmap`,
//!   `calendar_heatmap`, `treemap`, `radar`, `funnel`, `split_bar`,
//!   `activity_rings`, `scatter_chart`, `sankey`, `waffle`,
//!   `ruler_slider`.
//!
//! The same rule covers every raw pointer field of a raw `ffi::*_opts`
//! struct: it must be null (the zeroed struct's "option off") or point at
//! memory that stays valid for as long as C reads it — through the call at
//! least, and for the widgets above through the draw. The binding checks
//! what it can (string contents, printf formats, slice lengths); a raw
//! pointer it did not allocate is the caller's, which is why the generated
//! methods that hand C such a type are `unsafe fn` with a `# Safety`
//! contract: a safe signature would let a pointer to a dropped local
//! compile with no `unsafe` anywhere, and the crash would be reachable
//! from safe code. The checked option structs of this crate (the `*_with`
//! methods) are the safe path; [`Ui::cstr`](crate::Ui::cstr) hands out
//! frame-lived strings for the raw ones. A garbage pointer through the raw
//! layer no longer compiles — this is the regression test (it failed with a
//! segfault when the wrappers were safe):
//!
//! ```compile_fail
//! # use cui::cui_sys as ffi;
//! # fn f(ui: &mut cui::Ui) {
//! let opts = ffi::cui_bar_list_opts { format: 0x1usize as *const core::ffi::c_char, ..Default::default() };
//! ui.bar_list("b", &[], &opts);
//! # }
//! ```
//!
//! A `format` field of a raw `opts` struct is a printf format, which C
//! hands to `vsnprintf` with one `double`: `%%` and one float conversion
//! (`"%.1f"`) are all it may hold — anything else makes printf read an
//! argument that was never passed. The option structs of this crate check
//! theirs and panic on the rest, and so does every method that takes a raw
//! opts struct (`tour`'s `count_format` is the exception: C passes it two
//! ints, and that is all it may hold).
//!
//! State owned by CUI (scroll positions, focus, hover fades) is keyed by
//! each widget's id — see the "Identity" notes in the C header:
//! `"Label##key"` and `"Label###key"` work exactly as in C.
//!
//! An `App` stays on the thread that created it and is used from that one
//! thread (as in C: a `cui_ctx` is not thread safe; several apps may each
//! live on their own thread), so it is neither `Send` nor `Sync`. This crate
//! binds CUI's own window layer (`cui_app_*`); see `cui-sys` for the raw
//! FFI, including the renderer SPI for bringing your own window.

#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

#[macro_use]
mod types;

mod arena;
mod draw;
mod ext;
mod gen_safe;
mod icons;
mod opts;
mod opts2;
#[cfg(test)]
mod test_support;

pub use arena::Arena;
pub use draw::*;
pub use ext::{
    date_from_days, date_to_days, date_today, http_method_name, http_reason, key_name, log_get,
    query_op_name,
};
#[cfg(feature = "app")]
pub use ext::file_dialog;
pub use icons::*;
pub use opts::*;
pub use opts2::*;
pub use types::*;

// Re-exported so the raw types the generated methods take (`cui_sys::*_opts`
// and friends) are nameable as `cui::cui_sys::…` without adding the
// `cui-sys` dependency yourself.
pub use cui_sys;

use cui_sys as ffi;
use core::ffi::c_char;
use core::marker::PhantomData;
#[cfg(feature = "app")] // the window layer's; the ctx API takes no c_void
use core::ffi::c_void;
#[cfg(feature = "app")] // App::new's null pointers
use core::ptr;

/// Prepares `value`'s buffer for an in-place edit by CUI.
///
/// CUI reads the current text with `strlen` and writes a NUL-terminated
/// string back, bounded by the buffer's capacity. The buffer is grown to at
/// least `reserve` bytes when it is smaller, and filled with NULs, so the
/// read-back never has to look at uninitialized bytes.
pub(crate) fn begin_c_string(value: &mut String, reserve: usize) {
    // C reads the buffer with strlen: a NUL in the middle would make it stop
    // there and write back only the prefix — silently dropping the rest.
    assert!(
        !value.contains('\0'),
        "CUI strings must not contain NUL bytes: everything after the first one would be silently dropped: {value:?}"
    );
    if value.capacity() < reserve {
        // capacity >= len always, so len < reserve here: the growth asked
        // for is positive
        value.reserve(reserve - value.len());
    }
    if value.capacity() == value.len() {
        // a full buffer has no room for the terminating NUL
        value.reserve(1);
    }
    let cap = value.capacity();
    // NUL-terminate the text and fill the rest of the buffer.
    unsafe { value.as_mut_vec().resize(cap, 0) };
}

/// Reads back the NUL-terminated text CUI wrote into `value`'s buffer.
///
/// The text lives in `value`'s own allocation, so it must not be copied onto
/// itself: `String::push_str` asks `ptr::copy_nonoverlapping` to copy a
/// range onto itself, which is undefined behaviour. The bytes are already
/// where they belong, so the valid-UTF-8 case only adopts the new length.
pub(crate) fn sync_c_string(value: &mut String) {
    let cap = value.capacity();
    let len = {
        let bytes = unsafe { core::slice::from_raw_parts(value.as_ptr().cast::<u8>(), cap) };
        bytes.iter().position(|&b| b == 0).unwrap_or(cap.saturating_sub(1))
    };
    let valid = {
        let bytes = unsafe { core::slice::from_raw_parts(value.as_ptr().cast::<u8>(), len) };
        core::str::from_utf8(bytes).is_ok()
    };
    if valid {
        // The bytes are in place already; just adopt the new length.
        unsafe { value.as_mut_vec().set_len(len) };
    } else {
        // A clipboard paste or an IME can hand CUI broken UTF-8: keep what
        // is valid.
        let text = {
            let bytes = unsafe { core::slice::from_raw_parts(value.as_ptr().cast::<u8>(), len) };
            String::from_utf8_lossy(bytes).into_owned()
        };
        unsafe { value.as_mut_vec().set_len(0) };
        value.push_str(&text);
    }
}

/// Font roles for [`Text::font`](opts::Text::font) and the font APIs.
pub mod font {
    use cui_sys as ffi;
    // ui_font is a plain int alias in C; constants suffice.
    /// Inter Regular (the default).
    pub const BODY: i32 = ffi::CUI_FONT_BODY;
    /// Inter Medium.
    pub const MEDIUM: i32 = ffi::CUI_FONT_MEDIUM;
    /// Geist Medium, for headings 28pt and up.
    pub const DISPLAY: i32 = ffi::CUI_FONT_DISPLAY;
    /// Geist Mono.
    pub const MONO: i32 = ffi::CUI_FONT_MONO;
    /// Lucide icons.
    pub const ICONS: i32 = ffi::CUI_FONT_ICONS;
}

/// The upstream CUI version compiled into your binary, e.g. `"1.4.0"`.
/// Extracted from the digest-verified release assets pinned in
/// `cui-sys/UPSTREAM.toml`, so it always matches the C code you run.
pub const CUI_VERSION: &str = cui_sys::CUI_VERSION_STRING;

// ----------------------------------------------------------------- App layer

// The window layer: like the `cui_app_*` symbols underneath it, compiled out
// without the `app` feature (an ungated `App` made `--no-default-features`
// builds fail at link time).
#[cfg(feature = "app")]
/// Window and event loop description (C's `cui_app_desc`). Unset fields use
/// CUI's defaults (title "CUI", 1080×720, min 360×280, OpenGL when available).
#[derive(Clone, Debug, Default)]
pub struct AppDesc<'a> {
    /// Window title; `None` uses the CUI default.
    pub title: Option<&'a str>,
    /// Logical size; 0 uses the 1080×720 default.
    pub width: i32,
    /// Logical size; 0 uses the 1080×720 default.
    pub height: i32,
    /// Minimum size; 0 uses the 360×280 default.
    pub min_width: i32,
    /// Minimum size; 0 uses the 360×280 default.
    pub min_height: i32,
    /// Not resizable.
    pub fixed_size: bool,
    /// Render every frame even when idle (games, video).
    pub continuous: bool,
    /// OpenGL: do not wait for the display.
    pub no_vsync: bool,
    /// Create the window hidden (tests).
    pub hidden: bool,
    /// Which renderer to use; `Auto` picks OpenGL, falling back to software.
    pub renderer: RendererKind,
    /// Initial theme.
    pub theme: ThemeMode,
    /// Initial accent color.
    pub accent: Accent,
    /// Use the OS light/dark setting where available.
    pub follow_system_theme: bool,
    /// Linux: the app's ID, the name of its .desktop file without ".desktop".
    pub app_id: Option<&'a str>,
}

#[cfg(feature = "app")]
fn cstring(s: &str) -> Vec<u8> {
    assert!(!s.contains('\0'), "CUI strings must not contain NUL bytes: {s:?}");
    let mut v = Vec::with_capacity(s.len() + 1);
    v.extend_from_slice(s.as_bytes());
    v.push(0);
    v
}

/// Checks a printf format for one value: what CUI's `format` options are.
/// C formats the value with `cui__frame_printf(ui, fmt, (double)v)`, so the
/// format must ask for one `double` and nothing else: a `%s`, `%n` or `%d`
/// makes printf read an argument that was never passed. Panics on anything
/// else; a width or precision over 99 is refused as implausible for a value
/// label (a heuristic, not a memory-safety bound — printf sizes its own
/// output).
pub(crate) fn assert_value_format(s: &str) {
    if let Err(bad) = check_value_format(s) {
        panic!("CUI value format {s:?}: {bad}");
    }
}

/// Checks a raw opts struct's `format` / `x_format` / `y_format` field, a
/// raw C string, before the call hands the struct to C (see
/// [`assert_value_format`]). Null — the option off — is fine.
pub(crate) fn assert_value_format_c(fmt: *const c_char) {
    if let Some(s) = c_format_str(fmt) {
        if let Err(bad) = check_value_format(&s) {
            panic!("CUI raw value format {s:?}: {bad}");
        }
    }
}

/// Checks a raw opts struct's `count_format` (C's `cui_tour_opts`): C
/// formats it with two plain ints, so at most two int conversions is all it
/// may hold. Null is fine.
pub(crate) fn assert_count_format_c(fmt: *const c_char) {
    if let Some(s) = c_format_str(fmt) {
        if let Err(bad) = check_count_format(&s) {
            panic!("CUI raw count format {s:?}: {bad}");
        }
    }
}

/// The C string at `fmt`, if any — null means the option is off. Panics on
/// invalid UTF-8: CUI strings are UTF-8 by contract, and the check would
/// otherwise split a multi-byte character.
fn c_format_str(fmt: *const c_char) -> Option<String> {
    if fmt.is_null() {
        return None;
    }
    let bytes = unsafe { core::ffi::CStr::from_ptr(fmt) }.to_bytes();
    Some(
        core::str::from_utf8(bytes)
            .unwrap_or_else(|_| panic!("CUI format is not UTF-8: {bytes:?}"))
            .to_owned(),
    )
}

/// What is wrong with `s` as a one-value printf format.
fn check_value_format(s: &str) -> Result<(), &'static str> {
    check_format_for(
        s,
        b"fFeEgGaA",
        1,
        "only a float conversion is allowed (%f, %e, %g, ... with the flags -+ #0, a width and a precision): CUI passes one double",
        "more than one conversion: CUI passes one double",
    )
}

/// What is wrong with `s` as a two-int printf format (`count_format`).
fn check_count_format(s: &str) -> Result<(), &'static str> {
    check_format_for(
        s,
        b"diuxX",
        2,
        "only int conversions are allowed (%d, %i, %u, %x, %X with the flags -+ #0, a width and a precision): CUI passes two ints",
        "more than two conversions: CUI passes two ints",
    )
}

/// What is wrong with `s` as a printf format that gets at most `max`
/// arguments, each a conversion out of `allowed`.
fn check_format_for(s: &str, allowed: &[u8], max: usize, not_allowed: &'static str, too_many: &'static str) -> Result<(), &'static str> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut conversions = 0;
    while i < b.len() {
        if b[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        if b.get(i) == Some(&b'%') {
            i += 1; // a literal percent sign
            continue;
        }
        while matches!(b.get(i), Some(b'-' | b'+' | b' ' | b'#' | b'0')) {
            i += 1;
        }
        i = digits_at_most(b, i)?;
        if b.get(i) == Some(&b'.') {
            i = digits_at_most(b, i + 1)?;
        }
        // A length modifier changes what printf reads, and CUI passes plain
        // values. `l` is the one exception for the float conversions
        // (`%lf` reads the same slot as `%f`).
        if let Some(&c) = b.get(i) {
            if b"lhqzjt".contains(&c) {
                if allowed.contains(&b'f') && c == b'l' {
                    i += 1;
                } else {
                    return Err("a length modifier changes what printf reads, and CUI passes plain arguments");
                }
            }
        }
        match b.get(i) {
            Some(c) if allowed.contains(c) => i += 1,
            _ => return Err(not_allowed),
        }
        conversions += 1;
        if conversions > max {
            return Err(too_many);
        }
    }
    Ok(())
}

/// `i` moved past a run of digits standing for at most 99; `*` is refused.
fn digits_at_most(b: &[u8], mut i: usize) -> Result<usize, &'static str> {
    if b.get(i) == Some(&b'*') {
        return Err("`*` takes its value from an argument CUI does not pass");
    }
    let mut n = 0u32;
    while let Some(&d) = b.get(i).filter(|d| d.is_ascii_digit()) {
        n = n.saturating_mul(10).saturating_add(u32::from(d - b'0'));
        i += 1;
    }
    if n > 99 {
        return Err("a width or precision over 99");
    }
    Ok(i)
}

/// A native window with an event loop and a renderer (C's `cui_app`).
///
/// The classic loop, matching C:
///
/// ```no_run
/// # use cui::{App, AppDesc};
/// # let mut app = App::new(&AppDesc::default()).unwrap();
/// while app.frame() {
///     let mut ui = app.ui();
///     // ... describe the screen ...
/// }
/// ```
///
/// The app belongs to the thread that created it: a window and its GL
/// context do not move between threads on Win32 or Cocoa. Create it on the
/// thread that runs its loop (several apps may each have their own).
///
/// ```compile_fail
/// # use cui::App;
/// fn moves_between_threads<T: Send>(_: T) {}
/// fn f(app: App) { moves_between_threads(app) }
/// ```
#[cfg(feature = "app")]
pub struct App {
    ptr: *mut ffi::cui_app,
    arena: Arena,
}

#[cfg(feature = "app")]
impl Drop for App {
    /// Destroys the window, the GL context and the CUI context, so an early
    /// return or a panic in a manual `new`/`frame` loop does not leak them.
    /// (Fields drop afterwards: the arena outlives the C teardown.)
    fn drop(&mut self) {
        unsafe { ffi::cui_app_destroy(self.ptr) }
    }
}

// No `Send` for App: the raw pointer already keeps it on its thread, and a
// window cannot be destroyed from the thread that did not create it.

#[cfg(feature = "app")]
impl App {
    /// Creates the window. Returns `None` when CUI could not (no display, no
    /// GL/software fallback, ...), like a `NULL` from `cui_app_create`.
    pub fn new(desc: &AppDesc) -> Option<App> {
        let title = desc.title.map(cstring);
        let app_id = desc.app_id.map(cstring);
        let d = ffi::cui_app_desc {
            title: title.as_ref().map_or(ptr::null(), |t| t.as_ptr() as *const c_char),
            width: desc.width,
            height: desc.height,
            min_width: desc.min_width,
            min_height: desc.min_height,
            fixed_size: desc.fixed_size,
            continuous: desc.continuous,
            no_vsync: desc.no_vsync,
            hidden: desc.hidden,
            renderer: match desc.renderer {
                RendererKind::Auto => ffi::cui_renderer_kind::CUI_RENDERER_AUTO,
                RendererKind::OpenGL => ffi::cui_renderer_kind::CUI_RENDERER_OPENGL,
                RendererKind::Software => ffi::cui_renderer_kind::CUI_RENDERER_SOFTWARE,
            },
            theme: match desc.theme {
                ThemeMode::Light => ffi::cui_theme_mode::CUI_THEME_LIGHT,
                ThemeMode::Dark => ffi::cui_theme_mode::CUI_THEME_DARK,
            },
            accent: desc.accent.to_ffi(),
            follow_system_theme: desc.follow_system_theme,
            app_id: app_id.as_ref().map_or(ptr::null(), |t| t.as_ptr() as *const c_char),
        };
        let ptr = unsafe { ffi::cui_app_create(&d) };
        (!ptr.is_null()).then(|| App { ptr, arena: Arena::new() })
    }

    /// Creates the app, calls `frame` until the window closes, destroys it,
    /// and returns the exit code. The Rust equivalent of `cui_app_run`, with
    /// a closure instead of a C function pointer.
    pub fn run(desc: &AppDesc, mut frame: impl FnMut(&mut Ui)) -> i32 {
        let mut app = match App::new(desc) {
            Some(app) => app,
            None => return 1,
        };
        while app.frame() {
            frame(&mut app.ui());
        }
        app.destroy();
        0
    }

    /// Presents the previous frame, waits for input or animation, begins a
    /// new frame. Returns false once the window was closed or [`App::quit`]
    /// was called. The frame arena (widget strings) is recycled here.
    pub fn frame(&mut self) -> bool {
        let ok = unsafe { ffi::cui_app_frame(self.ptr) };
        self.arena.reset();
        ok
    }

    /// The UI context for the current frame. Borrowed from the app; all
    /// widgets are methods on it.
    pub fn ui(&mut self) -> Ui<'_> {
        Ui { ctx: unsafe { ffi::cui_app_ui(self.ptr) }, arena: &self.arena }
    }

    /// Ends the loop after the current frame: [`App::frame`] returns false.
    pub fn quit(&mut self) {
        unsafe { ffi::cui_app_quit(self.ptr) }
    }

    /// Destroys the window now. Dropping the `App` does the same, so this is
    /// only a way to say so explicitly (and [`App::run`] needs neither).
    pub fn destroy(self) {
        drop(self);
    }

    /// Sets the window title.
    pub fn set_title(&mut self, title: &str) {
        let t = cstring(title);
        unsafe { ffi::cui_app_set_title(self.ptr, t.as_ptr() as *const c_char) }
    }

    /// Sets the window size in logical points.
    pub fn set_size(&mut self, width: i32, height: i32) {
        unsafe { ffi::cui_app_set_size(self.ptr, width, height) }
    }

    /// The window's size in logical points.
    pub fn size(&mut self) -> Vec2 {
        let v = unsafe { ffi::cui_app_size(self.ptr) };
        Vec2 { x: v.x, y: v.y }
    }

    /// True when the software renderer is drawing (no usable OpenGL, or it was asked for).
    pub fn is_software(&mut self) -> bool {
        unsafe { ffi::cui_app_is_software(self.ptr) }
    }

    /// Name of the active backend: "win32", "cocoa", "x11", "sdl2", "glfw".
    pub fn backend(&mut self) -> &'static str {
        unsafe { core::ffi::CStr::from_ptr(ffi::cui_app_backend(self.ptr)).to_str().unwrap_or("") }
    }

    /// Opens a URL or file with the system's default handler.
    pub fn open_url(url: &str) -> bool {
        let u = cstring(url);
        unsafe { ffi::cui_app_open_url(u.as_ptr() as *const c_char) }
    }

    /// The framebuffer size in physical pixels: the window's logical size
    /// times the DPI scale, rounded the way CUI rounds it (so it is right on
    /// 125% and 150% displays, not just whole scale factors). `None` when
    /// the window size is unknown.
    pub fn framebuffer_size(&mut self) -> Option<(u32, u32)> {
        let size = self.size();
        let scale = unsafe { ffi::cui_dpi_scale(ffi::cui_app_ui(self.ptr)) };
        let (w, h) = ((size.x * scale + 0.5) as i32, (size.y * scale + 0.5) as i32);
        // NaN and absurd sizes fall out here too (`as` saturates)
        (w > 0 && h > 0 && w <= 1 << 15 && h <= 1 << 15).then_some((w as u32, h as u32))
    }

    /// Renders the current UI into an RGBA8 buffer, rows top to bottom with
    /// no padding (any backend), and returns `(width, height, pixels)` in
    /// physical pixels. The size is the one CUI rendered at, read back from
    /// CUI itself, so the buffer always matches it. `None` when the window
    /// size is unknown or CUI cannot render.
    pub fn screenshot(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let (mut w, mut h) = self.framebuffer_size()?;
        // CUI checks the buffer against the size of the last frame it
        // finished, then renders the current one and writes at that size.
        // Normally all three agree with `framebuffer_size`. When they do not
        // (a resize between frames, a rounding difference), the first call
        // has finished the frame, so its size is now exact: go again with it.
        for _ in 0..2 {
            let len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
            let mut buf = vec![0u8; len];
            let ok = unsafe { ffi::cui_app_screenshot(self.ptr, buf.as_mut_ptr() as *mut c_void, w as i32, h as i32) };
            let (rw, rh) = self.rendered_size()?;
            if ok && (rw, rh) == (w, h) {
                return Some((w, h, buf));
            }
            (w, h) = (rw, rh);
        }
        None
    }

    /// The pixel size of the last frame CUI finished (its draw data).
    fn rendered_size(&mut self) -> Option<(u32, u32)> {
        let dd = unsafe { ffi::cui_get_draw_data(ffi::cui_app_ui(self.ptr)) };
        if dd.is_null() {
            return None;
        }
        let (w, h) = unsafe { ((*dd).width_px, (*dd).height_px) };
        (w > 0 && h > 0 && w <= 1 << 15 && h <= 1 << 15).then_some((w as u32, h as u32))
    }

    /// [`screenshot`](App::screenshot) without the size: the pixels only,
    /// and only when they are [`framebuffer_size`](App::framebuffer_size)
    /// pixels (`None` otherwise, rather than a buffer of another shape).
    pub fn screenshot_rgba(&mut self) -> Option<Vec<u8>> {
        let size = self.framebuffer_size()?;
        let (w, h, buf) = self.screenshot()?;
        ((w, h) == size).then_some(buf)
    }
}

// ------------------------------------------------------------------ Context

/// Description of a headless [`Context`] — the safe fields of C's
/// `cui_ctx_desc`. The renderer and allocator interfaces C also carries are
/// not exposed here; bring-your-own goes through the `cui-sys` renderer SPI.
#[derive(Clone, Debug, Default)]
pub struct ContextDesc {
    /// Initial theme.
    pub theme: ThemeMode,
    /// Initial accent color.
    pub accent: Accent,
    /// Skip the embedded Inter/Geist/Lucide fonts.
    pub no_default_fonts: bool,
    /// Default text direction.
    pub direction: Direction,
}

/// A headless UI context (C's `cui_create`): CUI's core — layout, widgets,
/// ids, input — with no window and no renderer attached. This is the way to
/// drive widgets from tests: set a viewport, inject the events a window
/// backend would deliver, run frames:
///
/// ```no_run
/// # use cui::{Context, ContextDesc, Key, Mods, MouseButton};
/// # fn f() {
/// let mut ctx = Context::new(&ContextDesc::default()).expect("could not create a context");
/// ctx.set_viewport(800., 600., 1.);
/// ctx.frame(|ui| ui.heading("headless", 2));
/// ctx.input_mouse_move(24., 12.);
/// ctx.input_mouse_button(MouseButton::Left, true);
/// ctx.input_key(Key::Enter, true, Mods::CTRL);
/// ctx.frame(|ui| ui.heading("second frame", 2));
/// # }
/// ```
///
/// Injected input lands in the frame that follows it: a click is
/// [`Context::input_mouse_button`] down before one [`Context::frame`] and
/// `false` before the next. Like [`App`], the context belongs to the thread
/// that created it (a `cui_ctx` is not thread safe), so it is neither `Send`
/// nor `Sync`; its frame strings live for one [`Context::frame`] (the same
/// arena [`App::frame`] recycles).
pub struct Context {
    ptr: *mut ffi::cui_ctx,
    arena: Arena,
}

impl Drop for Context {
    /// Destroys the CUI context, also when a panic unwinds through
    /// [`Context::frame`].
    fn drop(&mut self) {
        unsafe { ffi::cui_destroy(self.ptr) }
    }
}

impl Context {
    /// Creates the context. Returns `None` when CUI could not (out of
    /// memory), like a `NULL` from `cui_create`.
    pub fn new(desc: &ContextDesc) -> Option<Context> {
        let d = ffi::cui_ctx_desc {
            theme: match desc.theme {
                ThemeMode::Light => ffi::CUI_THEME_LIGHT,
                ThemeMode::Dark => ffi::CUI_THEME_DARK,
            },
            accent: desc.accent.to_ffi() as i32,
            no_default_fonts: desc.no_default_fonts,
            direction: desc.direction.to_ffi() as i32,
            ..Default::default() // the renderer/allocator ifaces: none attached
        };
        let ptr = unsafe { ffi::cui_create(&d) };
        (!ptr.is_null()).then(|| Context { ptr, arena: Arena::new() })
    }

    /// The drawable area in logical points and the scale to physical pixels
    /// (C's `cui_set_viewport`). A headless context needs one before its
    /// first frame, or layout has no space to work with.
    pub fn set_viewport(&mut self, width: f32, height: f32, scale: f32) {
        unsafe { ffi::cui_set_viewport(self.ptr, width, height, scale) }
    }

    /// Begins a frame, runs `f` to describe the screen, ends the frame, and
    /// recycles the frame string arena — the headless counterpart of
    /// [`App::frame`] plus [`App::ui`]. The frame runs at 1/60 s per step
    /// (`dt`, what [`Ui::delta_time`](crate::Ui::delta_time) reports).
    pub fn frame(&mut self, f: impl FnOnce(&mut Ui<'_>)) {
        unsafe { ffi::cui_begin_frame(self.ptr, 1. / 60.) };
        f(&mut Ui { ctx: self.ptr, arena: &self.arena });
        unsafe { ffi::cui_end_frame(self.ptr) };
        self.arena.reset();
    }

    /// Injects a mouse move (C's `cui_input_mouse_move`), in logical points.
    pub fn input_mouse_move(&mut self, x: f32, y: f32) {
        unsafe { ffi::cui_input_mouse_move(self.ptr, x, y) }
    }

    /// Injects a mouse button press or release (C's `cui_input_mouse_button`).
    pub fn input_mouse_button(&mut self, button: MouseButton, down: bool) {
        unsafe { ffi::cui_input_mouse_button(self.ptr, button.to_ffi() as i32, down) }
    }

    /// Injects a key press or release with modifiers (C's `cui_input_key`).
    pub fn input_key(&mut self, key: Key, down: bool, mods: Mods) {
        unsafe { ffi::cui_input_key(self.ptr, key.to_ffi() as i32, down, mods.0) }
    }

    /// Injects typed text (C's `cui_input_text`): it reaches the focused
    /// text field next frame; CUI drops control characters.
    pub fn input_text(&mut self, text: &str) {
        unsafe { ffi::cui_input_text(self.ptr, self.arena.cstr(text)) }
    }
}

// ------------------------------------------------------------------ Ui handle

/// The UI context for one frame. Obtained from [`App::ui`]; all components
/// are methods on it. Child handles handed to closures share the same
/// context and arena.
pub struct Ui<'a> {
    pub(crate) ctx: *mut ffi::cui_ctx,
    pub(crate) arena: &'a Arena,
}

// The context is not thread safe (like C's cui_ctx); Ui wraps a raw pointer,
// so it is !Send and !Sync already.
impl<'a> Ui<'a> {
    fn new(ctx: *mut ffi::cui_ctx, arena: &'a Arena) -> Ui<'a> {
        Ui { ctx, arena }
    }

    /// The frame string arena, for building raw `ffi::*_opts` structs whose
    /// pointer fields (labels, formats, item arrays) must stay valid for one
    /// frame. Pointers from `cstr`/`cstr_array`/`struct_array` live until the
    /// frame ends — exactly what a CUI call needs.
    pub fn arena(&self) -> &'a Arena {
        self.arena
    }

    pub(crate) fn cs(&self, s: &impl AsRef<str>) -> *const c_char {
        self.arena.cstr(s.as_ref())
    }

    /// Runs `f` between a container's begin and end, ending the container
    /// even when `f` panics.
    fn scope(&mut self, end: unsafe extern "C" fn(*mut ffi::cui_ctx), f: impl FnOnce(&mut Ui<'a>)) {
        let guard = ScopeGuard { ctx: self.ctx, end };
        f(&mut Ui::new(self.ctx, self.arena));
        drop(guard);
    }

    // ------------------------------------------------------------ containers

    /// A column of children (C's `cui_column` scope).
    pub fn column(&mut self, o: &Column, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_column_begin(self.ctx, &fo) };
        self.scope(ffi::cui_box_end, f);
    }

    /// A row of children (C's `cui_row` scope).
    pub fn row(&mut self, o: &Row, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_row_begin(self.ctx, &fo) };
        self.scope(ffi::cui_box_end, f);
    }

    /// A box with an explicit direction (C's `cui_box` scope). Use
    /// [`Ui::column`] / [`Ui::row`] when you do not need `Dir::Stack`/`Grid`.
    pub fn box_(&mut self, o: &BoxOpts, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_box_begin(self.ctx, &fo) };
        self.scope(ffi::cui_box_end, f);
    }

    /// A bordered surface with generous padding (C's `cui_card` scope).
    /// Returns true when a `hoverable` card was clicked.
    pub fn card(&mut self, o: &Card, f: impl FnOnce(&mut Ui<'a>)) -> bool {
        let fo = o.flatten(self.arena);
        let clicked = unsafe { ffi::cui_card_begin(self.ctx, &fo) };
        self.scope(ffi::cui_card_end, f);
        clicked
    }

    /// A scroll area with smooth scrolling and overlay scrollbars
    /// (C's `cui_scroll` scope).
    pub fn scroll(&mut self, o: &Scroll, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_scroll_begin(self.ctx, &fo) };
        self.scope(ffi::cui_scroll_end, f);
    }

    /// Scrolls the scroll area with the given id to `y` points.
    pub fn scroll_to(&mut self, scroll_id: &str, y: f32) {
        unsafe { ffi::cui_scroll_to(self.ctx, self.cs(&scroll_id), y) }
    }

    /// Flexible space (C's `cui_spacer`).
    pub fn spacer(&mut self) {
        unsafe { ffi::cui_spacer(self.ctx) }
    }

    /// Fixed space in points (C's `cui_gap`).
    pub fn gap(&mut self, size: f32) {
        unsafe { ffi::cui_gap(self.ctx, size) }
    }

    /// A hairline that follows the parent direction (C's `cui_separator`).
    pub fn separator(&mut self) {
        unsafe { ffi::cui_separator(self.ctx) }
    }

    // ---------------------------------------------------------------- text

    /// A line of text (C's `cui_text`). Accepts `&str` or `format!(...)`.
    pub fn text(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_text_ex(self.ctx, self.cs(&text), &ffi::cui_text_opts::default()) }
    }

    /// A line of text with options ([`Text`]).
    pub fn text_with(&mut self, text: impl AsRef<str>, o: &Text) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_text_ex(self.ctx, self.cs(&text), &fo) }
    }

    /// A heading, level 1..4 (C's `cui_heading`).
    pub fn heading(&mut self, text: impl AsRef<str>, level: i32) {
        unsafe { ffi::cui_heading(self.ctx, self.cs(&text), level) }
    }

    /// Medium weight text (C's `cui_label`).
    pub fn label(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_label(self.ctx, self.cs(&text)) }
    }

    /// Secondary color text (C's `cui_secondary`).
    pub fn secondary(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_secondary(self.ctx, self.cs(&text)) }
    }

    /// Small, muted text (C's `cui_muted`).
    pub fn muted(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_muted(self.ctx, self.cs(&text)) }
    }

    /// Inline code (C's `cui_code`).
    pub fn code(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_code(self.ctx, self.cs(&text)) }
    }

    /// A keyboard keycap, e.g. "Ctrl K" (C's `cui_kbd`).
    pub fn kbd(&mut self, keys: impl AsRef<str>) {
        unsafe { ffi::cui_kbd(self.ctx, self.cs(&keys)) }
    }

    /// A hyperlink (C's `cui_link`). Returns true when clicked.
    pub fn link(&mut self, text: impl AsRef<str>) -> bool {
        unsafe { ffi::cui_link(self.ctx, self.cs(&text)) }
    }

    /// An icon at a size in points, in a color (C's `cui_icon`).
    pub fn icon(&mut self, icon: &str, size: f32, color: Color) {
        unsafe { ffi::cui_icon(self.ctx, self.arena.cstr(icon), size, color_to_ffi(color)) }
    }

    // -------------------------------------------------------------- buttons

    /// A button (C's `cui_button`). Returns true when clicked.
    pub fn button(&mut self, label: impl AsRef<str>) -> bool {
        unsafe { ffi::cui_button_ex(self.ctx, self.cs(&label), &ffi::cui_button_opts::default()) }
    }

    /// A button with options ([`Button`]). Returns true when clicked.
    pub fn button_with(&mut self, label: impl AsRef<str>, o: &Button) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_button_ex(self.ctx, self.cs(&label), &fo) }
    }

    /// A square/round button with only an icon (C's `cui_icon_button`).
    /// Returns true when clicked.
    pub fn icon_button(&mut self, icon: &str) -> bool {
        unsafe { ffi::cui_icon_button_ex(self.ctx, self.arena.cstr(icon), &ffi::cui_button_opts::default()) }
    }

    /// An icon button with options. Returns true when clicked.
    pub fn icon_button_with(&mut self, icon: &str, o: &Button) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_icon_button_ex(self.ctx, self.arena.cstr(icon), &fo) }
    }

    // ------------------------------------------------------------ selection

    /// A checkbox (C's `cui_checkbox`). Writes through `value`; returns true when changed.
    pub fn checkbox(&mut self, label: impl AsRef<str>, value: &mut bool) -> bool {
        unsafe { ffi::cui_checkbox_ex(self.ctx, self.cs(&label), value, &ffi::cui_check_opts::default()) }
    }

    /// A checkbox with options ([`Check`]). Returns true when changed.
    pub fn checkbox_with(&mut self, label: impl AsRef<str>, value: &mut bool, o: &Check) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_checkbox_ex(self.ctx, self.cs(&label), value, &fo) }
    }

    /// A switch (C's `cui_switch`). Writes through `value`; returns true when changed.
    pub fn switch(&mut self, label: impl AsRef<str>, value: &mut bool) -> bool {
        unsafe { ffi::cui_switch_ex(self.ctx, self.cs(&label), value, &ffi::cui_check_opts::default()) }
    }

    /// A switch with options. Returns true when changed.
    pub fn switch_with(&mut self, label: impl AsRef<str>, value: &mut bool, o: &Check) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_switch_ex(self.ctx, self.cs(&label), value, &fo) }
    }

    /// A radio button (C's `cui_radio`). Writes the chosen `option` into
    /// `value`; returns true when changed.
    pub fn radio(&mut self, label: impl AsRef<str>, value: &mut i32, option: i32) -> bool {
        unsafe { ffi::cui_radio_ex(self.ctx, self.cs(&label), value, option, &ffi::cui_check_opts::default()) }
    }

    /// A radio button with options. Returns true when changed.
    pub fn radio_with(&mut self, label: impl AsRef<str>, value: &mut i32, option: i32, o: &Check) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_radio_ex(self.ctx, self.cs(&label), value, option, &fo) }
    }

    /// A vertical list of radio buttons (C's `cui_radio_group`).
    /// Returns true when changed.
    pub fn radio_group(&mut self, id: impl AsRef<str>, items: &[&str], index: &mut i32) -> bool {
        unsafe { ffi::cui_radio_group(self.ctx, self.cs(&id), self.arena.cstr_array(items), items.len() as i32, index) }
    }

    /// An elastic slider (C's `cui_slider`). Writes through `value`;
    /// returns true when changed.
    pub fn slider(&mut self, label: impl AsRef<str>, value: &mut f32, min: f32, max: f32) -> bool {
        unsafe { ffi::cui_slider_ex(self.ctx, self.cs(&label), value, min, max, &ffi::cui_slider_opts::default()) }
    }

    /// A slider with options ([`Slider`]). Returns true when changed.
    pub fn slider_with(&mut self, label: impl AsRef<str>, value: &mut f32, min: f32, max: f32, o: &Slider) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_slider_ex(self.ctx, self.cs(&label), value, min, max, &fo) }
    }

    /// A selectable chip (C's `cui_chip`). Writes through `selected`;
    /// returns true when changed.
    pub fn chip(&mut self, label: impl AsRef<str>, selected: &mut bool) -> bool {
        unsafe { ffi::cui_chip_ex(self.ctx, self.cs(&label), selected, &ffi::cui_chip_opts::default()) }
    }

    /// A chip with options. Returns true when changed.
    pub fn chip_with(&mut self, label: impl AsRef<str>, selected: &mut bool, o: &Chip) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_chip_ex(self.ctx, self.cs(&label), selected, &fo) }
    }

    /// A segmented control (C's `cui_segmented`). Writes the chosen index
    /// into `index`; returns true when changed.
    pub fn segmented(&mut self, id: impl AsRef<str>, items: &[&str], index: &mut i32) -> bool {
        unsafe {
            ffi::cui_segmented_ex(self.ctx, self.cs(&id), self.arena.cstr_array(items), items.len() as i32, index, &ffi::cui_segmented_opts::default())
        }
    }

    /// A segmented control with options ([`Segmented`]). Returns true when changed.
    pub fn segmented_with(&mut self, id: impl AsRef<str>, items: &[&str], index: &mut i32, o: &Segmented) -> bool {
        let fo = o.flatten(self.arena, items.len());
        unsafe { ffi::cui_segmented_ex(self.ctx, self.cs(&id), self.arena.cstr_array(items), items.len() as i32, index, &fo) }
    }

    // ----------------------------------------------------------- text input

    /// A single line text field (C's `cui_input`).
    ///
    /// Edits `value` in place. The input limit is `value`'s buffer: a
    /// default `String` gets 63 bytes (about 20 CJK characters), so size it
    /// with `String::with_capacity`, or set [`Input::max_bytes`] on
    /// [`Ui::input_with`] for an explicit limit. Returns what happened this
    /// frame ([`InputFlags`]).
    pub fn input(&mut self, id: impl AsRef<str>, value: &mut String) -> InputFlags {
        self.text_field(ffi::cui_input_ex, id.as_ref(), value, &ffi::cui_input_opts::default(), 0)
    }

    /// A text field with options ([`Input`]).
    pub fn input_with(&mut self, id: impl AsRef<str>, value: &mut String, o: &Input) -> InputFlags {
        let fo = o.flatten(self.arena);
        self.text_field(ffi::cui_input_ex, id.as_ref(), value, &fo, o.max_bytes)
    }

    /// A multi-line text area with word wrap (C's `cui_textarea`).
    pub fn textarea(&mut self, id: impl AsRef<str>, value: &mut String) -> InputFlags {
        self.text_field(ffi::cui_textarea_ex, id.as_ref(), value, &ffi::cui_input_opts::default(), 0)
    }

    /// A text area with options.
    pub fn textarea_with(&mut self, id: impl AsRef<str>, value: &mut String, o: &Input) -> InputFlags {
        let fo = o.flatten(self.arena);
        self.text_field(ffi::cui_textarea_ex, id.as_ref(), value, &fo, o.max_bytes)
    }

    /// A search field with a search icon and a clear button (C's `cui_search`).
    pub fn search(&mut self, id: impl AsRef<str>, value: &mut String) -> InputFlags {
        self.text_field(ffi::cui_search_ex, id.as_ref(), value, &ffi::cui_input_opts::default(), 0)
    }

    /// A search field with options.
    pub fn search_with(&mut self, id: impl AsRef<str>, value: &mut String, o: &Input) -> InputFlags {
        let fo = o.flatten(self.arena);
        self.text_field(ffi::cui_search_ex, id.as_ref(), value, &fo, o.max_bytes)
    }

    fn text_field(
        &mut self,
        f: unsafe extern "C" fn(*mut ffi::cui_ctx, *const c_char, *mut c_char, usize, *const ffi::cui_input_opts) -> i32,
        id: &str,
        value: &mut String,
        opts: &ffi::cui_input_opts,
        max_bytes: usize,
    ) -> InputFlags {
        let idp = self.arena.cstr(id);
        // The input limit is the buffer CUI may write: `max_bytes` bytes
        // when set, otherwise the string's own capacity (a fresh one gets
        // 63 bytes). A limit at or below the current text leaves C's
        // `cap - 1 - len` at or below zero: it would refuse every edit and
        // truncate the text on undo — a field that silently freezes.
        // (Before `begin_c_string`, `len` is still the text's length; after
        // it, `len` is the whole buffer.)
        assert!(
            max_bytes == 0 || max_bytes > value.len(),
            "Input::max_bytes ({max_bytes}) leaves no room for the field's current \
             text ({} bytes): CUI would refuse every edit; size the limit above the \
             text (the terminating NUL included)",
            value.len()
        );
        begin_c_string(value, if max_bytes == 0 { 63 } else { max_bytes });
        let cap = if max_bytes == 0 { value.capacity() } else { max_bytes };
        let flags = unsafe { f(self.ctx, idp, value.as_mut_ptr() as *mut c_char, cap, opts) };
        sync_c_string(value);
        InputFlags::from_bits(flags)
    }

    /// A bounded number field (C's `cui_number`). Writes through `value`;
    /// returns true when it changed.
    pub fn number(&mut self, id: impl AsRef<str>, value: &mut f64, min: f64, max: f64) -> bool {
        unsafe { ffi::cui_number_ex(self.ctx, self.cs(&id), value, min, max, &ffi::cui_number_opts::default()) }
    }

    /// A number field with options ([`Number`]). Returns true when changed.
    pub fn number_with(&mut self, id: impl AsRef<str>, value: &mut f64, min: f64, max: f64, o: &Number) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_number_ex(self.ctx, self.cs(&id), value, min, max, &fo) }
    }

    /// A dropdown select (C's `cui_select`). Writes the chosen index into
    /// `index`; returns true when changed.
    pub fn select(&mut self, id: impl AsRef<str>, items: &[&str], index: &mut i32) -> bool {
        unsafe { ffi::cui_select_ex(self.ctx, self.cs(&id), self.arena.cstr_array(items), items.len() as i32, index, &ffi::cui_select_opts::default()) }
    }

    /// A select with options ([`Select`]). Returns true when changed.
    pub fn select_with(&mut self, id: impl AsRef<str>, items: &[&str], index: &mut i32, o: &Select) -> bool {
        let fo = o.flatten(self.arena, items.len());
        unsafe { ffi::cui_select_ex(self.ctx, self.cs(&id), self.arena.cstr_array(items), items.len() as i32, index, &fo) }
    }

    // ------------------------------------------------------------ navigation

    /// A tab bar (C's `cui_tabs`). Writes the chosen index into `index`;
    /// returns true when changed.
    pub fn tabs(&mut self, id: impl AsRef<str>, items: &[&str], index: &mut i32) -> bool {
        unsafe { ffi::cui_tabs_ex(self.ctx, self.cs(&id), self.arena.cstr_array(items), items.len() as i32, index, &ffi::cui_tabs_opts::default()) }
    }

    /// A tab bar with options ([`Tabs`]). Returns true when changed.
    pub fn tabs_with(&mut self, id: impl AsRef<str>, items: &[&str], index: &mut i32, o: &Tabs) -> bool {
        let fo = o.flatten(self.arena, items.len());
        unsafe { ffi::cui_tabs_ex(self.ctx, self.cs(&id), self.arena.cstr_array(items), items.len() as i32, index, &fo) }
    }

    /// A sidebar navigation item (C's `cui_nav_item`). Returns true when clicked.
    pub fn nav_item(&mut self, label: impl AsRef<str>) -> bool {
        unsafe { ffi::cui_nav_item_ex(self.ctx, self.cs(&label), &ffi::cui_nav_opts::default()) }
    }

    /// A navigation item with options ([`Nav`]). Returns true when clicked.
    pub fn nav_item_with(&mut self, label: impl AsRef<str>, o: &Nav) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_nav_item_ex(self.ctx, self.cs(&label), &fo) }
    }

    /// A section title between navigation items (C's `cui_nav_section`).
    pub fn nav_section(&mut self, title: impl AsRef<str>) {
        unsafe { ffi::cui_nav_section(self.ctx, self.cs(&title)) }
    }

    // --------------------------------------------------------------- overlay

    /// A modal dialog (C's `cui_dialog`). Drawn while `open` is true; closing
    /// it (the x, Esc, a click outside) sets it to false. The closure runs
    /// only while the dialog is open. A footer button does not close it — C
    /// clears `open` for those three ways only — so an action button has the
    /// closure record the choice, and the write-back after the call sets
    /// `open` false (see `examples/todo.rs`).
    pub fn dialog(&mut self, title: impl AsRef<str>, open: &mut bool, f: impl FnOnce(&mut Ui<'a>)) {
        self.dialog_impl(title.as_ref(), open, &ffi::cui_dialog_opts::default(), f);
    }

    /// A modal dialog with options ([`Dialog`]).
    pub fn dialog_with(&mut self, title: impl AsRef<str>, open: &mut bool, o: &Dialog, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        self.dialog_impl(title.as_ref(), open, &fo, f);
    }

    fn dialog_impl(&mut self, title: &str, open: &mut bool, fo: &ffi::cui_dialog_opts, f: impl FnOnce(&mut Ui<'a>)) {
        let is_open = unsafe { ffi::cui_dialog_begin(self.ctx, self.arena.cstr(title), open, fo) };
        if is_open {
            self.scope(ffi::cui_dialog_end, f);
        }
    }

    /// A right-aligned row for dialog actions (C's `cui_dialog_footer` scope).
    /// Call inside a dialog closure.
    pub fn dialog_footer(&mut self, f: impl FnOnce(&mut Ui<'a>)) {
        unsafe { ffi::cui_dialog_footer_begin(self.ctx) };
        self.scope(ffi::cui_dialog_footer_end, f);
    }

    /// Queue a toast (C's `cui_toast`). Use the returned [`ToastHandle`] with
    /// [`Ui::toast_action_clicked`] / [`Ui::toast_dismiss`].
    pub fn toast(&mut self, title: impl AsRef<str>) -> ToastHandle {
        ToastHandle(unsafe { ffi::cui_toast_ex(self.ctx, self.cs(&title), &ffi::cui_toast_opts::default()) })
    }

    /// A toast with options ([`Toast`]).
    pub fn toast_with(&mut self, title: impl AsRef<str>, o: &Toast) -> ToastHandle {
        let fo = o.flatten(self.arena);
        ToastHandle(unsafe { ffi::cui_toast_ex(self.ctx, self.cs(&title), &fo) })
    }

    /// True when the toast's action button was pressed before it started closing.
    pub fn toast_action_clicked(&mut self, handle: ToastHandle) -> bool {
        unsafe { ffi::cui_toast_action_clicked(self.ctx, handle.0) }
    }

    /// Dismiss a toast early.
    pub fn toast_dismiss(&mut self, handle: ToastHandle) {
        unsafe { ffi::cui_toast_dismiss(self.ctx, handle.0) }
    }

    /// A tooltip anchored to the previous component (C's `cui_tooltip`).
    pub fn tooltip(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_tooltip(self.ctx, self.cs(&text)) }
    }

    // ----------------------------------------------------- feedback, display

    /// A small label with a tone (C's `cui_badge`).
    pub fn badge(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_badge_ex(self.ctx, self.cs(&text), &ffi::cui_badge_opts::default()) }
    }

    /// A badge with options ([`Badge`]).
    pub fn badge_with(&mut self, text: impl AsRef<str>, o: &Badge) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_badge_ex(self.ctx, self.cs(&text), &fo) }
    }

    /// An empty state (C's `cui_empty_state`). Returns true when its action
    /// button is clicked.
    pub fn empty_state(&mut self, title: impl AsRef<str>) -> bool {
        unsafe { ffi::cui_empty_state_ex(self.ctx, self.cs(&title), &ffi::cui_empty_opts::default()) }
    }

    /// An empty state with options ([`EmptyState`]). Returns true when its
    /// action button is clicked.
    pub fn empty_state_with(&mut self, title: impl AsRef<str>, o: &EmptyState) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_empty_state_ex(self.ctx, self.cs(&title), &fo) }
    }

    /// A labeled big number (C's `cui_metric`). `value` is the formatted text
    /// to show, e.g. `format!("${}", total)`.
    pub fn metric(&mut self, label: impl AsRef<str>, value: impl AsRef<str>) {
        unsafe { ffi::cui_metric_ex(self.ctx, self.cs(&label), self.cs(&value), &ffi::cui_metric_opts::default()) }
    }

    /// A metric with options ([`Metric`]).
    pub fn metric_with(&mut self, label: impl AsRef<str>, value: impl AsRef<str>, o: &Metric) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_metric_ex(self.ctx, self.cs(&label), self.cs(&value), &fo) }
    }

    /// A progress bar (C's `cui_progress`). `value` is 0..1.
    pub fn progress(&mut self, value: f32) {
        unsafe { ffi::cui_progress_ex(self.ctx, value, &ffi::cui_progress_opts::default()) }
    }

    /// A progress bar with options ([`Progress`]).
    pub fn progress_with(&mut self, value: f32, o: &Progress) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_progress_ex(self.ctx, value, &fo) }
    }

    // --------------------------------------------------------------- charts

    /// A line chart (C's `cui_line_chart`).
    pub fn line_chart(&mut self, id: impl AsRef<str>, series: &[Series]) {
        self.chart_impl(ffi::cui_line_chart_ex, id.as_ref(), series, &ffi::cui_chart_opts::default());
    }

    /// A line chart with options ([`Chart`]).
    pub fn line_chart_with(&mut self, id: impl AsRef<str>, series: &[Series], o: &Chart) {
        let fo = o.flatten(self.arena);
        self.chart_impl(ffi::cui_line_chart_ex, id.as_ref(), series, &fo);
    }

    /// A bar chart (C's `cui_bar_chart`).
    pub fn bar_chart(&mut self, id: impl AsRef<str>, series: &[Series]) {
        self.chart_impl(ffi::cui_bar_chart_ex, id.as_ref(), series, &ffi::cui_chart_opts::default());
    }

    /// A bar chart with options.
    pub fn bar_chart_with(&mut self, id: impl AsRef<str>, series: &[Series], o: &Chart) {
        let fo = o.flatten(self.arena);
        self.chart_impl(ffi::cui_bar_chart_ex, id.as_ref(), series, &fo);
    }

    fn chart_impl(
        &mut self,
        f: unsafe extern "C" fn(*mut ffi::cui_ctx, *const c_char, *const ffi::cui_series, i32, *const ffi::cui_chart_opts),
        id: &str,
        series: &[Series],
        opts: &ffi::cui_chart_opts,
    ) {
        assert!(!series.is_empty());
        let flat: Vec<ffi::cui_series> = series.iter().map(|s| s.flatten(self.arena)).collect();
        unsafe { f(self.ctx, self.arena.cstr(id), flat.as_ptr(), flat.len() as i32, opts) }
    }

    /// A donut chart (C's `cui_donut_chart`). One `values` entry per `labels` entry.
    pub fn donut_chart(&mut self, id: impl AsRef<str>, values: &[f32], labels: &[&str]) {
        self.donut_impl(id.as_ref(), values, labels, &ffi::cui_chart_opts::default());
    }

    /// A donut chart with options ([`Chart`]).
    pub fn donut_chart_with(&mut self, id: impl AsRef<str>, values: &[f32], labels: &[&str], o: &Chart) {
        let fo = o.flatten(self.arena);
        self.donut_impl(id.as_ref(), values, labels, &fo);
    }

    fn donut_impl(&mut self, id: &str, values: &[f32], labels: &[&str], opts: &ffi::cui_chart_opts) {
        assert_eq!(values.len(), labels.len(), "donut chart: one label per value");
        assert!(!values.is_empty());
        unsafe {
            ffi::cui_donut_chart_ex(self.ctx, self.arena.cstr(id), values.as_ptr(), self.arena.cstr_array(labels), values.len() as i32, opts)
        }
    }

    /// A small inline chart (C's `cui_sparkline`).
    pub fn sparkline(&mut self, values: &[f32], width: Size, height: f32, color: Color) {
        assert!(!values.is_empty());
        unsafe { ffi::cui_sparkline(self.ctx, values.as_ptr(), values.len() as i32, size_to_ffi(width), height, color_to_ffi(color)) }
    }

    // --------------------------------------------------------------- table

    /// Begins a table (C's `cui_table`). Returns true when rows should be
    /// built; pair with [`Ui::table_end`] — or use [`Ui::table`], which wraps
    /// the pair in a closure that is ended even when it panics:
    ///
    /// ```no_run
    /// # use cui::{Table, TableColumn, Ui};
    /// # fn f(ui: &mut Ui) {
    /// if ui.table_begin("orders", &[TableColumn { title: "Name", ..Default::default() }], &mut Table::default()) {
    ///     ui.table_row(false);
    ///     ui.table_cell_text("Alice");
    ///     ui.table_end();
    /// }
    /// # }
    /// ```
    pub fn table_begin(&mut self, id: impl AsRef<str>, columns: &[TableColumn], o: &mut Table) -> bool {
        assert!(!columns.is_empty());
        let flat: Vec<ffi::cui_table_column> = columns.iter().map(|c| c.flatten(self.arena)).collect();
        let fo = o.flatten(self.arena);
        // C keeps the column pointer and reads it in every later
        // `cui_table_cell`, so the array must live as long as the frame.
        let cols = self.arena.struct_array(&flat);
        unsafe { ffi::cui_table_begin_ex(self.ctx, self.arena.cstr(id.as_ref()), cols, flat.len() as i32, &fo) }
    }

    /// Begins a row. Returns true when the row is clicked.
    pub fn table_row(&mut self, selected: bool) -> bool {
        unsafe { ffi::cui_table_row(self.ctx, selected) }
    }

    /// Begins the next cell; put components inside, ended implicitly by the
    /// next cell or row.
    pub fn table_cell(&mut self) {
        unsafe { ffi::cui_table_cell(self.ctx) }
    }

    /// A cell with plain text (C's `cui_table_cell_text`).
    pub fn table_cell_text(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_table_cell_text(self.ctx, self.cs(&text)) }
    }

    /// Ends the table opened by [`Ui::table_begin`].
    pub fn table_end(&mut self) {
        unsafe { ffi::cui_table_end(self.ctx) }
    }

    /// A table (C's `cui_table`): begins it, runs `f` to build the rows when
    /// it is open, and ends it even when `f` panics. The closure form of
    /// [`Ui::table_begin`] + [`Ui::table_end`]:
    ///
    /// ```no_run
    /// # use cui::{Table, TableColumn, Ui};
    /// # fn f(ui: &mut Ui) {
    /// ui.table("orders", &[TableColumn { title: "Name", ..Default::default() }], &mut Table::default(), |ui| {
    ///     ui.table_row(false);
    ///     ui.table_cell_text("Alice");
    /// });
    /// # }
    /// ```
    pub fn table(&mut self, id: impl AsRef<str>, columns: &[TableColumn], o: &mut Table, f: impl FnOnce(&mut Ui<'a>)) {
        if self.table_begin(id, columns, o) {
            self.scope(ffi::cui_table_end, f);
        }
    }

    // ------------------------------------------------------------- identity

    /// Makes an id from a string (C's `cui_make_id`).
    pub fn make_id(&mut self, s: impl AsRef<str>) -> u32 {
        unsafe { ffi::cui_make_id(self.ctx, self.cs(&s)) }
    }

    /// Pushes a string id scope, so widgets made in a loop get distinct ids
    /// (C's `cui_push_id`). The returned guard pops the scope when dropped.
    ///
    /// The guard only ties the pop to a drop, not to lexical nesting: ids
    /// pop in *drop* order, so holding two guards and dropping the outer
    /// one first (or dropping one after an explicit [`Ui::pop_id`]) pops
    /// the wrong scope. When the scope can be a closure, prefer
    /// [`Ui::id_scope`], which cannot get this wrong.
    pub fn push_id(&mut self, s: impl AsRef<str>) -> PopId<'a> {
        unsafe { ffi::cui_push_id(self.ctx, self.cs(&s)) };
        PopId { ctx: self.ctx, _frame: PhantomData }
    }

    /// Pushes an integer id scope (C's `cui_push_id_int`), e.g. a loop
    /// index. The same drop-order caveat as [`Ui::push_id`] applies; prefer
    /// [`Ui::id_scope_int`] where a closure fits.
    pub fn push_id_int(&mut self, value: i32) -> PopId<'a> {
        unsafe { ffi::cui_push_id_int(self.ctx, value) };
        PopId { ctx: self.ctx, _frame: PhantomData }
    }

    /// Runs `f` inside a string id scope, popping it afterwards — even when
    /// `f` panics (C's `cui_id_scope` macro). The closure form of
    /// [`Ui::push_id`]: the pop cannot land on the wrong scope.
    pub fn id_scope(&mut self, s: impl AsRef<str>, f: impl FnOnce(&mut Ui<'a>)) {
        unsafe { ffi::cui_push_id(self.ctx, self.cs(&s)) };
        self.scope(ffi::cui_pop_id, f);
    }

    /// Runs `f` inside an integer id scope, popping it afterwards — even
    /// when `f` panics (C's `cui_id_scope` around `cui_push_id_int`). The
    /// closure form of [`Ui::push_id_int`].
    pub fn id_scope_int(&mut self, value: i32, f: impl FnOnce(&mut Ui<'a>)) {
        unsafe { ffi::cui_push_id_int(self.ctx, value) };
        self.scope(ffi::cui_pop_id, f);
    }

    /// Pops an id scope explicitly (normally the [`PopId`] guard does it).
    pub fn pop_id(&mut self) {
        unsafe { ffi::cui_pop_id(self.ctx) }
    }

    /// The id of the most recent component (for tooltips, popovers).
    pub fn last_id(&mut self) -> u32 {
        unsafe { ffi::cui_last_id(self.ctx) }
    }

    /// The rectangle of the most recent component.
    pub fn last_rect(&mut self) -> Rect {
        let r = unsafe { ffi::cui_last_rect(self.ctx) };
        Rect { x: r.x, y: r.y, w: r.w, h: r.h }
    }

    /// Rectangle of any component or box id from the latest layout.
    pub fn get_rect(&mut self, id: u32) -> Rect {
        let r = unsafe { ffi::cui_get_rect(self.ctx, id) };
        Rect { x: r.x, y: r.y, w: r.w, h: r.h }
    }

    /// True when the most recent component is hovered.
    pub fn last_hovered(&mut self) -> bool {
        unsafe { ffi::cui_last_hovered(self.ctx) }
    }

    /// Disables every widget built while the returned guard is alive
    /// (C's `cui_push_disabled`). The same drop-order caveat as
    /// [`Ui::push_id`] applies; prefer [`Ui::disabled_scope`] where a
    /// closure fits.
    pub fn disabled(&mut self, disabled: bool) -> PopDisabled<'a> {
        unsafe { ffi::cui_push_disabled(self.ctx, disabled) };
        PopDisabled { ctx: self.ctx, _frame: PhantomData }
    }

    /// Builds widgets inside `f` with the disabled flag pushed, restoring
    /// the stack afterwards — even when `f` panics (C's
    /// `cui_disabled_scope`).
    pub fn disabled_scope(&mut self, disabled: bool, f: impl FnOnce(&mut Ui<'a>)) {
        unsafe { ffi::cui_push_disabled(self.ctx, disabled) };
        self.scope(ffi::cui_pop_disabled, f);
    }

    // ---------------------------------------------------------------- input

    /// True when the key was pressed this frame, with repeat (C's `cui_key_pressed`).
    pub fn key_pressed(&mut self, key: Key) -> bool {
        unsafe { ffi::cui_key_pressed(self.ctx, key.to_ffi()) }
    }

    /// True while the key is held down (C's `cui_key_down`).
    pub fn key_down(&mut self, key: Key) -> bool {
        unsafe { ffi::cui_key_down(self.ctx, key.to_ffi()) }
    }

    /// True when the modifier+key shortcut was pressed this frame, e.g.
    /// `ui.shortcut(Mods::PRIMARY, Key::K)` (C's `cui_shortcut`).
    pub fn shortcut(&mut self, mods: Mods, key: Key) -> bool {
        unsafe { ffi::cui_shortcut(self.ctx, mods.0, key.to_ffi()) }
    }

    /// The modifier keys held this frame (C's `cui_key_mods`).
    pub fn key_mods(&mut self) -> Mods {
        Mods(unsafe { ffi::cui_key_mods(self.ctx) })
    }

    /// The mouse position in logical points (C's `cui_mouse_pos`).
    pub fn mouse_pos(&mut self) -> Vec2 {
        let v = unsafe { ffi::cui_mouse_pos(self.ctx) };
        Vec2 { x: v.x, y: v.y }
    }

    /// True while the button is held down (C's `cui_mouse_down`).
    pub fn mouse_down(&mut self, b: MouseButton) -> bool {
        unsafe { ffi::cui_mouse_down(self.ctx, b.to_ffi()) }
    }

    /// True when the button was pressed this frame (C's `cui_mouse_clicked`).
    pub fn mouse_clicked(&mut self, b: MouseButton) -> bool {
        unsafe { ffi::cui_mouse_clicked(self.ctx, b.to_ffi()) }
    }

    /// True when a text field has keyboard focus, so the app should not treat
    /// typing as shortcuts (C's `cui_wants_keyboard`).
    pub fn wants_keyboard(&mut self) -> bool {
        unsafe { ffi::cui_wants_keyboard(self.ctx) }
    }

    /// True when the mouse is over a component that uses it (C's `cui_wants_mouse`).
    pub fn wants_mouse(&mut self) -> bool {
        unsafe { ffi::cui_wants_mouse(self.ctx) }
    }

    // ---------------------------------------------------------------- theme

    /// Switches the theme with a smooth animation (C's `cui_set_theme`).
    pub fn set_theme(&mut self, mode: ThemeMode) {
        unsafe { ffi::cui_set_theme(self.ctx, mode.to_ffi()) }
    }

    /// The current theme mode (C's `cui_get_theme_mode`).
    pub fn theme_mode(&mut self) -> ThemeMode {
        match unsafe { ffi::cui_get_theme_mode(self.ctx) } {
            ffi::cui_theme_mode::CUI_THEME_DARK => ThemeMode::Dark,
            _ => ThemeMode::Light,
        }
    }

    /// Sets the accent color (C's `cui_set_accent`).
    pub fn set_accent(&mut self, accent: Accent) {
        unsafe { ffi::cui_set_accent(self.ctx, accent.to_ffi()) }
    }

    /// The current accent (C's `cui_get_accent`).
    pub fn accent(&mut self) -> Accent {
        Accent::from_ffi(unsafe { ffi::cui_get_accent(self.ctx) })
    }

    /// Resolves a semantic color (a token) against the active theme
    /// (C's `cui_color_of`).
    pub fn color_of(&mut self, c: Color) -> Color {
        color_from_ffi(unsafe { ffi::cui_color_of(self.ctx, color_to_ffi(c)) })
    }

    /// The viewport size in logical points (C's `cui_viewport_size`).
    pub fn viewport_size(&mut self) -> Vec2 {
        let v = unsafe { ffi::cui_viewport_size(self.ctx) };
        Vec2 { x: v.x, y: v.y }
    }

    /// The DPI scale: 2.0 on a typical retina display (C's `cui_dpi_scale`).
    pub fn dpi_scale(&mut self) -> f32 {
        unsafe { ffi::cui_dpi_scale(self.ctx) }
    }

    /// Asks for a frame even with no input (C's `cui_request_redraw`), for
    /// things that keep moving.
    pub fn request_redraw(&mut self) {
        unsafe { ffi::cui_request_redraw(self.ctx) }
    }

    /// Seconds since the previous frame (C's `cui_delta_time`).
    pub fn delta_time(&mut self) -> f32 {
        unsafe { ffi::cui_delta_time(self.ctx) }
    }

    /// Seconds since the context was created (C's `cui_time`).
    pub fn time(&mut self) -> f64 {
        unsafe { ffi::cui_time(self.ctx) }
    }
}

/// Pops an id scope when dropped (see [`Ui::push_id`] / [`Ui::push_id_int`]).
#[must_use = "the id scope is popped when the guard is dropped"]
pub struct PopId<'a> {
    ctx: *mut ffi::cui_ctx,
    _frame: PhantomData<&'a ()>,
}

impl Drop for PopId<'_> {
    fn drop(&mut self) {
        unsafe { ffi::cui_pop_id(self.ctx) }
    }
}

/// Restores the disabled stack when dropped (see [`Ui::disabled`]).
#[must_use = "the disabled state is restored when the guard is dropped"]
pub struct PopDisabled<'a> {
    ctx: *mut ffi::cui_ctx,
    _frame: PhantomData<&'a ()>,
}

impl Drop for PopDisabled<'_> {
    fn drop(&mut self) {
        unsafe { ffi::cui_pop_disabled(self.ctx) }
    }
}

/// A queued toast (see [`Ui::toast`]). Keep the handle to detect action
/// clicks and to dismiss early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToastHandle(i32);

struct ScopeGuard {
    ctx: *mut ffi::cui_ctx,
    end: unsafe extern "C" fn(*mut ffi::cui_ctx),
}

impl Drop for ScopeGuard {
    fn drop(&mut self) {
        // Runs on unwind too, keeping CUI's container stack balanced.
        unsafe { (self.end)(self.ctx) }
    }
}

#[cfg(test)]
mod capability_cfg_tests {
    /// The DEP_CUI_* → cfg pipe works end to end: with the 1.4
    /// pin, the 1.4 gate is set and gates further up the ladder are not.
    #[cfg(cui_ge_1_4)]
    #[test]
    fn capability_cfg_flows() {
        // cfg! folds to a constant on purpose: the point is that the gate
        // was set by the build script at all.
        #[allow(clippy::assertions_on_constants)]
        {
            assert!(cfg!(cui_ge_1_4));
            assert!(!cfg!(cui_ge_1_9));
        }
    }
}

#[cfg(test)]
mod c_string_tests {
    use super::{begin_c_string, sync_c_string};

    /// Writes `text` into the buffer the way CUI does: in place, NUL-terminated.
    fn c_write(buf: *mut u8, text: &[u8]) {
        unsafe { buf.copy_from_nonoverlapping(text.as_ptr(), text.len()) };
    }

    #[test]
    fn reads_back_what_cui_wrote() {
        let mut value = String::with_capacity(64);
        value.push_str("old");
        begin_c_string(&mut value, 64);
        c_write(value.as_mut_ptr(), b"new\0");
        sync_c_string(&mut value);
        assert_eq!(value, "new");
    }

    #[test]
    fn an_untouched_field_keeps_its_text() {
        let mut value = String::with_capacity(64);
        value.push_str("old");
        begin_c_string(&mut value, 64);
        sync_c_string(&mut value);
        assert_eq!(value, "old");
    }

    #[test]
    fn an_empty_field_stays_empty() {
        let mut value = String::with_capacity(64);
        begin_c_string(&mut value, 64);
        sync_c_string(&mut value);
        assert_eq!(value, "");
    }

    #[test]
    fn broken_utf8_keeps_what_is_valid() {
        let mut value = String::with_capacity(64);
        begin_c_string(&mut value, 64);
        c_write(value.as_mut_ptr(), b"a\xffb\0");
        sync_c_string(&mut value);
        assert_eq!(value, "a\u{fffd}b");
    }

    #[test]
    fn a_full_buffer_still_gets_room_for_the_nul() {
        // len == capacity: nothing to resize into, so CUI's strlen would
        // run off the end of the allocation
        let mut value = String::with_capacity(3);
        value.push_str("abc");
        let cap_before = value.capacity();
        assert_eq!(cap_before, value.len(), "test setup: the String must be exactly full");
        begin_c_string(&mut value, 64);
        assert!(value.capacity() > 3);
        let bytes = unsafe { core::slice::from_raw_parts(value.as_ptr(), value.len()) };
        assert_eq!(&bytes[..3], b"abc");
        assert_eq!(bytes[3], 0);
        sync_c_string(&mut value);
        assert_eq!(value, "abc");
    }

    #[test]
    fn the_buffer_is_terminated_for_cui() {
        let mut value = String::with_capacity(64);
        value.push_str("abc");
        begin_c_string(&mut value, 64);
        // CUI reads the field with strlen: the text must be NUL-terminated,
        // and the whole buffer must be initialized.
        let bytes = unsafe { core::slice::from_raw_parts(value.as_ptr(), value.len()) };
        assert_eq!(bytes.len(), 64);
        assert_eq!(bytes[3], 0);
        assert!(bytes[4..].iter().all(|&b| b == 0));
    }

    #[test]
    fn a_short_buffer_is_grown_to_the_reserve() {
        let mut value = String::with_capacity(4);
        value.push_str("abc");
        begin_c_string(&mut value, 64);
        assert!(value.capacity() >= 64);
        // begin leaves the String as a raw NUL-filled buffer: the text is
        // still at the front, and the length covers the whole buffer
        assert_eq!(&value.as_bytes()[..3], b"abc");
        assert_eq!(value.len(), value.capacity());
        sync_c_string(&mut value);
        assert_eq!(value, "abc");
    }

    #[test]
    fn a_big_enough_buffer_is_left_alone() {
        let mut big = String::with_capacity(400);
        big.push_str("hello");
        begin_c_string(&mut big, 64);
        assert!(big.capacity() >= 400);
        sync_c_string(&mut big);
        assert_eq!(big, "hello");
    }

    #[test]
    fn an_interior_nul_is_refused() {
        // C would read the buffer with strlen and hand back only "a"
        let mut value = String::from("a\0b");
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            begin_c_string(&mut value, 64);
        }))
        .is_err());
    }
}

/// The headless [`Context`]: the loop, injected input and the dialog
/// semantics the examples build on.
#[cfg(test)]
mod context_tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    /// The headless loop: draw a button, inject a move, a press and a release
    /// the way a window backend would, and the click lands exactly once.
    #[test]
    fn a_click_reaches_a_button_through_injected_input() {
        let mut ctx = Context::new(&ContextDesc::default()).unwrap();
        ctx.set_viewport(800., 600., 1.);
        let mut clicks = 0;
        let mut rect = Rect::default();
        ctx.frame(|ui| {
            if ui.button("hit") {
                clicks += 1;
            }
        });
        // `last_rect` is the previous frame's layout, so the first frame only
        // primes it and this one reads the real rectangle
        ctx.frame(|ui| {
            if ui.button("hit") {
                clicks += 1;
            }
            rect = ui.last_rect();
        });
        ctx.input_mouse_move(rect.x + rect.w / 2., rect.y + rect.h / 2.);
        ctx.frame(|ui| {
            if ui.button("hit") {
                clicks += 1;
            }
        });
        ctx.input_mouse_button(MouseButton::Left, true);
        ctx.frame(|ui| {
            if ui.button("hit") {
                clicks += 1;
            }
        });
        ctx.input_mouse_button(MouseButton::Left, false);
        ctx.frame(|ui| {
            if ui.button("hit") {
                clicks += 1;
            }
        });
        assert_eq!(clicks, 1, "exactly the release frame registers the click");
    }

    /// The dialog semantics `examples/todo.rs` (and `examples/settings.rs`)
    /// build on: a footer button does NOT clear `open` — C does that for the
    /// x, Esc and a click outside only — so the app must close it in the
    /// write-back after the call. This pins C's side, so a change upstream
    /// shows up here instead of silently keeping dialogs open.
    #[test]
    fn a_footer_button_closes_only_through_the_write_back() {
        fn frame_dialog(ctx: &mut Context, open: &mut bool, clicked: &mut bool, rect: &mut Rect) {
            ctx.frame(|ui| {
                let mut local = *open;
                ui.dialog("Clear finished tasks?", &mut local, |ui| {
                    ui.dialog_footer(|ui| {
                        if ui.button("Clear") {
                            *clicked = true;
                        }
                        *rect = ui.last_rect();
                    });
                });
                // the write-back todo.rs used to get wrong: it kept whatever
                // C saw, so a click left the dialog open
                *open = local;
            });
        }

        let mut ctx = Context::new(&ContextDesc::default()).unwrap();
        ctx.set_viewport(800., 600., 1.);
        let (mut open, mut clicked, mut rect) = (true, false, Rect::default());
        frame_dialog(&mut ctx, &mut open, &mut clicked, &mut rect); // primes the layout
        frame_dialog(&mut ctx, &mut open, &mut clicked, &mut rect); // `rect` reads real: last_rect is the previous frame's
        assert!(open && !clicked, "the dialog is open, nothing clicked yet");
        ctx.input_mouse_move(rect.x + rect.w / 2., rect.y + rect.h / 2.);
        frame_dialog(&mut ctx, &mut open, &mut clicked, &mut rect); // hover
        ctx.input_mouse_button(MouseButton::Left, true);
        frame_dialog(&mut ctx, &mut open, &mut clicked, &mut rect); // press
        ctx.input_mouse_button(MouseButton::Left, false);
        frame_dialog(&mut ctx, &mut open, &mut clicked, &mut rect); // release: the click
        assert!(clicked, "the click reached the footer button");
        assert!(
            open,
            "C does not clear `open` for a footer button: only the x, Esc and a click outside"
        );
    }

    /// The closure form ends the table even when the body panics, and builds
    /// the rows like the manual pair otherwise.
    #[test]
    fn a_panicking_table_is_ended_by_its_guard() {
        let mut ctx = Context::new(&ContextDesc::default()).unwrap();
        ctx.set_viewport(800., 600., 1.);
        let r = catch_unwind(AssertUnwindSafe(|| {
            ctx.frame(|ui| {
                ui.table(
                    "t",
                    &[TableColumn { title: "Name", ..Default::default() }],
                    &mut Table::default(),
                    |ui| {
                        ui.table_row(false);
                        ui.table_cell_text("a");
                        panic!("mid-table");
                    },
                );
            });
        }));
        assert!(r.is_err());
        drop(ctx); // mid-frame destroy, like the headless test helper's

        // and the ordinary path builds the rows
        let mut ctx = Context::new(&ContextDesc::default()).unwrap();
        ctx.set_viewport(800., 600., 1.);
        ctx.frame(|ui| {
            ui.table(
                "t",
                &[TableColumn { title: "Name", ..Default::default() }],
                &mut Table::default(),
                |ui| {
                    ui.table_row(false);
                    ui.table_cell_text("Alice");
                },
            );
        });
    }
}

/// Inputs a safe caller could hand the layer and CUI then read past: each
/// one reached C once; they panic before the call now.
#[cfg(test)]
mod soundness_regressions {
    use super::*;
    use crate::test_support::frame;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    /// `f` panics before any widget call gets its arguments.
    fn panics_before_cui(f: impl FnOnce(&mut Ui)) -> bool {
        catch_unwind(AssertUnwindSafe(|| frame(f))).is_err()
    }

    #[test]
    fn value_formats_cui_can_print() {
        for ok in ["%.0f", "%.1f", "%g", "%5.2f", "%-8.3e", "%+.1f", "% lf", "%.f", "%%", "%.1f%%", "$%.2f", "%lf", "%a"] {
            check_value_format(ok).unwrap_or_else(|e| panic!("{ok:?}: {e}"));
        }
    }

    #[test]
    fn value_formats_that_reach_other_arguments() {
        // read one (%s, %d, %*f) or write through one (%n); the over-99
        // widths are refused as implausible, not as memory-unsafe
        for bad in ["%s", "%d", "%i", "%n", "%c", "%p", "%Lf", "%hhd", "%*f", "%.*f", "%1$f", "%.1f %.1f", "%", "%.1f%", "%200f", "%.100f", "abc%"] {
            assert!(check_value_format(bad).is_err(), "{bad:?} must be refused");
        }
    }

    #[test]
    fn count_formats_cui_can_print() {
        // count_format gets two ints (C's default is "%d of %d")
        for ok in ["%d of %d", "%d", "step %i of %u", "%x", "%2d of %-4d", "no conversions", "100%%"] {
            check_count_format(ok).unwrap_or_else(|e| panic!("{ok:?}: {e}"));
        }
    }

    #[test]
    fn count_formats_that_reach_other_arguments() {
        // read a pointer (%s), a double (%f), a third int, or a wider slot
        // (%ld); a dangling % reads whatever follows the format
        for bad in ["%s", "%f", "%.1f", "%d %d %d", "%ld", "%*d", "%", "%d of %d%", "%n"] {
            assert!(check_count_format(bad).is_err(), "{bad:?} must be refused");
        }
    }

    #[test]
    fn a_value_format_reaches_cui_checked() {
        assert_value_format("%.1f");
        assert!(std::panic::catch_unwind(|| assert_value_format("%s")).is_err());
    }

    #[test]
    fn every_value_format_option_refuses_other_conversions() {
        let values = [1.0f32, 2.0];
        let mut times = [1.0f64];
        for bad in ["%s", "%n", "%d", "%*f"] {
            let mut v = 0.5f32;
            assert!(panics_before_cui(|ui| {
                let _ = ui.slider_with("a", &mut v, 0., 1., &Slider { format: Some(bad), show_value: true, ..Default::default() });
            }), "slider: {bad}");
            assert!(panics_before_cui(|ui| {
                ui.line_chart_with("b", &[Series { values: &values, ..Default::default() }], &Chart { format: Some(bad), ..Default::default() });
            }), "chart: {bad}");
            let series = [DotSeries { values: &values, name: None, accent: false }];
            assert!(panics_before_cui(|ui| {
                let _ = ui.dot_chart("c", &series, 2, &DotChart { format: Some(bad), ..Default::default() });
            }), "dot chart format: {bad}");
            assert!(panics_before_cui(|ui| {
                let _ = ui.dot_chart("d", &series, 2, &DotChart { x_format: Some(bad), ..Default::default() });
            }), "dot chart x_format: {bad}");
            assert!(panics_before_cui(|ui| {
                let _ = ui.event_track("e", &mut times, &mut 1, 0., 10., &mut EventTrack { format: Some(bad), ..Default::default() });
            }), "event track: {bad}");
        }
    }

    #[test]
    fn one_icon_per_item_or_none() {
        let mut index = 0;
        frame(|ui| {
            ui.segmented_with("a", &["On", "Off"], &mut index, &Segmented { icons: &["+", "-"], ..Default::default() });
            ui.segmented_with("b", &["On", "Off"], &mut index, &Segmented::default());
            ui.tabs_with("c", &["On", "Off"], &mut index, &Tabs { icons: &["+", "-"], ..Default::default() });
            ui.tabs_with("d", &["On", "Off"], &mut index, &Tabs::default());
            ui.select_with("e", &["On", "Off"], &mut index, &Select { icons: &["+", "-"], ..Default::default() });
            ui.select_with("f", &["On", "Off"], &mut index, &Select::default());
        });
    }

    #[test]
    fn a_short_icon_array_panics_before_cui_reads_past_it() {
        // C indexes the icons with the item count: this read past the slice
        let mut index = 0;
        assert!(panics_before_cui(|ui| {
            let _ = ui.segmented_with("a", &["A", "B", "C"], &mut index, &Segmented { icons: &["+"], ..Default::default() });
        }));
        assert!(panics_before_cui(|ui| {
            let _ = ui.tabs_with("b", &["A", "B", "C"], &mut index, &Tabs { icons: &["+"], ..Default::default() });
        }));
        assert!(panics_before_cui(|ui| {
            let _ = ui.select_with("c", &["A", "B", "C"], &mut index, &Select { icons: &["+"], ..Default::default() });
        }));
    }

    #[test]
    fn measure_text_measures_exactly_the_string() {
        frame(|ui| {
            for s in ["i", "iii", "W", "é", "日本"] {
                let got = ui.measure_text(0, 12., s);
                // SAFETY: the arena string is `s.len()` bytes and NUL-terminated
                let exact = unsafe { ffi::cui_measure_text(ui.ctx, 0, 12., ui.cstr(s), s.len() as i32) };
                assert_eq!(got.width, exact.width, "{s:?}");
            }
        });
    }

    #[test]
    fn an_emoji_font_from_memory_is_copied_or_refused() {
        // Refusal only: empty and garbage data must not load and must not
        // crash. `emoji_supported` is not asserted here — on Windows CUI
        // loads a system emoji font on first query, so the answer differs
        // by platform.
        frame(|ui| {
            assert!(!ui.emoji_font_load_memory(&[]));
            assert!(!ui.emoji_font_load_memory(&[0u8; 16]));
        });
    }

    #[test]
    fn a_gradient_editor_count_past_the_slice_is_refused() {
        frame(|ui| {
            let mut stops = [ffi::cui_gradient_stop::default(); 2];
            let mut count = 2;
            // SAFETY: the opts' pointer fields are all null; `count` matches the slice.
            unsafe { ui.gradient_editor("g", &mut stops, &mut count, &Default::default()) };
        });
        // C reads `count` stops before it ever looks at the capacity: this
        // read past the slice
        let mut count = 5;
        assert!(panics_before_cui(|ui| {
            let mut stops = [ffi::cui_gradient_stop::default(); 2];
            // SAFETY: as above (the point is the count assert, before any call).
            let _ = unsafe { ui.gradient_editor("g", &mut stops, &mut count, &Default::default()) };
        }));
    }

    #[test]
    fn an_empty_prop_vec_slice_is_refused_but_an_empty_level_slice_is_silence() {
        // prop_vec: C clamps the count up to at least one and reads the
        // first entry — an empty slice's pointer is dangling
        assert!(panics_before_cui(|ui| {
            // SAFETY: the point is the slice assert, before any call.
            let _ = unsafe { ui.prop_vec("v", &mut [], 0, &Default::default()) };
        }));
        // level_meter: the empty slice goes to C as NULL, its silence path
        frame(|ui| {
            // SAFETY: the opts' pointer fields are all null; lengths match the counts.
            let _ = unsafe { ui.prop_vec("v", &mut [0.; 4], 2, &Default::default()) };
            let _ = ui.level_meter("m", &[], 0, &Default::default());
            let _ = ui.level_meter("m", &[], 4, &Default::default());
            let _ = ui.level_meter("m", &[0.; 2], 2, &Default::default());
        });
        // a short non-empty slice is refused: C clamps the channel count
        // into 1..=8 and indexes the slice by it
        assert!(panics_before_cui(|ui| {
            let _ = ui.level_meter("m", &[0.; 2], 100, &Default::default());
        }));
    }

    #[test]
    fn a_dot_chart_count_past_the_series_is_refused() {
        let series = [DotSeries { values: &[1., 2.], name: None, accent: false }];
        frame(|ui| {
            let _ = ui.dot_chart("d", &series, 2, &Default::default());
        });
        // C copies `count` values out of every series that has any: this
        // read past the slice
        assert!(panics_before_cui(|ui| {
            let _ = ui.dot_chart("d", &series, 100, &Default::default());
        }));
        // an empty series is passed as NULL and skipped by C, so it is fine
        let mixed = [DotSeries { values: &[], name: None, accent: false }, series[0]];
        frame(|ui| {
            let _ = ui.dot_chart("d", &mixed, 2, &Default::default());
        });
    }

    #[test]
    fn image_create_refuses_a_size_that_wraps() {
        // (32768 * 32768 * 4) as i32 wrapped to 0 in release, so an empty
        // slice passed the old length check and C read the size off the
        // dangling pointer
        assert!(panics_before_cui(|ui| {
            ui.image_create(32768, 32768, &[]);
        }));
        assert!(panics_before_cui(|ui| {
            ui.image_create(-1, 4, &[0; 16]);
        }));
        frame(|ui| {
            ui.image_create(2, 2, &[0; 16]);
        });
    }

    #[test]
    fn an_explicit_max_bytes_bounds_the_input() {
        frame(|ui| {
            // a fresh String is grown to the explicit limit
            let mut s = String::new();
            let _ = ui.input_with("a", &mut s, &Input { max_bytes: 96, ..Default::default() });
            assert!(s.capacity() >= 96);
            // a bigger buffer is not shrunk, and its text survives the call
            let mut big = String::with_capacity(400);
            big.push_str("hello");
            let _ = ui.input_with("b", &mut big, &Input { max_bytes: 96, ..Default::default() });
            assert_eq!(big, "hello");
            // the default is unchanged: a fresh String gets 63 bytes
            let mut d = String::new();
            let _ = ui.input("c", &mut d);
            assert!(d.capacity() >= 63);
        });
    }

    #[test]
    fn an_input_with_an_interior_nul_panics_before_cui() {
        // C reads the buffer with strlen: "a\0b" used to come back as "a"
        assert!(panics_before_cui(|ui| {
            let mut s = String::from("a\0b");
            let _ = ui.input("nul", &mut s);
        }));
    }

    #[test]
    fn a_raw_opts_format_reaching_other_arguments_is_refused() {
        let mut v = 0.5f32;
        let (mut lo, mut hi) = (0.25f32, 0.75f32);
        // the generated methods check a raw opts struct's format fields
        // before the call: a %s reads a pointer that was never passed
        assert!(panics_before_cui(|ui| {
            let o = ffi::cui_prop_opts { format: c"%s".as_ptr(), ..Default::default() };
            // SAFETY: the point is the format check, before any call; the %s
            // pointer itself is valid for the read of it.
            let _ = unsafe { ui.prop_float("p", &mut v, &o) };
        }));
        assert!(panics_before_cui(|ui| {
            let o = ffi::cui_histogram_opts { format: c"%s".as_ptr(), ..Default::default() };
            // SAFETY: as above.
            let _ = unsafe { ui.histogram_slider("h", &[1., 2.], &mut lo, &mut hi, 0., 1., &o) };
        }));
        // count_format gets two ints: a float conversion reads a slot C
        // never filled
        assert!(panics_before_cui(|ui| {
            let o = ffi::cui_tour_opts { count_format: c"%f".as_ptr(), ..Default::default() };
            // SAFETY: as above.
            let _ = unsafe { ui.tour("t", &[ffi::cui_tour_step::default(); 2], &mut 0, &o) };
        }));
        frame(|ui| {
            let o = ffi::cui_tour_opts { count_format: c"%d of %d".as_ptr(), ..Default::default() };
            // SAFETY: a valid two-int format over default (pointer-free) steps.
            let _ = unsafe { ui.tour("t", &[ffi::cui_tour_step::default(); 2], &mut 0, &o) };
            // null format fields are the option turned off
            // SAFETY: the opts' pointer fields are all null.
            let _ = unsafe { ui.prop_float("p", &mut v, &Default::default()) };
        });
    }

    /// A NUL-terminated fixed char array, the way CUI's structs carry them
    /// (`cui_query_node::value` is `[c_char; 64]`, `cui_kv_pair`'s
    /// `key`/`value` are 64/256).
    fn c_filled<const N: usize>(s: &str) -> [core::ffi::c_char; N] {
        let mut v = [0 as core::ffi::c_char; N];
        for (i, b) in s.bytes().enumerate() {
            v[i] = b as core::ffi::c_char;
        }
        v
    }

    #[test]
    fn query_text_refuses_an_unterminated_value() {
        // C reads `nd->value` with strlen: this read past the node's 64 bytes
        assert!(panics_before_cui(|ui| {
            let node = ffi::cui_query_node { value: [b'x' as core::ffi::c_char; 64], ..Default::default() };
            let mut out = String::new();
            // SAFETY: the point is the value assert, before any call.
            let _ = unsafe { ui.query_text(&[], &[node], &mut out) };
        }));
    }

    #[test]
    fn query_text_renders_a_rule() {
        frame(|ui| {
            let fields = [ffi::cui_query_field { name: c"status".as_ptr(), type_: ffi::CUI_QUERY_TEXT, ..Default::default() }];
            let nodes = [ffi::cui_query_node { field: 0, op: 0, value: c_filled("Open"), ..Default::default() }];
            let mut out = String::new();
            // SAFETY: the field name is a 'static C string; the value is NUL-terminated.
            let n = unsafe { ui.query_text(&fields, &nodes, &mut out) };
            assert_eq!(&out[..n], "status is \"Open\"");
        });
    }

    #[test]
    fn url_set_params_refuses_unterminated_pairs() {
        // An enabled pair's key with no NUL: C's cui__url_encode scanned past
        // the array. Checkable, so it panics before the call — for the value
        // too (scanned whenever the key is non-empty).
        assert!(panics_before_cui(|ui| {
            let pair = ffi::cui_kv_pair { enabled: true, key: [b'x' as core::ffi::c_char; 64], ..Default::default() };
            let mut url = String::from("https://example.com");
            let _ = ui.url_set_params(&mut url, &[pair]);
        }));
        assert!(panics_before_cui(|ui| {
            let pair = ffi::cui_kv_pair { enabled: true, key: c_filled("q"), value: [b'y' as core::ffi::c_char; 256], ..Default::default() };
            let mut url = String::from("https://example.com");
            let _ = ui.url_set_params(&mut url, &[pair]);
        }));
    }

    #[test]
    fn url_set_params_encodes_and_keeps_the_fragment() {
        frame(|ui| {
            let pair = ffi::cui_kv_pair { enabled: true, key: c_filled("q"), value: c_filled("r ui"), ..Default::default() };
            let mut url = String::from("https://example.com/path#frag");
            assert!(ui.url_set_params(&mut url, &[pair]));
            assert_eq!(url, "https://example.com/path?q=r%20ui#frag");
            // a disabled pair is skipped whole: its arrays are never scanned
            let off = ffi::cui_kv_pair { enabled: false, key: [b'x' as core::ffi::c_char; 64], value: [b'y' as core::ffi::c_char; 256], ..Default::default() };
            let mut url = String::from("https://example.com");
            assert!(ui.url_set_params(&mut url, &[off]));
            assert_eq!(url, "https://example.com");
        });
    }

    #[test]
    fn log_get_reads_a_buffer_cui_initialized() {
        let mut buf = ffi::cui_log_buffer::default();
        let mut lines = [ffi::cui_log_line::default(); 8];
        let mut text = vec![0u8; 1024];
        // SAFETY: the buffer, its line array and its text storage all outlive the calls.
        unsafe {
            ffi::cui_log_init(&mut buf, lines.as_mut_ptr(), 8, text.as_mut_ptr() as *mut core::ffi::c_char, 1024);
            ffi::cui_log_append_text(&mut buf, ffi::CUI_LOG_INFO, 1.0, c"hello log".as_ptr(), -1);
        }
        let (line, s) = unsafe { crate::log_get(&buf, 0) }.expect("the line is there");
        assert_eq!(s, "hello log");
        assert_eq!(line.len, 9);
        assert!(unsafe { crate::log_get(&buf, 1) }.is_none());
    }
}
