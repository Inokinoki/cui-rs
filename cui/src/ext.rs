//! Second batch of [`Ui`] methods: menus, splits, overlays, conversation,
//! instruments, canvas helpers — mirroring the second half of the bound C
//! surface. Doc comments carry the C name, so the upstream docs translate.

use crate::arena::Arena;
use crate::opts::{cstr, cstr_array, fmt_cstr, Series, Sheet};
use crate::opts2::*;
use crate::types::*;
use crate::{begin_c_string, sync_c_string, Ui};
use cui_sys as ffi;
use core::ffi::{c_char, c_int, c_void};

impl<'a> crate::Ui<'a> {
    // ------------------------------------------- printf-style text (variadic)

    /// Text (C's `cui_textf`). `text` is shown verbatim: it is passed as the
    /// argument of a `"%s"` format, never as a format string, so `%` in it is
    /// ordinary text. Format in Rust with `format!` first.
    pub fn textf(&self, text: impl AsRef<str>) {
        unsafe { ffi::cui_textf(self.ctx, c"%s".as_ptr(), self.arena.cstr(text.as_ref())) }
    }

    /// Table cell text (C's `cui_table_cell_textf`), shown verbatim like
    /// [`Ui::textf`].
    pub fn table_cell_textf(&self, text: impl AsRef<str>) {
        unsafe { ffi::cui_table_cell_textf(self.ctx, c"%s".as_ptr(), self.arena.cstr(text.as_ref())) }
    }

    // ------------------------------------------------------------- one-time code

    /// One time code input (C's `cui_otp_input`): `length` boxes (C caps it
    /// at 12; zero or less shows nothing and returns false). `code` is edited
    /// in place; its buffer is grown here to the `min(length, 12) + 1` bytes
    /// C may write, so any `String` is safe to pass.
    pub fn otp_input(&self, id: impl AsRef<str>, code: &mut String, length: i32) -> bool {
        if length <= 0 {
            return false; // what C does, before touching the buffer
        }
        let need = length.min(12) as usize + 1;
        begin_c_string(code, need); // grows the buffer to what C may write
        let r = unsafe {
            ffi::cui_otp_input(self.ctx, self.arena.cstr(id.as_ref()), code.as_mut_ptr() as *mut c_char, length)
        };
        sync_buffer(code);
        r
    }

    // ---------------------------------------------------------- signature pad

    /// What a signature pad (`cui_signature_ex`) with this id holds now:
    /// every point of every stroke, and for each stroke the index one past
    /// its last point (C's `cui_signature_points`). Both are copies, so they
    /// outlive the frame.
    pub fn signature_points(&self, id: impl AsRef<str>) -> (Vec<ffi::cui_vec2>, Vec<i32>) {
        let mut points: *const ffi::cui_vec2 = core::ptr::null();
        let mut ends: *const i32 = core::ptr::null();
        let mut strokes: i32 = 0;
        let n = unsafe {
            ffi::cui_signature_points(self.ctx, self.arena.cstr(id.as_ref()), &mut points, &mut ends, &mut strokes)
        };
        // C hands out its own storage (the points live in widget state, the
        // stroke ends in a static buffer): copy before anything can touch it.
        let pts = if points.is_null() || n <= 0 {
            Vec::new()
        } else {
            unsafe { core::slice::from_raw_parts(points, n as usize) }.to_vec()
        };
        let ends = if ends.is_null() || strokes <= 0 {
            Vec::new()
        } else {
            unsafe { core::slice::from_raw_parts(ends, strokes as usize) }.to_vec()
        };
        (pts, ends)
    }

    // ---------------------------------------------------------------- menus

    /// A dropdown menu (C's `cui_menu` scope). The closure runs only while
    /// the menu is open; it builds the items.
    pub fn menu(&mut self, label: impl AsRef<str>, f: impl FnOnce(&mut Ui<'a>)) {
        self.menu_impl(label.as_ref(), &ffi::cui_menu_opts::default(), f);
    }

    /// A menu with options ([`Menu`]).
    pub fn menu_with(&mut self, label: impl AsRef<str>, o: &Menu, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        self.menu_impl(label.as_ref(), &fo, f);
    }

    fn menu_impl(&mut self, label: &str, fo: &ffi::cui_menu_opts, f: impl FnOnce(&mut Ui<'a>)) {
        let is_open = unsafe { ffi::cui_menu_begin(self.ctx, self.arena.cstr(label), fo) };
        if is_open {
            self.scope(ffi::cui_menu_end, f);
        }
    }

    /// A context menu over the previous component (C's `cui_context_menu`
    /// scope); opens on right click. The closure runs only while it is open.
    pub fn context_menu(&mut self, id: impl AsRef<str>, f: impl FnOnce(&mut Ui<'a>)) {
        let is_open = unsafe { ffi::cui_context_menu_begin(self.ctx, self.cs(&id)) };
        if is_open {
            self.scope(ffi::cui_context_menu_end, f);
        }
    }

    /// A menu item (C's `cui_menu_item`). Returns true when clicked.
    pub fn menu_item(&mut self, label: impl AsRef<str>) -> bool {
        unsafe { ffi::cui_menu_item_ex(self.ctx, self.cs(&label), &ffi::cui_menu_item_opts::default()) }
    }

    /// A menu item with options ([`MenuItem`]). Returns true when clicked.
    pub fn menu_item_with(&mut self, label: impl AsRef<str>, o: &MenuItem) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_menu_item_ex(self.ctx, self.cs(&label), &fo) }
    }

    /// A hairline between menu groups (C's `cui_menu_separator`).
    pub fn menu_separator(&mut self) {
        unsafe { ffi::cui_menu_separator(self.ctx) }
    }

    /// A quiet heading inside a menu (C's `cui_menu_label`).
    pub fn menu_label(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_menu_label(self.ctx, self.cs(&text)) }
    }

    // ---------------------------------------------------------------- split

    /// Two panes with a draggable divider (C's `cui_split` scope). `ratio`
    /// is the first pane's share in 0..1, owned by the app; call
    /// [`Ui::split_next`] between the panes inside the closure.
    pub fn split(&mut self, id: impl AsRef<str>, ratio: &mut f32, o: &Split, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten();
        unsafe { ffi::cui_split_begin(self.ctx, self.cs(&id), ratio, &fo) };
        self.scope(ffi::cui_split_end, f);
    }

    /// Moves to the second pane of a [`Ui::split`] (C's `cui_split_next`).
    pub fn split_next(&mut self) {
        unsafe { ffi::cui_split_next(self.ctx) }
    }

