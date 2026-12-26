# Changelog — `cui` (the safe layer; package `cui-rs`)

## Unreleased

Needs the matching unreleased `cui-sys` (publish `cui-sys` first). Soundness fixes —
each was reachable from safe code — plus the follow-through for the
corrected `cui-sys` signatures (see its changelog).

Changed — the generated layer no longer pretends to be safe:

- **Generated methods that hand C a raw-pointer-bearing type are `unsafe
  fn` now** (**API change**, every one listed by its `# Safety` section).
  They took `&ffi::*_opts` structs and slices of item structs whose
  pointer fields C dereferences, as *safe* methods: an opts `format`
  pointing at a dropped `CString`, or at any garbage an integer cast
  produces, compiled with no `unsafe` anywhere and segfaulted — verified
  with a 16-line program through `bar_list`. A thin wrapper cannot check
  a pointer it did not allocate, so a safe signature was a lie; the
  checked `cui::*` option structs (the `_with` methods) remain the safe
  path, and `Ui::cstr` hands out frame-lived strings for the raw ones.
  ~84 generated methods (17 pointer-free wrappers came back safe — see
  below) and 28 hand-written ones (`blame`, `path_bar`, the `prop_*`
  family, `gradient_editor`, `sankey`, `radar_chart`, `regex_tester`,
  `query_text`, `log_get`, …) carry the contract now; the hand-written
  ones document what C reads at paint time (`radar_chart`, `sankey` keep
  labels and format in their paint data).
- **The `CUI__SCOPE` macros became closures in the generated layer**
  (**API change**). `accordion_begin`/`accordion_end` and 19 more widget
  pairs were exposed as two bare safe methods each, losing what the C
  macro guarantees: the body runs only while the scope is shown
  (`CUI__SCOPE_IF`), and `end` always runs exactly once. Collapsed,
  `accordion_end()` executed three `cui__close` calls against whatever
  containers happened to be open. They are closures now — `ui.accordion(..,
  |ui| …)` with a panic-safe guard — for `accordion`, `tree`, `popover`,
  `hover_card`, `expandable_card`, `dock_panel`, `menu_bar_menu`,
  `inspector` (shown-only), and `button_group`, `toolbar`, `status_bar`,
  `dock`, `dockspace`, `menu_bar`, `node_content`, `card_stack_item`,
  `carousel_slide`, `reorder_item` (unconditional). Pairs whose `end`
  returns a value kept their standalone methods (`card_stack`, whose end
  reports the swiped-away card; `swipe_item`).
- **`Ui::virtual_list` is hand-written with a better closure** (**API
  change**): the C macro's `int *first, int *last` are outputs, and a
  plain `FnOnce(&mut Ui)` closure cannot read what `begin` writes. The
  closure receives the visible range — `|ui, first, last|`.
- **`Context::input_*` no longer shadows the generated `Ui::input_*`
  methods.** `scripts/gen_ffi.py` collected "already hand-written" names
  from whole files, so the new `Context::input_key` etc. made the
  generator delete the four `Ui::input_key` / `input_mouse_button` /
  `input_mouse_move` / `input_text` methods on its next run (a
  regenerate run diverged from the committed file; the CI freshness
  check would have caught it). Names are collected from `impl Ui` blocks
  only now.
- **`Ui::id_scope`, `Ui::id_scope_int` and `Ui::disabled_scope`** run
  their closure inside the scope and pop it even on a panic — the
  closure forms of `push_id` / `push_id_int` / `disabled` (C's
  `cui_id_scope` / `cui_disabled_scope` macros). The guards only tie
  their pop to a drop, not to lexical nesting; their docs now say so.
- **`Text::selectable`** — the C option existed; the safe struct's field
  was missing, so selectable text could not be turned on.