    /// A virtualized list: only the visible rows are built (C's
    /// `cui_virtual_list` scope). The closure receives the visible row
    /// range `first..last` that CUI computes in the begin call — the range
    /// is the macro's `int *first, int *last` outputs, not inputs — and is
    /// ended even when it panics.
    pub fn virtual_list(
        &mut self,
        id: impl AsRef<str>,
        count: i32,
        row_height: f32,
        height: Size,
        f: impl FnOnce(&mut Ui<'a>, i32, i32),
    ) {
        let mut first = 0i32;
        let mut last = 0i32;
        unsafe {
            ffi::cui_virtual_list_begin(self.ctx, self.cs(&id), count, row_height, size_to_ffi(height), &mut first, &mut last)
        };
        self.scope(ffi::cui_virtual_list_end, |ui| f(ui, first, last));
    }

    // -------------------------------------------------------------- overlays

    /// A side drawer (C's `cui_sheet` scope). Drawn while `open` is true;
    /// closing sets it to false. The closure runs only while open.
    pub fn sheet(&mut self, title: impl AsRef<str>, open: &mut bool, o: &Sheet, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        let is_open = unsafe { ffi::cui_sheet_begin(self.ctx, self.arena.cstr(title.as_ref()), open, &fo) };
        if is_open {
            self.scope(ffi::cui_sheet_end, f);
        }
    }

    /// A Spotlight style command palette (C's `cui_command_palette`).
    /// Returns the chosen command's index, or -1.
    pub fn command_palette(&mut self, open: &mut bool, commands: &[Command]) -> i32 {
        assert!(!commands.is_empty());
        let flat: Vec<ffi::cui_command> = commands.iter().map(|c| c.flatten(self.arena)).collect();
        unsafe { ffi::cui_command_palette(self.ctx, open, flat.as_ptr(), flat.len() as i32) }
    }

    /// Page buttons (C's `cui_pagination`). `page` is 0 based; returns true
    /// when it changed.
    pub fn pagination(&mut self, id: impl AsRef<str>, page: &mut i32, page_count: i32) -> bool {
        unsafe { ffi::cui_pagination(self.ctx, self.cs(&id), page, page_count) }
    }

    /// A user menu: an avatar button that opens a menu (C's `cui_user_menu`
    /// scope). The closure runs only while the menu is open.
    pub fn user_menu(&mut self, name: impl AsRef<str>, f: impl FnOnce(&mut Ui<'a>)) {
        self.user_menu_impl(name.as_ref(), &ffi::cui_user_menu_opts::default(), f);
    }

    /// A user menu with options ([`UserMenu`]).
    pub fn user_menu_with(&mut self, name: impl AsRef<str>, o: &UserMenu, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        self.user_menu_impl(name.as_ref(), &fo, f);
    }

    fn user_menu_impl(&mut self, name: &str, fo: &ffi::cui_user_menu_opts, f: impl FnOnce(&mut Ui<'a>)) {
        let is_open = unsafe { ffi::cui_user_menu_begin(self.ctx, self.arena.cstr(name), fo) };
        if is_open {
            self.scope(ffi::cui_user_menu_end, f);
        }
    }

    /// A breadcrumb trail (C's `cui_breadcrumb`). Returns the clicked index
    /// or -1.
    pub fn breadcrumb(&mut self, items: &[&str]) -> i32 {
        assert!(!items.is_empty());
        unsafe { ffi::cui_breadcrumb(self.ctx, self.arena.cstr_array(items), items.len() as i32) }
    }

    // -------------------------------------------------------------- display

    /// An avatar with initials (C's `cui_avatar`).
    pub fn avatar(&mut self, name: impl AsRef<str>) {
        unsafe { ffi::cui_avatar_ex(self.ctx, self.cs(&name), &ffi::cui_avatar_opts::default()) }
    }

    /// An avatar with options ([`Avatar`]).
    pub fn avatar_with(&mut self, name: impl AsRef<str>, o: &Avatar) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_avatar_ex(self.ctx, self.cs(&name), &fo) }
    }

    /// A row of overlapping avatars (C's `cui_avatar_group`).
    pub fn avatar_group(&mut self, names: &[&str], max_visible: i32, size: f32) {
        assert!(!names.is_empty());
        unsafe { ffi::cui_avatar_group(self.ctx, self.arena.cstr_array(names), names.len() as i32, max_visible, size) }
    }

    /// A selectable row with optional icon, subtitle and trailing text
    /// (C's `cui_list_item`). Returns true when clicked.
    pub fn list_item(&mut self, title: impl AsRef<str>) -> bool {
        unsafe { ffi::cui_list_item_ex(self.ctx, self.cs(&title), &ffi::cui_list_item_opts::default()) }
    }

    /// A list item with options ([`ListItem`]). Returns true when clicked.
    pub fn list_item_with(&mut self, title: impl AsRef<str>, o: &ListItem) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_list_item_ex(self.ctx, self.cs(&title), &fo) }
    }

    /// A small button that copies text and confirms with a check
    /// (C's `cui_copy_button`).
    pub fn copy_button(&mut self, id: impl AsRef<str>, text: impl AsRef<str>) -> bool {
        unsafe { ffi::cui_copy_button(self.ctx, self.cs(&id), self.cs(&text)) }
    }

    /// Circular progress with the value in the middle (C's `cui_progress_ring`).
    pub fn progress_ring(&mut self, label: impl AsRef<str>, value: f32, size: f32) {
        unsafe { ffi::cui_progress_ring(self.ctx, self.cs(&label), value, size) }
    }

    /// A chat bubble (C's `cui_chat_message`).
    pub fn chat_message(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_chat_message_ex(self.ctx, self.cs(&text), &ffi::cui_chat_opts::default()) }
    }

    /// A chat bubble with options ([`ChatMessage`]).
    pub fn chat_message_with(&mut self, text: impl AsRef<str>, o: &ChatMessage) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_chat_message_ex(self.ctx, self.cs(&text), &fo) }
    }

    /// An activity timeline entry (C's `cui_timeline_item`).
    pub fn timeline_item(&mut self, title: impl AsRef<str>) {
        unsafe { ffi::cui_timeline_item_ex(self.ctx, self.cs(&title), &ffi::cui_timeline_opts::default()) }
    }

    /// A timeline entry with options ([`TimelineItem`]).
    pub fn timeline_item_with(&mut self, title: impl AsRef<str>, o: &TimelineItem) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_timeline_item_ex(self.ctx, self.cs(&title), &fo) }
    }

    /// Types the text out (C's `cui_typewriter`). Returns true once complete.
    pub fn typewriter(&mut self, id: impl AsRef<str>, text: impl AsRef<str>, o: &TextFx) -> bool {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_typewriter_ex(self.ctx, self.cs(&id), self.cs(&text), &fo) }
    }

    /// A figure that rolls when it changes (C's `cui_number_roll`).
    pub fn number_roll(&mut self, id: impl AsRef<str>, text: impl AsRef<str>, o: &TextFx) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_number_roll_ex(self.ctx, self.cs(&id), self.cs(&text), &fo) }
    }

    // ---------------------------------------------------------- conversation

    /// A collapsible block (C's `cui_reasoning` scope). The
    /// closure runs only while the block is shown.
    pub fn reasoning(&mut self, id: impl AsRef<str>, o: &Reasoning, f: impl FnOnce(&mut Ui<'a>)) {
        let fo = o.flatten(self.arena);
        let shown = unsafe { ffi::cui_reasoning_begin(self.ctx, self.cs(&id), &fo) };
        if shown {
            self.scope(ffi::cui_reasoning_end, f);
        }
    }

    /// A tool call row that opens to its input and output (C's `cui_tool_call`).
    pub fn tool_call(&mut self, id: impl AsRef<str>, name: impl AsRef<str>, o: &ToolCall) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_tool_call_ex(self.ctx, self.cs(&id), self.cs(&name), &fo) }
    }

    /// An agent's plan with steps on a rail (C's `cui_agent_plan`).
    /// Returns the running step, or -1.
    pub fn agent_plan(&mut self, id: impl AsRef<str>, steps: &[PlanStep], o: &AgentPlan) -> i32 {
        assert!(!steps.is_empty());
        let flat: Vec<ffi::cui_plan_step> = steps.iter().map(|s| s.flatten(self.arena)).collect();
        let fo = ffi::cui_agent_plan_opts { _pad: 0, title: cstr(self.arena, o.title) };
        unsafe { ffi::cui_agent_plan_ex(self.ctx, self.cs(&id), flat.as_ptr(), flat.len() as i32, &fo) }
    }

    /// A pill with what the agent is doing right now (C's `cui_agent_status`).
    pub fn agent_status(&mut self, text: impl AsRef<str>, o: &AgentStatus) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_agent_status_ex(self.ctx, self.cs(&text), &fo) }
    }

    /// Cards for the documents an answer used (C's `cui_source_list`).
    /// Returns the clicked index or -1.
    pub fn source_list(&mut self, id: impl AsRef<str>, sources: &[Source]) -> i32 {
        assert!(!sources.is_empty());
        let flat: Vec<ffi::cui_source> = sources.iter().map(|s| s.flatten(self.arena)).collect();
        unsafe { ffi::cui_source_list(self.ctx, self.cs(&id), flat.as_ptr(), flat.len() as i32) }
    }

    /// An inline citation that shows a hover card (C's `cui_citation`).
    /// Returns true when clicked.
    pub fn citation(&mut self, number: i32, source: &Source) -> bool {
        let fs = source.flatten(self.arena);
        unsafe { ffi::cui_citation(self.ctx, number, &fs) }
    }

    /// Copy, regenerate, vote and share under an answer (C's `cui_response_actions`).
    /// Returns what was clicked.
    pub fn response_actions(&mut self, id: impl AsRef<str>, o: &mut ResponseActions) -> ResponseActionsFlags {
        let fo = o.flatten(self.arena);
        ResponseActionsFlags::from_bits(unsafe { ffi::cui_response_actions_ex(self.ctx, self.cs(&id), &fo) })
    }

    /// Cards to start a conversation with (C's `cui_prompt_suggestions`).
    /// Returns the clicked card's index or -1.
    pub fn prompt_suggestions(&mut self, id: impl AsRef<str>, items: &[PromptSuggestion], o: &PromptSuggestions) -> i32 {
        assert!(!items.is_empty());
        let flat: Vec<ffi::cui_prompt_suggestion> = items.iter().map(|s| s.flatten(self.arena)).collect();
        let fo = o.flatten();
        unsafe { ffi::cui_prompt_suggestions_ex(self.ctx, self.cs(&id), flat.as_ptr(), flat.len() as i32, &fo) }
    }

    /// The current model on a button; a list with details opens
    /// (C's `cui_model_picker`). Returns true when the selection changed.
    pub fn model_picker(&mut self, id: impl AsRef<str>, models: &[Model], selected: &mut i32, o: &ModelPicker) -> bool {
        assert!(!models.is_empty());
        let flat: Vec<ffi::cui_model> = models.iter().map(|m| m.flatten(self.arena)).collect();
        let fo = o.flatten();
        unsafe {
            ffi::cui_model_picker_ex(self.ctx, self.cs(&id), flat.as_ptr(), flat.len() as i32, selected, &fo)
        }
    }

    /// A small ring of how full the context is (C's `cui_context_meter`).
    pub fn context_meter(&mut self, id: impl AsRef<str>, used: f32, limit: f32, o: &ContextMeter) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_context_meter_ex(self.ctx, self.cs(&id), used, limit, &fo) }
    }

    /// A growing composer with attachments, a model picker and a send/stop
    /// button (C's `cui_chat_composer`). Edits `value` in place like
    /// [`Ui::input`]; returns what happened.
    pub fn chat_composer(&mut self, id: impl AsRef<str>, value: &mut String, o: &mut Composer) -> ComposerFlags {
        self.composer_impl(id.as_ref(), value, &o.flatten(self.arena))
    }

    fn composer_impl(&mut self, id: &str, value: &mut String, opts: &ffi::cui_composer_opts) -> ComposerFlags {
        let idp = self.arena.cstr(id);
        begin_c_string(value, 1023);
        let cap = value.capacity();
        let flags = unsafe { ffi::cui_chat_composer_ex(self.ctx, idp, value.as_mut_ptr() as *mut c_char, cap, opts) };
        sync_c_string(value);
        ComposerFlags::from_bits(flags)
    }

    // ----------------------------------------------------------- instruments

    /// A dot-matrix chart (C's `cui_dot_chart`). `count` values are spread
    /// evenly from `x_min` to `x_max`; returns clicks and the readout.
    /// Every non-empty series must hold at least `count` values — C copies
    /// that many out of each — or the call panics.
    pub fn dot_chart(&mut self, id: impl AsRef<str>, series: &[DotSeries], count: i32, o: &DotChart) -> DotChartResult {
        assert!(!series.is_empty());
        // C copies `count` values out of every series that has any
        assert!(
            count <= 0 || series.iter().all(|s| s.values.is_empty() || count as usize <= s.values.len()),
            "dot_chart: every series needs `count` values (C reads that many from each)"
        );
        let flat: Vec<ffi::cui_dot_series> = series.iter().map(|s| s.flatten(self.arena)).collect();
        let fo = o.flatten(self.arena);
        let r = unsafe {
            ffi::cui_dot_chart_ex(self.ctx, self.cs(&id), flat.as_ptr(), flat.len() as i32, count, &fo)
        };
        DotChartResult { hovered: r.hovered, x: r.x, value: r.value, clicked: r.clicked }
    }

    /// Moments on a time axis, as dots you drag along it (C's `cui_event_track`).
    /// You own the array: the track keeps it sorted, edits it in place and
    /// never grows it past its length. `count` is the live event count.
    pub fn event_track(
        &mut self,
        id: impl AsRef<str>,
        times: &mut [f64],
        count: &mut i32,
        min: f64,
        max: f64,
        o: &mut EventTrack,
    ) -> EventTrackResult {
        assert!(times.len() as i32 >= *count && !times.is_empty());
        let fo = ffi::cui_event_track_opts {
            _pad: 0,
            width: size_to_ffi(o.width),
            step: o.step,
            units: o.units.to_ffi(),
            format: fmt_cstr(self.arena, o.format),
            label_step: o.label_step,
            selected: o.selected.as_deref_mut().map_or(core::ptr::null_mut(), |s| s as *mut i32 as *mut core::ffi::c_int),
            no_add: o.no_add,
            no_remove: o.no_remove,
            no_axis: o.no_axis,
        };
        let r = unsafe {
            ffi::cui_event_track_ex(self.ctx, self.cs(&id), times.as_mut_ptr(), count, times.len() as i32, min, max, &fo)
        };
        EventTrackResult {
            changed: r.changed,
            added: r.added,
            removed: r.removed,
            selected: r.selected,
            dragging: r.dragging,
        }
    }

    /// One figure as an instrument shows it (C's `cui_readout`).
    pub fn readout(&mut self, label: impl AsRef<str>, value: impl AsRef<str>) {
        unsafe { ffi::cui_readout_ex(self.ctx, self.cs(&label), self.cs(&value), &ffi::cui_readout_opts::default()) }
    }

    /// A readout with options ([`Readout`]).
    pub fn readout_with(&mut self, label: impl AsRef<str>, value: impl AsRef<str>, o: &Readout) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_readout_ex(self.ctx, self.cs(&label), self.cs(&value), &fo) }
    }

    /// Text drawn with a 5 by 7 dot font (C's `cui_dot_display`).
    pub fn dot_display(&mut self, text: impl AsRef<str>) {
        unsafe { ffi::cui_dot_display_ex(self.ctx, self.cs(&text), &ffi::cui_dot_display_opts::default()) }
    }

    /// A dot-matrix display with options ([`DotDisplay`]).
    pub fn dot_display_with(&mut self, text: impl AsRef<str>, o: &DotDisplay) {
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_dot_display_ex(self.ctx, self.cs(&text), &fo) }
    }

    // ----------------------------------------------------------------- theme

    /// Scales all text in the app (C's `cui_theme_get(ui)->font_scale`).
    pub fn set_font_scale(&mut self, scale: f32) {
        unsafe { (*ffi::cui_theme_get(self.ctx)).font_scale = scale }
    }

    /// Keeps state changes but drops travel and bounce (C's `cui_set_reduced_motion`).
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        unsafe { ffi::cui_set_reduced_motion(self.ctx, reduced) }
    }

    // ------------------------------------------------------------------ fonts

    /// Loads a font from memory (C's `cui_font_load_memory`). CUI takes a
    /// copy, so `data` only needs to live for the call. Returns the font id,
    /// or -1 when the data is not a font CUI can open. To lend CUI the
    /// buffer instead (no copy, but it must then outlive the context), call
    /// the raw `cui_sys` function with `copy = false`.
    pub fn font_load_memory(&mut self, data: &[u8]) -> i32 {
        unsafe { ffi::cui_font_load_memory(self.ctx, data.as_ptr().cast(), data.len(), true) }
    }

    /// Loads a font from a file (C's `cui_font_load_file`); CUI reads the
    /// file and keeps its own copy. Returns the font id, or -1 when the
    /// file is missing or holds no font CUI can open.
    pub fn font_load_file(&mut self, path: impl AsRef<str>) -> i32 {
        unsafe { ffi::cui_font_load_file(self.ctx, self.cs(&path)) }
    }

    /// Uses `font` for a built-in role (C's `cui_font_set_role`), e.g. a
    /// brand font in place of [`font::BODY`](crate::font::BODY).
    pub fn font_set_role(&mut self, role: i32, font: i32) {
        unsafe { ffi::cui_font_set_role(self.ctx, role, font) }
    }

    /// Looks glyphs missing from `font` up in `fallback` (C's
    /// `cui_font_add_fallback`) — this is how CJK and emoji reach an app
    /// whose text font is Latin-only.
    pub fn font_add_fallback(&mut self, font: i32, fallback: i32) {
        unsafe { ffi::cui_font_add_fallback(self.ctx, font, fallback) }
    }
}