- **The pointer-free generated methods are safe again** (17 of them).
  `type_has_ptr` in `scripts/gen_ffi.py` treated every `cui_*` name it
  could not find as a pointer-bearing struct — the header's enums
  (reached through `cui_size`'s `kind`, `cui_placement`'s `placement`, …)
  and the scalar typedefs (`cui_font`, `cui_id`, `cui_texture`) included —
  so wrappers over plain data went out `unsafe` for nothing: `skeleton`
  carried a `# Safety` contract over a plain `cui_size`. Enums and the
  scalar typedefs are recognized now, and `skeleton`, `shimmer_text`,
  `text_reveal`, `popover`, `hover_card`, `inspector`, `markdown`,
  `loader`, `image`, `image_viewer`, `cropper`, `gradient_text`,
  `spotlight`, `waveform`, `card_stack_begin`, `diff_view_rows` and
  `node_editor_begin` are plain methods. Each was checked against the C
  source before the flip: the `&mut` out-parameters among them are read
  and written during the call only (`waveform`'s paint data copies
  `*progress` by value; `image_viewer`/`cropper` write `view`/`crop` back
  during the call and draw from their own widget state;
  `node_editor_begin` uses `view` inside the call).

Fixed:

- **`Input::max_bytes` at or below the field's current length panics
  now.** C bounds edits by `cap - 1 - len`; a limit at or below the text
  made every edit silently refused and truncated the text on undo — a
  field that froze. The panic names both sizes; the field's doc states
  the rule.
- **`regex_tester` prepares both buffers only after both are
  validated.** `pattern` was already NUL-filled for CUI when a bad
  `text` panicked mid-preparation.
- **`Ui::blame`'s docs describe the cache-identity caveat**: C keys its
  block-comment cache by the `lines` pointer, and frame-arena strings
  reuse addresses across frames, so a same-length edit may not re-run it
  (upstream's own static-buffer callers share the limitation).
- `url_set_params`' doc said "a no-op natively"; the C implementation
  rewrites the string on every platform. `types.rs` had `series`'s doc on
  `with_alpha`.

- **`App` and the `cui_app_*` declarations are gated on the `app` feature.**
  With `--no-default-features` the safe layer still referenced the
  `cui_app_*` symbols the C side compiles out (`CUI_NO_APP`): the lib
  compiled, and a program using it failed at link time with missing symbols
  — which is exactly what CI could not see, since it only ran
  `cargo build --lib`. `App`, `AppDesc` and `Ui::file_dialog` exist only
  with the feature now, and CI links the no-default-features test binaries
  (they drive `cui_ctx` and the widgets, so the bring-your-own-window path
  is exercised for real).
- **Editable text buffers refuse interior NUL bytes.** A `String` like
  `"a\0b"` came back from `ui.input` as `"a"`: C reads the buffer with
  `strlen`, so everything after the first NUL was silently dropped.
  `begin_c_string` panics now, as `Arena::cstr` always did on the strings
  handed out as arguments.
- **Value formats are checked.** `Slider::format`, `Chart::format`,
  `DotChart::format` / `x_format` and `EventTrack::format` went to C's
  `vsnprintf` as they stood: `Some("%s")` made printf read a pointer that
  was never passed (a crash from safe code). They accept `%%` and one float
  conversion, and panic on anything else.
- **An icon array shorter than the items is refused.** `Segmented::icons`,
  `Tabs::icons` and `Select::icons` are indexed by CUI with the *item*
  count, so one icon for three items read past the slice (a crash). They
  hold one entry per item now, or none.
- **`gradient_editor` refuses a `count` past the slice** (a crash from safe
  code). It is hand-written now: C reads `*count` stops before it ever
  looks at the capacity, so `count` must match `stops` (or be 0 or less
  for an empty editor).
- **`level_meter` and `prop_vec` refuse a slice shorter than its count**
  (each a crash from safe code): C clamps the count up to at least one and
  reads that many entries, and an empty slice's pointer is dangling. Both
  are hand-written now, with the one-entry-per-count assert the generated
  wrappers were missing at the low end. An empty `level_meter` slice is
  passed as NULL instead of refused — C reads silence, which is what an
  empty meter means.
- **`dot_chart` refuses a `count` past the series** (a crash from safe
  code): C copies `count` values out of *every* series that has any, so a
  series shorter than `count` read past its slice. (An empty series goes to
  C as NULL and is skipped, so it is fine.)
- **`image_create` checks the buffer size without wrapping** (a crash from
  safe code in release): `(w * h * 4) as i32` overflowed — `32768 × 32768`
  with an empty slice passed the length check, and C read 4 GiB from the
  dangling pointer. The byte count is multiplied in `u64` now, and negative
  dimensions are refused.
- **Raw opts `format` fields are checked too.** Every method that takes a
  raw `cui_*_opts` validates its `format` / `x_format` / `y_format` fields
  before the call — one float conversion, as with the checked option
  structs (`tour`'s `count_format` gets its own rule: two ints, which is
  what C passes it). A `%s` arriving through a raw opts struct was still a
  crash from safe code after the checked structs were covered.
- **`measure_text`, `draw_emoji` and `emoji_supported` take no `len`**
  (**API change**): C read exactly `len` bytes of the string's copy, so a
  larger `len` read past it. The string's own byte length is passed.
- **`emoji_font_load_memory` is hand-written** (**API change**). It was
  `(&self, data: &c_void, size: usize, copy: bool)`: `size` was unchecked
  against `data`, and with `copy = false` CUI kept the pointer past the
  call while the signature borrowed it for the call. It is
  `(&self, data: &[u8])` and always copies; the zero-copy form is the raw
  `cui_sys` function.
- **`App` is not `Send`** (**API change**): a window and its GL context
  cannot move between threads on Win32 or Cocoa — `cui_app_destroy` would
  run on a thread that did not create them. Create it on the thread that
  runs its loop, as upstream documents.
- `scripts/gen_ffi.py` leaves a function to a hand-written method when a
  thin wrapper cannot vouch for its pointers (a `const void *` that no
  count turns into a slice, a text buffer with an `int` capacity); its
  buffer wrappers pass the buffer's capacity again (the argument was
  missing), and a `text, len` parameter pair no longer shadows a later
  pointer+count pair's length (latent — no current header function
  combines the two shapes).
- The crate docs say what a raw `opts` `format` may hold, and that `App`
  stays on its thread.
- **`file_dialog` no longer truncates long paths.** The buffer was 1024
  bytes while C truncates at the capacity and still reports success: a
  longer path came back cut and was handed over as a valid choice. It is
  4096 now.
- **The `todo` and `settings` examples: the confirm dialog stayed open
  after its button.** C clears a dialog's `open` for the x, Esc and a click
  outside only — never for a footer button — so the write-back that kept
  whatever C saw (`self.confirm_clear = confirm_clear`) overwrote the
  `false` the button's branch had just set: Clear, Cancel and Delete
  account did nothing visible. Both write back `local && action == None`
  now, the `Ui::dialog` docs state the rule, and a `Context` regression
  test pins C's side of it.
- **The last safe entry points that dereference caller pointers are
  `unsafe fn`.** `regex_tester` took raw opts whose `flags` is a
  `*mut i32` C reads and writes during the call (null falls back to the
  widget's own storage): a bogus pointer was a segfault with no `unsafe`
  anywhere. It carries a `# Safety` contract and a `compile_fail`
  doctest now. `query_text` took `cui_query_field`s whose `name` C
  renders with `strlen` — a dangling one crashed from safe code; it is
  `unsafe fn`, and it asserts every node's `value` NUL-terminated (C
  reads that with `strlen` too, so a full 64-byte array read past the
  node). `log_get` is `unsafe fn`: C indexes
  `lines[(first + i) % line_cap]` and reads `text + offset`, so a zeroed
  or hand-made buffer was a division by zero or a wild read
  (`Ui::log_view` already carried the same contract). `url_set_params`
  stays safe but asserts each enabled pair's `key`/`value`
  NUL-termination for the same strlen reason (a pair C skips — disabled,
  or an empty key — is exempt: its arrays are never scanned).

Changed:

- **Generated docs carry the whole upstream comment**: the first-line cut
  read mid-sentence ("…and request", `cui_animate`) and a group note could
  stand in for a function's own doc (`cui_measure_text` spoke only of text
  shaping). The same-line trailing comment rides along now (`cui_animate`
  gains "smooth, no overshoot"); `cui/src/icons.rs` is generated by
  `scripts/gen_ffi.py` from the pinned header too, under the CI freshness
  check like the rest of the generated surface.

- **`Arena` is chunked.** It was one growable `Vec`, so any growth moved
  every pointer already handed out in the frame: `cstr_array` wrote through
  its own freed base pointer, and every `*_with` method that combines
  arena strings (`Button::flatten` + the label, `chart_impl`, `blame`, …)
  could hand C a dangling pointer once a frame outgrew 8 KiB. Chunks never
  move now.