/// A native file dialog (C's `cui_app_file_dialog`). Blocking; returns the
/// chosen path when the user confirms. On Linux this uses zenity or kdialog
/// when installed. Callable from a frame closure: like C's `NULL` app, it
/// targets the running app. A path that does not fit the 4096-byte buffer
/// comes back truncated — C truncates at the capacity and still reports
/// success.
// Native dialogs live in the window layer (cui_app.h), compiled out without
// the `app` feature like the rest of it.
#[cfg(feature = "app")]
pub fn file_dialog(o: &FileDialog) -> Option<String> {
    let arena = Arena::new();
    let fo = o.flatten(&arena);
    // 4096: PATH_MAX headroom. The old 1024 truncated a longer path, and
    // the call still said yes.
    let mut buf = vec![0u8; 4096];
    let ok = unsafe { ffi::cui_app_file_dialog(core::ptr::null_mut(), &fo, buf.as_mut_ptr() as *mut _, buf.len()) };
    if !ok {
        return None;
    }
    // a buffer CUI filled to its last byte (no NUL) is the path as it stands
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Some(String::from_utf8_lossy(&buf[..end]).into_owned())
}

/// What [`Ui::path_bar`](crate::Ui::path_bar) reports this frame
/// (C's `cui_path_bar_result`). The C result's `submitted` points into
/// CUI's frame storage; it is copied before `path_bar` returns, so this
/// owns its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathBarResult {
    /// The clicked segment's index; -1 for none.
    pub clicked: i32,
    /// The submitted path after Enter, else `None`.
    pub submitted: Option<String>,
    /// The bar switched to its path field (Ctrl+L or a click on it).
    pub editing: bool,
}

// ---- hand-bound second-wave functions (complex signatures) ----

impl<'a> Ui<'a> {
    ///
    /// # Safety
    ///
    /// C reads the pointers inside `commits`, `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// Blame view (C's `cui_blame`). `lines` are the source lines,
    /// `line_commit[i]` the commit index for each line (-1 none).
    ///
    /// C caches the block-comment state per id and treats a same-pointer,
    /// same-length `lines` as unchanged. Frame-arena strings reuse their
    /// addresses across frames, so an edit that keeps every line's length
    /// may not re-run it (an upstream limitation its own static-buffer
    /// callers share); copy edited lines into storage you own if exact
    /// comment highlighting across edits matters.
    pub unsafe fn blame(
        &mut self,
        id: impl AsRef<str>,
        lines: &[&str],
        line_commit: &[i32],
        commits: &[ffi::cui_blame_commit],
        o: &ffi::cui_blame_opts,
    ) -> ffi::cui_blame_result {
        assert!(!lines.is_empty());
        // C indexes both arrays with one line count
        assert_eq!(lines.len(), line_commit.len(), "blame: `lines` and `line_commit` must have one entry per line");
        let ids = self.arena.cstr_array(lines);
        unsafe {
            ffi::cui_blame_ex(
                self.ctx,
                self.cs(&id),
                ids,
                line_commit.as_ptr(),
                line_commit.len() as i32,
                if commits.is_empty() { core::ptr::null() } else { commits.as_ptr() },
                commits.len() as i32,
                o,
            )
        }
    }

    /// Begins a virtualized data grid (C's `cui_data_grid_begin_ex`); pair
    /// with `data_grid_end`. `columns` is copied for the frame: C reads it
    /// again in every `data_grid_cell`. The `title` pointers inside it are
    /// copied as they stand: C reads the strings — and copies them into its
    /// own frame storage — during this call, so they must be alive for it
    /// ([`Ui::cstr`](crate::Ui::cstr) hands out frame-lived ones).
    ///
    /// `first` and `last` are written during this call and are yours
    /// afterwards.
    ///
    /// # Safety
    ///
    /// C keeps the pointers inside `opts` and reads and writes through them
    /// in every grid call up to `data_grid_end`: `selected` on a click
    /// (Shift and Ctrl ranges too), `cursor` and `anchor` as the keyboard
    /// moves, `sort` when a sortable header is clicked. `selected` must
    /// point at `row_count` bools (the header's select-all and the Shift /
    /// Ctrl ranges read and write them all, starting in this call) and
    /// `sort` at one `cui_table_sort`. Until then each must stay alive and
    /// in place (do not drop, move, grow or swap what holds it) and must
    /// not be held through a live `&mut` across a grid call; C's writes
    /// land there for you to read between calls. Nulls are fine (`selected`,
    /// `sort`, `cursor`, `anchor` may be null).
    pub unsafe fn data_grid_begin(
        &self,
        id: impl AsRef<str>,
        columns: &[ffi::cui_grid_column],
        row_count: i32,
        first: &mut i32,
        last: &mut i32,
        opts: &ffi::cui_grid_opts,
    ) -> bool {
        assert!(!columns.is_empty());
        let cols = frame_copy(self.arena, columns);
        unsafe {
            ffi::cui_data_grid_begin_ex(self.ctx, self.cs(&id), cols, columns.len() as i32, row_count, first, last, opts)
        }
    }

    /// Reorderable list: drag rows to reorder (C's `cui_reorder_begin`).
    /// `order` holds your item indices in display order and is updated here
    /// when a drag finished; pair with `reorder_end`.
    pub fn reorder_begin(&self, id: impl AsRef<str>, order: &mut [i32]) {
        // C keeps the pointer and reads it in every `reorder_item_begin`, but
        // only writes it during this call: hand it a frame-lived copy and
        // copy the result back.
        let copy = frame_copy(self.arena, order) as *mut i32;
        unsafe {
            ffi::cui_reorder_begin(self.ctx, self.cs(&id), copy, order.len() as i32);
            if !copy.is_null() {
                core::ptr::copy_nonoverlapping(copy, order.as_mut_ptr(), order.len());
            }
        }
    }

    /// Begins a tree table (C's `cui_tree_table_begin_ex`); pair with
    /// `tree_table_end`. `columns` is copied for the frame; the `title`
    /// strings inside it are read during this call, so they must outlive it
    /// ([`Ui::cstr`](crate::Ui::cstr) hands out frame-lived ones).
    ///
    /// # Safety
    ///
    /// C keeps the `nodes` pointer and reads and writes the nodes (their
    /// open and selected flags) in every tree-table call up to and including
    /// `tree_table_end`. Until then `nodes` must stay alive, must not move,
    /// and must not be read or written through any other reference.
    ///
    /// The pointers inside `opts` are kept the same way: C writes
    /// `opts.cursor` as the keyboard moves, reads and writes `opts.sort`
    /// (the headers), and calls `opts.label(opts.user, node)` while typing
    /// to jump by name. They too must stay alive and in place until
    /// `tree_table_end`.
    pub unsafe fn tree_table_begin(
        &self,
        id: impl AsRef<str>,
        columns: &[ffi::cui_grid_column],
        nodes: *mut [ffi::cui_tree_node],
        opts: &ffi::cui_tree_table_opts,
    ) {
        assert!(!columns.is_empty());
        let cols = frame_copy(self.arena, columns);
        unsafe {
            ffi::cui_tree_table_begin_ex(
                self.ctx,
                self.cs(&id),
                cols,
                columns.len() as i32,
                nodes as *mut ffi::cui_tree_node,
                nodes.len() as i32,
                opts,
            )
        }
    }

    /// Inline data-grid edit box (C's `cui_data_grid_edit`). Edits `value`.
    pub fn data_grid_edit(&mut self, value: &mut String) -> bool {
        begin_c_string(value, 127);
        let ok = unsafe {
            ffi::cui_data_grid_edit(self.ctx, value.as_mut_ptr() as *mut c_char, value.capacity())
        };
        sync_c_string(value);
        ok
    }