- **`Ui::state`** returned `&'a mut T` not tied to `&mut self`, so two calls
  gave two live `&mut` to the same memory, and it trusted zero bits to be a
  valid `T`. It now borrows `self`, starts from `T::default()`, and panics
  when an id is reused with a different `T` (the check lives in C's
  allocation, so it survives CUI's garbage collection). **API change**:
  `T` must be `'static`, and the returned reference's lifetime is shorter.
- **`signature_points`** passed `&cui_vec2` / `&i32` where C writes a
  pointer (an 8-byte write into 4 bytes). It is hand-written now and returns
  owned copies: `(Vec<cui_vec2>, Vec<i32>)`. **API change**: it no longer
  returns the point count.
- **`otp_input`** now grows the `String` to the `min(length, 12) + 1` bytes
  C writes (a short buffer was a heap overflow). `begin_c_string` leaves
  room for the NUL when a `String` is exactly full (C's `strlen` ran off
  the end).
- **`table_begin`** freed its column array on return, while C keeps the
  pointer and reads it in every `table_cell` / `table_cell_text` (a
  use-after-free in every table). The columns live in the frame arena now.
- **`Ui::canvas`** took any `T: Copy`, so `T` could borrow data that is
  gone when C calls the painter (at render time, in the next `App::frame`).
  **API change**: `T` must be `'static`; an over-aligned `T` panics.
- **`data_grid_begin`**, **`tree_table_begin`** and **`reorder_begin`** are
  hand-written: C keeps their arrays past the call. The column arrays and
  `order` are copied into the frame arena (`order` is copied back, as C
  only writes it during the call). **API change**: `tree_table_begin` is
  `unsafe` and takes `nodes: *mut [cui_tree_node]`, since C reads and
  writes the nodes until `tree_table_end`. C keeps the pointers inside
  `opts` as well (`selected`, `sort`, `cursor`, `anchor`; the tree table's
  `cursor`, `sort` and `label`/`user`) and reads and writes them up to the
  matching `*_end` — their docs say so now, and so must the columns'
  `title` strings outlive the call.
- **`data_grid_begin` is `unsafe`** (**API change**): C keeps the pointers
  inside `opts` and writes through them in every grid call up to
  `data_grid_end` — the docs said so, but the safe signature could not keep
  that promise (a safe caller could point `selected` at a temporary and let
  C write through the dangling pointer at click time). Same rule as
  `tree_table_begin`. `first`/`last` stay safe: C writes them during the
  begin call only.
- **`terminal_init`** is `unsafe` (**API change**): the terminal buffer
  keeps pointers into `text` and `lines` for as long as it is used.
- **`Ui::state` ids are its own.** The id went to C as given, into the
  table CUI's widgets use, so an id equal to a widget's (the same name
  hashed, a small integer) named the widget's memory, and a widget whose
  state was all zeroes looked like fresh storage and was overwritten. Ids
  are remapped one-to-one before they reach C.
- **`App::screenshot`** (new) returns `(width, height, pixels)` with the
  size CUI rendered at, read back from CUI, retrying once when that differs
  from `framebuffer_size` (a resize between frames, a rounding difference).
  `screenshot_rgba` is built on it and returns `None` rather than a buffer
  whose shape is not `framebuffer_size`.
- **`Arena` settles on one chunk.** A frame that needed several chunks kept
  only the largest, so it freed and reallocated the rest every frame; the
  reset now leaves a single chunk big enough for the whole frame.
- **`set_strings`** is `unsafe` (**API change**): C keeps the table pointer
  — and every string pointer inside it — until a later `set_strings` or the
  context dies, reading them whenever a calendar renders. The old safe
  signature accepted a borrow that ends when the call returns.
- **`carousel_begin`** is `unsafe` (**API change**): C keeps the `index`
  pointer and reads and writes it in the matching `carousel_end` (the
  arrows and dots write the picked slide there), after the borrow has
  ended.
- The crate docs now say that strings inside the raw `cui_*` item structs
  passed by slice (`bar_list`'s `label`, `scatter_chart`'s `name`, …) —
  and the string fields inside some widgets' raw `opts`, which C's paint
  data reads at draw time (`heatmap`'s `row_labels`/`col_labels`, the
  small charts' `format`) — are kept as they stand and read at draw time,
  after your code returns: make them `'static` or pass them through
  `Ui::cstr` (the arena's `cstr_array` for label arrays).
- **`TableSort`** is `#[repr(C)]` (C writes `column`/`descending` through a
  pointer cast from it) with compile-time layout assertions.
- **`textf` / `table_cell_textf`** passed their text as a printf format, so
  a `%` read variadic arguments that do not exist. The text is now the
  argument of a `"%s"` format and shown verbatim.
- **`blame`** asserts `lines.len() == line_commit.len()` (C indexes both
  with one count).
- **`App` has a `Drop`** that destroys the window and GL context (an early
  return or panic in a manual loop leaked them); `App::destroy` is now just
  `drop`.
- **`screenshot_rgba`** truncated the DPI scale, so 125% / 150% displays
  got `None` (and the logical size was used for the buffer). It uses the
  framebuffer size C uses; new `App::framebuffer_size()` gives it, and the
  gallery's PNG writer uses it.
- The gallery passed NUL-packed bytes for `options` / `choices` where C
  indexes a `const char *const *` (the corrected types exposed it).
- **Generated docs carry upstream's words.** The first doc fix missed one
  attachment case: a comment hanging off the end of one declaration was
  hung on the next one (`kanban_card_end` documented itself with
  `kanban_card_begin`'s "true when clicked"). `scripts/gen_ffi.py` now
  captures a same-line trailing comment for its own function, requires a
  standalone comment's `/*` to start its own line, and skips divider
  banners; the generated files are regenerated. `gen_safe.rs` also drops
  its `missing_docs` allow, so a generated method without any doc line
  fails the build.
- **`measure_text`, `draw_emoji` and `emoji_supported` panic** on a string
  over `i32::MAX` bytes instead of passing `i32::MAX` as the length (C
  reads exactly that many bytes of the string's copy, so the clamped
  length read past it).
- The text-field buffers grow to their wrapper's default now:
  `begin_c_string` grows a too-small `String` instead of leaving it short
  (a `String` of capacity 10 used to cap `chat_composer` at 10 bytes).
- `cui-rs` depends on `cui-sys` with `=0.1.3` (was `0.1.3`, i.e. a caret):
  the `+cui…` build metadata takes no part in semver comparisons, so the
  caret would pair this crate with a differently pinned `cui-sys` once
  0.1.4 ships. `Cargo.lock` is committed and CI builds `--locked`, so the
  tested dependency set is the shipped one.

Added:

- **The eight functions `ffi-hand.txt` promised are hand-bound now**:
  `Ui::code_editor`, `Ui::data_grid_cell_edit`, `Ui::dock_save`,
  `Ui::path_bar` (returning an owned `PathBarResult`), `Ui::prop_enum`,
  `Ui::prop_text`, `Ui::shortcut_label` and `Ui::input_file_drop`. They had
  been excluded from generation and then never written, so the code editor,
  the path bar, the inspector's enum/text rows, the dock layout and the
  file-drop simulation were reachable only through raw `cui-sys`.
  `scripts/gen_ffi.py` now fails when a hand-listed function has no wrapper
  in `cui/src`, so the list cannot drift again.
- **Font APIs**: `Ui::font_load_memory`, `font_load_file`, `font_set_role`
  and `font_add_fallback`. The safe layer had no way to load a font, so
  CJK and emoji fallbacks needed raw `cui-sys` calls. `font_load_memory`
  takes `&[u8]` and always copies, like `emoji_font_load_memory`.
- **`Input::max_bytes`**: the input limit was `value.capacity()` — an
  invisible allocator property (a default `String` gets 63 bytes, about 20
  CJK characters). The field states the limit in bytes, NUL included: the
  binding grows the string to it before the call and tells CUI to write no
  more even if the buffer is larger. `Input::max_bytes: 96` is C's
  `char buf[96]` (the todo example sets it now).
- `cui` re-exports `cui_sys`: the raw `cui_sys::*_opts` types the generated
  methods take are nameable as `cui::cui_sys::…` without adding the
  `cui-sys` dependency yourself.
- **`Context`** — a public headless context (C's `cui_create`): layout,
  widgets, ids and input with no window and no renderer. `set_viewport`,
  `frame`, and the input injectors a window backend would drive
  (`input_mouse_move` / `input_mouse_button` / `input_key` / `input_text`)
  are enough to test real interaction headlessly — the click-injection and
  dialog-semantics tests in this crate run on it, and so does the test
  helper now (`test_support::frame` is a fresh `Context` per frame).
- **`Ui::table`** — the closure form of `table_begin` / `table_end`: it ends
  the table even when the closure panics, like every container scope (the
  manual pair stays for flows a closure does not fit).

Removed:

- `Ui::state_on_free`: it passed no callback, so C called garbage when the
  state was freed; there is no sound closure story yet.

Also: the headless `frame` helper is shared (`test_support`) and destroys
its context on a panic; `soundness_regressions` covers the crash fixes
above (each crashed or read out of bounds before); the arena releases a
one-off oversized frame's memory on `reset` (it used to pin it for the
app's lifetime); CI renders a gallery page through Cocoa and Win32 (the
only places those window backends actually run) and checks that the
packaged crates build; CI runs the tests under
AddressSanitizer on Linux, smokes the examples there too, checks the
declared MSRV (`cargo +1.81 check`) and pins its nightly so an upstream
nightly regression does not fail it on its own; the crates declare
`rust-version = "1.81"`, and `Ui::canvas`'s docs say a panic in the paint
function aborts the process (it unwinds across a C callback); the license
text of the Lucide icons ships in the package (`licenses/`);
`scripts/check_png.py` now requires IHDR first, IEND last and a
pixel-data length that matches the dimensions; the crate docs list every
widget whose raw `opts` strings C reads at draw time (`sankey`, `waffle`
and `ruler_slider` were missing from that list).

## 0.1.3+cui1.4.0

The crate is published to crates.io as **`cui-rs`** (crates.io's `cui` name
belongs to an unrelated yanked 2017 crate). The library name stays `cui`, so
`use cui::…` is unchanged.

Fixed:

- **`cui::log_get` did not link** — it referenced `cui_log_get_raw`, a symbol
  the C library does not export; any program calling it failed at link time.
  It now calls C's `cui_log_get` and returns `None` for an out-of-range line
  (C answers those with a NULL pointer, which was also dereferenced).
- **Generated signatures that passed a single reference where C indexes a
  buffer** (undefined behaviour for any real caller, so no working call
  site existed — fixed in a patch release on that basis):
  - `Ui::hex_view` takes `data: &[u8]` (was `&u8` plus a separate `size`);
  - `Ui::gradient_editor` takes `stops: &mut [cui_gradient_stop]` and sizes
    the call from the slice (was a single element plus a raw `capacity`);
  - `Ui::diff_view_rows` takes `rows: &mut [cui_diff_row]` likewise.
- **Slice dimension asserts**: `heatmap`, `calendar_heatmap`, `level_meter`
  and `prop_vec` now assert up front that the slice covers the dimensions
  they pass to C, instead of letting C read past a short slice.
- `Arena` is exported (`pub use arena::Arena`): `Ui::arena` returned it, but
  the type could not be named outside the crate.
- All 22 broken intra-doc links resolved; the crate now denies
  `rustdoc::broken_intra_doc_links`.

## 0.1.2+cui1.4.0

- The c-string safety work in the text-field helpers (NUL-terminated, zeroed
  buffers in; UTF-8 re-validated, no self-overlapping copy out) extended to
  the generated layer; macOS window-layer build fixed
  (`_DARWIN_C_SOURCE`); the component gallery example — 12/12 upstream
  examples ported, 500/500 `CUI_API` functions bound.
- Known issues (all fixed in 0.1.3): `log_get` link error; the three broken
  generated signatures above; the gallery's screenshot PNGs carried a CRC-32
  where the zlib stream trailer requires Adler-32, so strict decoders
  rejected them.

## 0.1.1+cui1.4.0

- The component gallery port; complete release-API bindings.

## 0.1.0+cui1.4.0

- First release: safe bindings for the 11 base examples, digest-checked
  vendored sources, per-version layout tables, CI on all three desktop OSes.