    /// Inline data-grid cell edit box (C's `cui_data_grid_cell_edit`):
    /// begins the cell and starts editing it, in a grid row begun with
    /// [`Ui::data_grid_row`](crate::Ui::data_grid_row). Edits `value`.
    /// False outside a grid row: C refuses the call and `value` stands.
    pub fn data_grid_cell_edit(&mut self, value: &mut String) -> bool {
        begin_c_string(value, 127);
        let ok = unsafe {
            ffi::cui_data_grid_cell_edit(self.ctx, value.as_mut_ptr() as *mut c_char, value.capacity())
        };
        sync_c_string(value);
        ok
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// The code editor (C's `cui_code_editor`): syntax highlighting, a find
    /// bar ([`Ui::code_editor_find`](crate::Ui::code_editor_find)), keyboard
    /// editing. Edits `value` in place. The input limit is `value`'s buffer:
    /// size it with `String::with_capacity` (an edit that does not fit comes
    /// back in `refused`, as in C).
    pub unsafe fn code_editor(
        &mut self,
        id: impl AsRef<str>,
        value: &mut String,
        o: &ffi::cui_code_editor_opts,
    ) -> ffi::cui_code_editor_result {
        begin_c_string(value, 63); // the text fields' default, grown on demand
        let r = unsafe {
            ffi::cui_code_editor_ex(self.ctx, self.arena.cstr(id.as_ref()), value.as_mut_ptr() as *mut c_char, value.capacity(), o)
        };
        sync_c_string(value);
        r
    }

    /// Writes the dock layout of `id` into `out` (C's `cui_dock_save`), the
    /// text [`Ui::dock_load`](crate::Ui::dock_load) reads back. Returns the
    /// byte count CUI wrote (without the NUL); more than `out` could hold
    /// means the text was cut off — grow it and save again.
    pub fn dock_save(&mut self, id: impl AsRef<str>, out: &mut String) -> usize {
        begin_c_string(out, 255);
        let n = unsafe {
            ffi::cui_dock_save(self.ctx, self.arena.cstr(id.as_ref()), out.as_mut_ptr() as *mut c_char, out.capacity())
        };
        sync_c_string(out);
        n
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A path bar (C's `cui_path_bar`): breadcrumb segments where middle
    /// ones that do not fit collapse into a "..." menu. `segments` leads to
    /// the current place, the last one being it; an empty slice shows an
    /// empty bar. With `opts.menus`, a separator's chevron opens a menu you
    /// fill through C's `cui_path_bar_menu_begin`.
    pub unsafe fn path_bar(&mut self, id: impl AsRef<str>, segments: &[&str], o: &ffi::cui_path_bar_opts) -> PathBarResult {
        let segs = cstr_array(self.arena, segments);
        let r = unsafe {
            ffi::cui_path_bar_ex(self.ctx, self.arena.cstr(id.as_ref()), segs, segments.len() as i32, o)
        };
        PathBarResult { clicked: r.clicked, submitted: str_of(r.submitted), editing: r.editing }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// An inspector enum row (C's `cui_prop_enum`): a labeled select writing
    /// the chosen index. `items` are the choices.
    pub unsafe fn prop_enum(&mut self, label: impl AsRef<str>, items: &[&str], index: &mut i32, o: &ffi::cui_prop_opts) -> bool {
        crate::assert_value_format_c(o.format);
        let ids = cstr_array(self.arena, items);
        unsafe { ffi::cui_prop_enum_ex(self.ctx, self.cs(&label), ids, items.len() as i32, index, o) }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// An inspector text row (C's `cui_prop_text`): a labeled text field
    /// editing `value`.
    pub unsafe fn prop_text(&mut self, label: impl AsRef<str>, value: &mut String, o: &ffi::cui_prop_opts) -> bool {
        crate::assert_value_format_c(o.format);
        begin_c_string(value, 63);
        let changed = unsafe {
            ffi::cui_prop_text_ex(self.ctx, self.cs(&label), value.as_mut_ptr() as *mut c_char, value.capacity(), o)
        };
        sync_c_string(value);
        changed
    }

    /// The display label of a shortcut combination, e.g. `"Ctrl K"` —
    /// `Cmd`/`Opt` on macOS (C's `cui_shortcut_label`). `Key::None` gives
    /// the empty label.
    pub fn shortcut_label(&self, mods: Mods, key: Key) -> String {
        let combo = ffi::cui_key_combo { mods: mods.0, key: key.to_ffi() as c_int };
        str_of(unsafe { ffi::cui_shortcut_label(self.ctx, combo) }).unwrap_or_default()
    }

    /// Simulates dropping files on the window (C's `cui_input_file_drop`):
    /// [`Ui::dropped_file`](crate::Ui::dropped_file) reads the paths back
    /// this frame, as if the OS had delivered them at `x`, `y`. CUI copies
    /// the paths during the call (up to 64 of them, as in C).
    pub fn input_file_drop(&mut self, paths: &[&str], x: f32, y: f32) {
        let ps = cstr_array(self.arena, paths);
        unsafe { ffi::cui_input_file_drop(self.ctx, ps, paths.len() as i32, x, y) }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `opts` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A gradient editor with draggable, addable and removable stops
    /// (C's `cui_gradient_editor_ex`). Edits `stops` in place: the stops
    /// stay sorted by position, and C updates `count` when one is added or
    /// removed. C reads `*count` stops, so it must match the slice — one
    /// per stop, or 0 or less for an empty editor (the capacity C may grow
    /// the count to is the slice's length).
    pub unsafe fn gradient_editor(
        &self,
        id: impl AsRef<str>,
        stops: &mut [ffi::cui_gradient_stop],
        count: &mut i32,
        opts: &ffi::cui_gradient_opts,
    ) -> ffi::cui_gradient_result {
        // C reads `*count` stops before it ever looks at the capacity.
        assert!(
            *count < 1 || *count as usize <= stops.len(),
            "gradient_editor: `count` must match `stops` (C reads that many stops)"
        );
        unsafe {
            ffi::cui_gradient_editor_ex(self.ctx, self.cs(&id), stops.as_mut_ptr(), count, stops.len() as i32, opts)
        }
    }

    /// A row of level meters, one per channel (C's `cui_level_meter_ex`,
    /// at most 8 channels). Returns true when the clip light was clicked
    /// to clear it. An empty slice is passed as NULL — C reads silence;
    /// a short one is refused (a dangling non-null pointer).
    pub fn level_meter(&self, id: impl AsRef<str>, levels: &[f32], channels: i32, opts: &ffi::cui_level_meter_opts) -> bool {
        // C clamps the channel count into 1..=8 and indexes the slice by it
        let levels_ptr = if levels.is_empty() {
            core::ptr::null()
        } else {
            assert!(
                channels.clamp(1, 8) as usize <= levels.len(),
                "level_meter: `levels` must hold one entry per channel"
            );
            levels.as_ptr()
        };
        unsafe { ffi::cui_level_meter_ex(self.ctx, self.cs(&id), levels_ptr, channels, opts) }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `opts` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A row of X, Y (Z, W) scrub fields for the first `components` floats
    /// of `value` (C's `cui_prop_vec_ex`, 2 to 4 components). Writes the
    /// scrubbed values back into `value`.
    pub unsafe fn prop_vec(&self, label: impl AsRef<str>, value: &mut [f32], components: i32, opts: &ffi::cui_prop_opts) -> bool {
        // C clamps the component count up to at least one and reads that
        // many floats: an empty slice hands it a dangling pointer. C
        // printf's `opts.format` with one double as it stands.
        crate::assert_value_format_c(opts.format);
        assert!(
            !value.is_empty() && components.clamp(1, 4) as usize <= value.len(),
            "prop_vec: `value` must hold one entry per component"
        );
        unsafe { ffi::cui_prop_vec_ex(self.ctx, self.cs(&label), value.as_mut_ptr(), components, opts) }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// Feature flags panel (C's `cui_feature_flags`). `flags` are read and
    /// written; `envs` are extra environment override names.
    pub unsafe fn feature_flags(
        &mut self,
        id: impl AsRef<str>,
        flags: &mut [ffi::cui_feature_flag],
        envs: &[&str],
        o: &ffi::cui_feature_flags_opts,
    ) -> ffi::cui_feature_flags_result {
        let env_ids = if envs.is_empty() { core::ptr::null() } else { self.arena.cstr_array(envs) };
        unsafe {
            ffi::cui_feature_flags_ex(
                self.ctx,
                self.cs(&id),
                flags.as_mut_ptr(),
                flags.len() as i32,
                env_ids,
                envs.len() as i32,
                o,
            )
        }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// File browser panel (C's `cui_file_browser`). Writes the chosen path.
    pub unsafe fn file_browser(&mut self, id: impl AsRef<str>, path: &mut String, o: &ffi::cui_file_browser_opts) -> ffi::cui_file_browser_result {
        begin_c_string(path, 1023);
        let res = unsafe {
            ffi::cui_file_browser_ex(self.ctx, self.cs(&id), path.as_mut_ptr() as *mut c_char, path.capacity(), o)
        };
        sync_c_string(path);
        res
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// An open/save dialog drawn by CUI (C's `cui_file_picker`). Shown while
    /// `open`; writes the chosen path into `out`.
    pub unsafe fn file_picker(&mut self, id: impl AsRef<str>, open: &mut bool, out: &mut String, o: &ffi::cui_file_picker_opts) -> bool {
        begin_c_string(out, 1023);
        let ok = unsafe {
            ffi::cui_file_picker_ex(self.ctx, self.cs(&id), open, out.as_mut_ptr() as *mut c_char, out.capacity(), o)
        };
        sync_c_string(out);
        ok
    }

    /// The path of one of the files dropped on the window this frame
    /// (C's `cui_dropped_file`); pairs with `cui_dropped_file_count`.
    pub fn dropped_file(&mut self, index: i32) -> Option<String> {
        str_of(unsafe { ffi::cui_dropped_file(self.ctx, index) })
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `fields` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A row of filter fields (C's `cui_filter_bar`). Writes the search text.
    pub unsafe fn filter_bar(
        &mut self,
        id: impl AsRef<str>,
        fields: &[ffi::cui_filter_field],
        selected: &mut u32,
        search: &mut String,
    ) -> bool {
        assert!(!fields.is_empty());
        begin_c_string(search, 63);
        let ok = unsafe {
            ffi::cui_filter_bar(
                self.ctx,
                self.cs(&id),
                fields.as_ptr(),
                fields.len() as i32,
                selected,
                search.as_mut_ptr() as *mut c_char,
                search.capacity(),
            )
        };
        sync_c_string(search);
        ok
    }

    /// Lists a folder (C's `cui_fs_list`). Low-level: the gallery's file
    /// browser calls it through its own list function.
    ///
    /// # Safety
    /// `user` is passed through to CUI's list callback and must be valid
    /// for the call.
    pub unsafe fn fs_list(
        &mut self,
        user: *mut c_void,
        path: impl AsRef<str>,
        out: &mut [ffi::cui_file_entry],
        names: &mut String,
        hidden: bool,
    ) -> i32 {
        begin_c_string(names, 4096);
        let n = unsafe {
            ffi::cui_fs_list(
                user,
                self.cs(&path),
                out.as_mut_ptr(),
                out.len() as i32,
                names.as_mut_ptr() as *mut c_char,
                names.capacity(),
                hidden,
            )
        };
        sync_c_string(names);
        n
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// An inline editable label (C's `cui_inline_edit`). Edits `value`.
    pub unsafe fn inline_edit(&mut self, id: impl AsRef<str>, value: &mut String, o: &ffi::cui_inline_edit_opts) -> i32 {
        begin_c_string(value, 127);
        let r = unsafe { ffi::cui_inline_edit_ex(self.ctx, self.cs(&id), value.as_mut_ptr() as *mut c_char, value.capacity(), o) };
        sync_c_string(value);
        r
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// Multi select (C's `cui_multi_select`). `selected` is one flag per item.
    pub unsafe fn multi_select(&mut self, id: impl AsRef<str>, items: &[&str], selected: &mut [bool], o: &ffi::cui_multi_select_opts) -> bool {
        assert!(!items.is_empty() && selected.len() >= items.len());
        let ids = self.arena.cstr_array(items);
        unsafe {
            ffi::cui_multi_select_ex(self.ctx, self.cs(&id), ids, items.len() as i32, selected.as_mut_ptr(), o)
        }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// Pipeline chart (C's `cui_pipeline`).
    pub unsafe fn pipeline(
        &mut self,
        id: impl AsRef<str>,
        stages: &[&str],
        jobs: &[ffi::cui_pipeline_job],
        o: &ffi::cui_pipeline_opts,
    ) -> ffi::cui_pipeline_result {
        assert!(!stages.is_empty() && !jobs.is_empty());
        let ids = self.arena.cstr_array(stages);
        unsafe {
            ffi::cui_pipeline_ex(
                self.ctx,
                self.cs(&id),
                ids,
                stages.len() as i32,
                jobs.as_ptr(),
                jobs.len() as i32,
                o,
            )
        }
    }

    /// Renders a query tree to text (C's `cui_query_text`).
    ///
    /// # Safety
    ///
    /// C reads each field's `name` with `strlen` as it renders: it must be
    /// null (rendered as "?") or point at a valid NUL-terminated string for
    /// the call. The struct is shared with the query builder, but this
    /// function does not touch `choices`. Every node's `value` is checked
    /// below the signature — that part is inline data, so the wrapper can.
    pub unsafe fn query_text(&mut self, fields: &[ffi::cui_query_field], nodes: &[ffi::cui_query_node], out: &mut String) -> usize {
        assert!(!nodes.is_empty());
        // C reads `nd->value` with strlen (cui__qb_put): an array with no NUL
        // read past the node's 64 bytes. Checkable, so it panics before the
        // call.
        assert!(
            nodes.iter().all(|n| n.value.contains(&0)),
            "query_text: every node's `value` must be NUL-terminated (C reads it with strlen)"
        );
        begin_c_string(out, 1023);
        let n = unsafe {
            ffi::cui_query_text(
                if fields.is_empty() { core::ptr::null() } else { fields.as_ptr() },
                fields.len() as i32,
                nodes.as_ptr(),
                nodes.len() as i32,
                out.as_mut_ptr() as *mut c_char,
                out.capacity(),
            )
        };
        sync_c_string(out);
        n
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// C keeps the axes labels, the series names and the format in its paint
    /// data and reads them at draw time: they must be frame-arena (`Ui::cstr`)
    /// or `&'static`.
    /// Radar chart (C's `cui_radar_chart`). One `axes` label per spoke.
    pub unsafe fn radar_chart(
        &mut self,
        id: impl AsRef<str>,
        series: &[Series],
        axes: &[&str],
        o: &ffi::cui_radar_opts,
    ) -> i32 {
        crate::assert_value_format_c(o.format);
        assert!(!series.is_empty() && !axes.is_empty());
        let ids = self.arena.cstr_array(axes);
        let flat: Vec<ffi::cui_series> = series.iter().map(|s| s.flatten(self.arena)).collect();
        unsafe {
            ffi::cui_radar_chart_ex(self.ctx, self.cs(&id), flat.as_ptr(), flat.len() as i32, ids, axes.len() as i32, o)
        }
    }

    /// Regex tester (C's `cui_regex_tester`). Both `pattern` and `text` are
    /// editable buffers.
    ///
    /// # Safety
    ///
    /// When `o.flags` is non-null, C reads and writes `*o.flags` during this
    /// call (the i / m / s toggles write the combined flags back): it must
    /// point at one writable `i32` for the call. Null falls back to the
    /// widget's own flag storage. A pointer the caller does not own no
    /// longer compiles (this was a segfault when the method was safe):
    ///
    /// ```compile_fail
    /// # use cui::cui_sys as ffi;
    /// # fn f(ui: &mut cui::Ui) {
    /// let o = ffi::cui_regex_tester_opts { flags: 0x1usize as *mut i32, ..Default::default() };
    /// let mut pattern = String::from("a");
    /// let mut text = String::from("b");
    /// ui.regex_tester("rx", &mut pattern, &mut text, &o);
    /// # }
    /// ```
    pub unsafe fn regex_tester(
        &mut self,
        id: impl AsRef<str>,
        pattern: &mut String,
        text: &mut String,
        o: &ffi::cui_regex_tester_opts,
    ) -> ffi::cui_regex_tester_result {
        // Refuse both buffers before either is prepared: `begin_c_string`
        // panics on an interior NUL, and panicking between the two would
        // leave `pattern` already filled for CUI while `text` stands.
        for s in [&*pattern, &*text] {
            assert!(!s.contains('\0'), "CUI strings must not contain NUL bytes: {s:?}");
        }
        begin_c_string(pattern, 255);
        begin_c_string(text, 255);
        let r = unsafe {
            ffi::cui_regex_tester_ex(
                self.ctx,
                self.cs(&id),
                pattern.as_mut_ptr() as *mut c_char,
                pattern.capacity(),
                text.as_mut_ptr() as *mut c_char,
                text.capacity(),
                o,
            )
        };
        sync_c_string(pattern);
        sync_c_string(text);
        r
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A request builder bar (C's `cui_request_bar`). Writes the URL.
    pub unsafe fn request_bar(
        &mut self,
        id: impl AsRef<str>,
        method: &mut i32,
        url: &mut String,
        o: &ffi::cui_request_bar_opts,
    ) -> ffi::cui_request_bar_result {
        begin_c_string(url, 511);
        let r = unsafe {
            ffi::cui_request_bar_ex(self.ctx, self.cs(&id), method, url.as_mut_ptr() as *mut c_char, url.capacity(), o)
        };
        sync_c_string(url);
        r
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// C keeps the node labels and the format in its paint data and reads
    /// them at draw time: they must be frame-arena (`Ui::cstr`) or `&'static`.
    /// Sankey diagram (C's `cui_sankey`).
    pub unsafe fn sankey(&mut self, id: impl AsRef<str>, nodes: &[&str], links: &[ffi::cui_sankey_link], o: &ffi::cui_sankey_opts) -> i32 {
        crate::assert_value_format_c(o.format);
        assert!(!nodes.is_empty() && !links.is_empty());
        let ids = self.arena.cstr_array(nodes);
        unsafe {
            ffi::cui_sankey_ex(self.ctx, self.cs(&id), ids, nodes.len() as i32, links.as_ptr(), links.len() as i32, o)
        }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// Schedule picker (C's `cui_schedule_picker`). Writes the cron text.
    pub unsafe fn schedule_picker(&mut self, id: impl AsRef<str>, cron: &mut String, o: &ffi::cui_schedule_opts) -> ffi::cui_schedule_result {
        begin_c_string(cron, 127);
        let r = unsafe { ffi::cui_schedule_picker_ex(self.ctx, self.cs(&id), cron.as_mut_ptr() as *mut c_char, cron.capacity(), o) };
        sync_c_string(cron);
        r
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A button with a dropdown of extra actions (C's `cui_split_button`).
    /// Returns the chosen item's index or -1.
    pub unsafe fn split_button(&mut self, label: impl AsRef<str>, items: &[&str], o: &ffi::cui_split_button_opts) -> i32 {
        assert!(!items.is_empty());
        let ids = self.arena.cstr_array(items);
        unsafe { ffi::cui_split_button_ex(self.ctx, self.cs(&label), ids, items.len() as i32, o) }
    }

    /// Process steps (C's `cui_stepper`).
    pub fn stepper(&mut self, steps: &[&str], current: i32) {
        assert!(!steps.is_empty());
        let ids = self.arena.cstr_array(steps);
        unsafe { ffi::cui_stepper(self.ctx, ids, steps.len() as i32, current) }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// Tag input (C's `cui_tag_input`). Tags are comma separated in `value`.
    pub unsafe fn tag_input(&mut self, id: impl AsRef<str>, value: &mut String, o: &ffi::cui_tag_opts) -> bool {
        begin_c_string(value, 255);
        let ok = unsafe { ffi::cui_tag_input_ex(self.ctx, self.cs(&id), value.as_mut_ptr() as *mut c_char, value.capacity(), o) };
        sync_c_string(value);
        ok
    }

    /// Terminal emulator state (C's `cui_terminal_init`). `text` is the
    /// scrollback buffer, `lines` the row cache.
    ///
    /// # Safety
    ///
    /// `t` keeps pointers to `text`'s buffer (all of its capacity) and to
    /// `lines`, and every later use of `t` (`Ui::terminal`, the
    /// `cui_terminal_*` functions) reads and writes through them. For as long
    /// as `t` is used, `text` and `lines` must stay alive and must not be
    /// moved, grown, shrunk or otherwise touched.
    pub unsafe fn terminal_init(
        &mut self,
        t: &mut ffi::cui_terminal_buffer,
        text: &mut String,
        lines: &mut [ffi::cui_terminal_line],
    ) {
        begin_c_string(text, 8191);
        unsafe {
            ffi::cui_terminal_init(t, text.as_mut_ptr() as *mut c_char, text.capacity(), lines.as_mut_ptr(), lines.len() as i32)
        }
        sync_c_string(text);
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A row of toggles (C's `cui_toggle_group`). One flag per label.
    pub unsafe fn toggle_group(&mut self, id: impl AsRef<str>, labels: &[&str], values: &mut [bool], o: &ffi::cui_toggle_group_opts) -> bool {
        assert!(!labels.is_empty() && values.len() >= labels.len());
        let ids = self.arena.cstr_array(labels);
        unsafe {
            ffi::cui_toggle_group_ex(self.ctx, self.cs(&id), ids, labels.len() as i32, values.as_mut_ptr(), o)
        }
    }

    /// Encodes `pairs` as a query string onto `url` — after its path,
    /// keeping any fragment (C's `cui_url_set_params`). This edits the
    /// string on every platform, not only the web build. False when the
    /// result did not fit the buffer (`url` is left as it was).
    ///
    /// Every enabled pair's `key` and non-empty `value` must be
    /// NUL-terminated within their fixed arrays — C encodes both with
    /// `strlen` — and the call panics on one that is not (the check is
    /// inline data, so the wrapper can make it). Pairs C skips (disabled,
    /// or an empty key) never get their arrays scanned and are exempt.
    pub fn url_set_params(&mut self, url: &mut String, pairs: &[ffi::cui_kv_pair]) -> bool {
        assert!(!pairs.is_empty());
        for p in pairs {
            if !p.enabled || p.key[0] == 0 {
                continue;
            }
            assert!(
                p.key.contains(&0) && (p.value[0] == 0 || p.value.contains(&0)),
                "url_set_params: an enabled pair's key or value has no NUL terminator (C reads both with strlen)"
            );
        }
        begin_c_string(url, 511);
        let ok = unsafe {
            ffi::cui_url_set_params(url.as_mut_ptr() as *mut c_char, url.capacity(), pairs.as_ptr(), pairs.len() as i32)
        };
        sync_c_string(url);
        ok
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A wheel picker (C's `cui_wheel_picker`). Writes the chosen index.
    pub unsafe fn wheel_picker(&mut self, id: impl AsRef<str>, items: &[&str], index: &mut i32, o: &ffi::cui_wheel_opts) -> bool {
        assert!(!items.is_empty());
        let ids = self.arena.cstr_array(items);
        unsafe { ffi::cui_wheel_picker_ex(self.ctx, self.cs(&id), ids, items.len() as i32, index, o) }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A key/value editor (C's `cui_kv_editor`). `count` tracks the used
    /// rows; `pairs` is the fixed-capacity table.
    pub unsafe fn kv_editor(&mut self, id: impl AsRef<str>, pairs: &mut [ffi::cui_kv_pair], count: &mut i32, o: &ffi::cui_kv_editor_opts) -> bool {
        assert!(!pairs.is_empty() && *count >= 0 && (*count as usize) <= pairs.len());
        unsafe {
            ffi::cui_kv_editor_ex(self.ctx, self.cs(&id), pairs.as_mut_ptr(), count, pairs.len() as i32, o)
        }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A nested filter/query builder (C's `cui_query_builder`). `count`
    /// tracks the used nodes; `nodes` is the fixed-capacity arena.
    pub unsafe fn query_builder(
        &mut self,
        id: impl AsRef<str>,
        fields: &[ffi::cui_query_field],
        nodes: &mut [ffi::cui_query_node],
        count: &mut i32,
        o: &ffi::cui_query_opts,
    ) -> bool {
        assert!(!fields.is_empty() && !nodes.is_empty() && *count >= 0 && (*count as usize) <= nodes.len());
        unsafe {
            ffi::cui_query_builder_ex(self.ctx, self.cs(&id), fields.as_ptr(), fields.len() as i32, nodes.as_mut_ptr(), count, nodes.len() as i32, o)
        }
    }

    ///
    /// # Safety
    ///
    /// C reads the pointers inside `o` as they stand: every pointer must
    /// be null (the zeroed struct's "option off") or point at memory that
    /// stays valid as long as C reads it — through this call at least, and
    /// through the draw for the widgets that keep paint data (see the crate
    /// docs).
    /// A spline editor (C's `cui_curve_editor`). `count` tracks the used
    /// keys; `keys` is the fixed-capacity array.
    pub unsafe fn curve_editor(
        &mut self,
        id: impl AsRef<str>,
        keys: &mut [ffi::cui_curve_key],
        count: &mut i32,
        o: &ffi::cui_curve_opts,
    ) -> ffi::cui_curve_result {
        // C printf's both with one double as they stand
        crate::assert_value_format_c(o.x_format);
        crate::assert_value_format_c(o.y_format);
        assert!(!keys.is_empty() && *count >= 0 && (*count as usize) <= keys.len());
        unsafe {
            ffi::cui_curve_editor_ex(self.ctx, self.cs(&id), keys.as_mut_ptr(), count, keys.len() as i32, o)
        }
    }

    /// Uploads an RGBA8 image as a GPU texture (C's `cui_image_create`).
    /// The handle stays valid until [`Ui::image_destroy`](Self::image_destroy).
    pub fn image_create(&mut self, w: i32, h: i32, rgba: &[u8]) -> usize {
        // The byte count is multiplied in u64: `(w * h * 4) as i32` wrapped
        // in release, and e.g. 32768 × 32768 with an empty slice passed the
        // length check before C read the size off the dangling pointer.
        assert!(
            w >= 0 && h >= 0 && (w as u64) * (h as u64) * 4 == rgba.len() as u64,
            "rgba must be w*h*4 bytes"
        );
        unsafe { ffi::cui_image_create(self.ctx, w, h, rgba.as_ptr().cast()) }
    }

    /// Loads a color emoji font from memory (C's `cui_emoji_font_load_memory`).
    /// CUI takes a copy, so `data` only needs to live for the call. Returns
    /// false for a font under 12 bytes or one CUI cannot open. To lend CUI
    /// the buffer instead (no copy, but it must then outlive the context),
    /// call the raw `cui_sys` function.
    pub fn emoji_font_load_memory(&self, data: &[u8]) -> bool {
        unsafe { ffi::cui_emoji_font_load_memory(self.ctx, data.as_ptr().cast(), data.len(), true) }
    }

    /// Words fade and rise into place one after another (C's `cui_word_rotate`).
    pub fn word_rotate(&mut self, id: impl AsRef<str>, words: &[&str], interval: f32, o: &crate::TextFx) {
        assert!(!words.is_empty());
        let ids = self.arena.cstr_array(words);
        let fo = o.flatten(self.arena);
        unsafe { ffi::cui_word_rotate_ex(self.ctx, self.cs(&id), ids, words.len() as i32, interval, &fo) }
    }

    /// A horizontally scrolling page carousel (C's `cui_carousel_begin`);
    /// pair with `carousel_end`, and `carousel_slide_begin` /
    /// `carousel_slide_end` around each page. This call clamps `index` into
    /// range and may advance it (auto-advance); the arrows and dots in
    /// `carousel_end` write the slide the user picked into it.
    ///
    /// # Safety
    ///
    /// C keeps the `index` pointer and reads and writes it in the matching
    /// [`carousel_end`](crate::Ui::carousel_end). Until that returns, `index`
    /// must stay alive, must not move, and must not be read or written
    /// through any other reference.
    pub unsafe fn carousel_begin(
        &self,
        id: impl AsRef<str>,
        count: i32,
        index: &mut i32,
        opts: &ffi::cui_carousel_opts,
    ) -> bool {
        unsafe { ffi::cui_carousel_begin(self.ctx, self.cs(&id), count, index, opts) }
    }

    /// The app's month and weekday names (C's `cui_set_strings`): what
    /// calendars, date pickers and the like show. Fields left null fall
    /// back to CUI's English.
    ///
    /// # Safety
    ///
    /// C keeps the pointer, and every pointer inside it, until a later
    /// `set_strings` or the context is destroyed: the names are read
    /// whenever a calendar renders, frame after frame. `strings` and every
    /// string in it must stay alive and in place for that long — a `static`
    /// table, or one you keep alive on purpose, is the simple answer.
    pub unsafe fn set_strings(&self, strings: &ffi::cui_strings) {
        unsafe { ffi::cui_set_strings(self.ctx, strings) }
    }
}

/// The date `days` days after the epoch CUI uses (C's `cui_date_from_days`).
#[allow(dead_code)] // used by the gallery example
pub fn date_from_days(days: i32) -> Date {
    Date::from_ffi(unsafe { ffi::cui_date_from_days(days) })
}

/// Converts a borrowed C string from the library into a Rust `String`.
fn str_of(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { core::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned())
    }
}

/// The display name of a key, e.g. `"F5"` (C's `cui_key_name`).
pub fn key_name(key: Key) -> Option<String> {
    str_of(unsafe { ffi::cui_key_name(key.to_ffi() as i32) })
}

/// The reason line for an HTTP status, e.g. `"Not Found"` (C's `cui_http_reason`).
pub fn http_reason(status: i32) -> Option<String> {
    str_of(unsafe { ffi::cui_http_reason(status) })
}

/// The name of an HTTP method token, e.g. `"GET"` (C's `cui_http_method_name`).
pub fn http_method_name(method: i32) -> Option<String> {
    str_of(unsafe { ffi::cui_http_method_name(method) })
}

/// The symbol of a query-builder operator (C's `cui_query_op_name`).
pub fn query_op_name(ty: i32, op: i32) -> Option<String> {
    str_of(unsafe { ffi::cui_query_op_name(ty, op) })
}

/// One row of a [`cui_log_buffer`](cui_sys::cui_log_buffer) (C's `cui_log_get`).
/// Returns the line's metadata and its text, or `None` when `i` is out of
/// range (C returns a NULL line pointer) or the line is empty.
///
/// # Safety
///
/// `buf` must be a log buffer CUI set up — through `cui_sys::cui_log_init`
/// or [`Ui::log_view`](crate::Ui::log_view) — with `lines`, `line_cap` and
/// `text` describing real storage. C indexes `lines[(first + i) % line_cap]`
/// and reads `text + line.offset`: a zeroed or hand-made buffer was a
/// division by zero or a wild read (the struct's fields are public because
/// the log API is raw surface; the binding cannot check any of it).
pub unsafe fn log_get(buf: &ffi::cui_log_buffer, i: i32) -> Option<(ffi::cui_log_line, String)> {
    let mut text: *const c_char = core::ptr::null();
    let line = unsafe { ffi::cui_log_get(buf, i, &mut text) };
    if line.is_null() {
        return None;
    }
    let line = unsafe { *line };
    if line.len == 0 || text.is_null() {
        return None;
    }
    str_of(text).map(|s| (line, s))
}

/// Days since the CUI epoch (C's `cui_date_to_days`).
#[allow(dead_code)] // used by the gallery example
pub fn date_to_days(d: Date) -> i32 {
    unsafe { ffi::cui_date_to_days(d.to_ffi()) }
}

/// Today according to the system clock (C's `cui_date_today`).
#[allow(dead_code)] // used by the gallery example
pub fn date_today() -> Date {
    Date::from_ffi(unsafe { ffi::cui_date_today() })
}

/// Re-derives a String from a buffer CUI edited (NUL-terminated, UTF-8
/// re-validated), tolerating a zero-capacity buffer (nothing for CUI to
/// have written into) — `otp_input`'s case, where a non-positive length
/// leaves the buffer untouched.
pub(crate) fn sync_buffer(value: &mut String) {
    if value.capacity() == 0 {
        return; // the caller never sized a buffer for CUI to write into
    }
    crate::sync_c_string(value)
}

/// A frame-lived copy of `items` in the arena, for arrays C keeps a pointer
/// to after the call returns; null for an empty slice.
fn frame_copy<T: Copy>(arena: &Arena, items: &[T]) -> *const T {
    if items.is_empty() {
        core::ptr::null()
    } else {
        arena.struct_array(items)
    }
}

#[cfg(test)]
mod retained_pointer_tests {
    use crate::arena::Arena;
    use crate::test_support::frame;
    use crate::{Table, TableColumn};
    use cui_sys as ffi;

    #[test]
    fn frame_copies_live_in_the_arena() {
        let arena = Arena::new();
        let items = vec![3i32, 1, 2];
        let p = super::frame_copy(&arena, &items);
        drop(items); // the copy must not depend on the caller's slice
        assert_eq!(unsafe { core::slice::from_raw_parts(p, 3) }, &[3, 1, 2]);
        assert!(super::frame_copy::<i32>(&arena, &[]).is_null());
    }

    #[test]
    fn table_cells_after_begin_read_live_columns() {
        frame(|ui| {
            let cols = [TableColumn { title: "Name", ..Default::default() }, TableColumn { title: "Qty", ..Default::default() }];
            if ui.table_begin("t", &cols, &mut Table::default()) {
                for _ in 0..50 {
                    ui.table_row(false);
                    ui.table_cell_text("a");
                    ui.table_cell_text(format!("{}", 1)); // heap churn between cells
                }
                ui.table_end();
            }
        });
    }

    #[test]
    fn reorder_and_data_grid_take_temporaries() {
        frame(|ui| {
            let mut order = vec![2, 0, 1];
            ui.reorder_begin("r", &mut order);
            assert_eq!(order, [2, 0, 1], "no drag: the order comes back unchanged");
            for i in 0..3 {
                ui.reorder_item(i, |ui| {
                    ui.text("row");
                });
            }
            assert!(!ui.reorder_end());
            ui.reorder_begin("empty", &mut []);
            ui.reorder_end();

            let (mut first, mut last) = (0, 0);
            let title = ui.cstr("Name");
            // the column array is a temporary: gone when begin returns
            // SAFETY: the opts' pointer fields are all null, and `first`/
            // `last` are locals that outlive the grid.
            if unsafe { ui.data_grid_begin("g", &[ffi::cui_grid_column { title, ..Default::default() }], 3, &mut first, &mut last, &Default::default()) } {
                for row in first..last {
                    ui.data_grid_row(row);
                    ui.data_grid_cell_text("x");
                }
                ui.data_grid_end();
            }
        });
    }

    #[test]
    fn carousel_end_reads_the_callers_index() {
        frame(|ui| {
            let mut index = 99;
            // SAFETY: `index` is a local that outlives the `carousel_end` below.
            unsafe { ui.carousel_begin("tour", 4, &mut index, &Default::default()) };
            assert_eq!(index, 3, "begin clamps the index into range");
            for _ in 0..4 {
                ui.carousel_slide(|ui| {
                    ui.text("slide");
                });
            }
            ui.carousel_end(); // reads (and on a click writes) `index`
        });
    }

    #[test]
    fn set_strings_keeps_the_table_cui_reads_from() {
        let table = ffi::cui_strings {
            month: [c"Januar".as_ptr(); 12],
            month_short: [c"Jan".as_ptr(); 12],
            weekday: [c"Montag".as_ptr(); 7],
            weekday_short: [c"Mo".as_ptr(); 7],
            weekday_min: [c"Mo".as_ptr(); 7],
            today: c"Heute".as_ptr(),
        };
        frame(|ui| {
            // SAFETY: `table` outlives the context, which this frame helper
            // creates and destroys around the closure.
            unsafe { ui.set_strings(&table) };
            let kept = unsafe { ffi::cui_get_strings(ui.ctx) };
            assert_eq!(kept, &table as *const ffi::cui_strings);
            // a calendar reads the table while it renders
            // SAFETY: no pointers outside the frame arena are involved.
            unsafe { ui.month_calendar("cal", &mut ffi::cui_date::default(), &[], &Default::default()) };
        });
    }

    #[test]
    fn a_font_that_cui_cannot_open_is_refused() {
        frame(|ui| {
            // C returns -1 for under 12 bytes and for data stbtt cannot read
            assert_eq!(ui.font_load_memory(&[]), -1);
            assert_eq!(ui.font_load_memory(&[0u8; 16]), -1);
            assert_eq!(ui.font_load_file("no/such/font.ttf"), -1);
            // the built-in roles are still there afterwards
            ui.font_set_role(crate::font::BODY, crate::font::BODY);
            ui.font_add_fallback(crate::font::BODY, crate::font::ICONS);
        });
    }
}

/// The ffi-hand functions that had been listed as hand-bound without a
/// wrapper (so the safe layer could not reach them): each one linked and
/// behaving as its C counterpart does headless.
#[cfg(test)]
mod hand_bound_wrappers {
    use crate::test_support::frame;
    use crate::types::{Key, Mods};

    #[test]
    fn path_bar_reports_its_segments_and_no_click() {
        frame(|ui| {
            // SAFETY: the segments are arena strings; the opts' pointers are null.
            let r = unsafe { ui.path_bar("pb", &["repo", "cui", "src"], &Default::default()) };
            assert_eq!(r.clicked, -1);
            assert_eq!(r.submitted, None);
            // an empty bar goes to C as NULL and count 0, which it handles
            // SAFETY: as above.
            let r = unsafe { ui.path_bar("pb-empty", &[], &Default::default()) };
            assert_eq!(r.clicked, -1);
        });
    }

    #[test]
    fn input_file_drop_feeds_dropped_file() {
        frame(|ui| {
            ui.input_file_drop(&["/tmp/a.txt", "/tmp/b.txt"], 12., 34.);
            assert_eq!(ui.dropped_file(0).as_deref(), Some("/tmp/a.txt"));
            assert_eq!(ui.dropped_file(1).as_deref(), Some("/tmp/b.txt"));
            assert_eq!(ui.dropped_file(2), None);
        });
    }

    #[test]
    fn shortcut_label_names_the_key() {
        frame(|ui| {
            let label = ui.shortcut_label(Mods::CTRL, Key::K);
            assert!(!label.is_empty(), "Ctrl K has a label");
            assert!(label.contains('K'), "{label:?}");
            // no key: the empty label
            assert_eq!(ui.shortcut_label(Mods::CTRL, Key::None), "");
        });
    }

    #[test]
    fn dock_save_of_a_fresh_dock_is_empty_and_valid() {
        frame(|ui| {
            let mut out = String::new();
            let n = ui.dock_save("no-dock-yet", &mut out);
            assert_eq!((n, out.as_str()), (0, ""));
        });
    }

    #[test]
    fn the_code_editor_keeps_the_text() {
        frame(|ui| {
            let mut code = String::from("fn main() {}\n");
            // SAFETY: the opts' pointer fields are all null.
            let r = unsafe { ui.code_editor("editor", &mut code, &Default::default()) };
            assert!(r.line_count >= 1);
            assert!(code.starts_with("fn main()"), "buffer rewritten: {code:?}");
        });
    }

    #[test]
    fn prop_rows_take_slices_and_strings() {
        frame(|ui| {
            let mut idx = 1;
            // SAFETY: the opts' pointer fields are all null.
            assert!(!unsafe { ui.prop_enum("enum", &["A", "B", "C"], &mut idx, &Default::default()) });
            assert_eq!(idx, 1);
            let mut v = String::from("hello");
            // SAFETY: as above.
            assert!(!unsafe { ui.prop_text("text", &mut v, &Default::default()) });
            assert_eq!(v, "hello");
        });
    }

    #[test]
    fn a_cell_edit_outside_a_grid_is_refused() {
        frame(|ui| {
            let mut v = String::from("keep");
            assert!(!ui.data_grid_cell_edit(&mut v));
            assert_eq!(v, "keep");
        });
    }

    #[test]
    fn the_regex_tester_takes_null_flags_and_edits_both_buffers() {
        frame(|ui| {
            let mut pattern = String::from("o+h");
            let mut text = String::from("sooooh happy");
            // SAFETY: the opts' pointer fields are all null (`flags` falls
            // back to the widget's own storage).
            let r = unsafe { ui.regex_tester("rx", &mut pattern, &mut text, &Default::default()) };
            assert!(r.valid);
            assert!(r.matches >= 1, "o+h matches 'sooooh happy' at least once");
            assert_eq!((pattern.as_str(), text.as_str()), ("o+h", "sooooh happy"));
        });
    }
}
