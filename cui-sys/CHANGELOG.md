# Changelog — `cui-sys` (raw FFI + the vendored C amalgamation)

## Unreleased

Changed:

- **`cui_ctx` and `cui_app` are distinct opaque types, not `c_void`
  aliases** (**API change**). They were `pub type … = core::ffi::c_void`,
  so a context pointer could be passed where the app was expected (and
  vice versa) with no cast and no diagnostic; they are zero-sized
  `#[repr(C)]` structs now (the header's own
  `typedef struct cui_ctx cui_ctx;`, mirrored). Code that only passes the
  pointers through — the normal use — is unaffected; an assignment that
  relied on the two naming the same `c_void` needs an explicit `as`
  cast. `cui_gl_renderer` / `cui_sw_renderer` keep their `c_void`
  spellings (the generated declarations name them as `c_void`).

0.1.3 shipped a batch of generated declarations that no caller could use
correctly. All of them came from `scripts/gen_ffi.py`, and none could be
seen by the tests (`tests/link.rs` took its parameter types from the Rust
declarations themselves; `tests/layout.rs` checked sizes and offsets only).
Fixed at the root in the generator, with the checks that were missing. Per
the README's versioning exception (a signature that could not have had a
working caller) these can ship in a patch release; every changed signature
is listed.

Fixed — extern declarations:

- **The `cui_app_*` declarations are `#[cfg(feature = "app")]` now.** They
  name symbols the C side compiles out under `CUI_NO_APP`, so a
  `--no-default-features` build of a downstream program failed at link time
  with missing symbols (the generated `tests/link.rs` gated them; the
  hand-written declarations did not). `cui_app_desc` stays: it is plain
  data, and the layout tests check it either way.
- **The structs implement `Default` by hand where the declared MSRV
  cannot.** `Default for *const T` and for `[T; N]` past 32 both postdate
  Rust 1.81, so every 1.81 build failed with 371 trait-bound errors in the
  generated structs (the msrv job's first real run caught them: the
  pull_request event had been going missing, so the job had never run).
  Pointer- and array-holding structs implement `Default` by hand now —
  `mem::zeroed()`, the same value the derive produces on newer compilers.

Fixed — struct fields:

- **Arrays of `const char *` were `[*mut c_char; N]`**: `cui_strings`'
  `month`, `month_short`, `weekday`, `weekday_short` and `weekday_min` are
  `[*const c_char; N]` now, as C declares them (same layout). This one is
  declaration correctness, not the exception above — a `*mut` array built
  from `CString::into_raw` did work — so code filling those fields swaps
  its `*mut` for `*const` (`CString::as_ptr` gives one directly).

Fixed — extern signatures (each is what C declares in `cui.h`):

- **Dropped function-pointer parameter** — C calls whatever sat in the
  missing argument's register: `cui_state_on_free` (lost `fn`) and
  `cui_tree_sort` (lost `cmp`; the caller's `user` landed in `cmp`'s slot and
  was called as code). Both now take
  `Option<unsafe extern "C" fn(..)>`.
- **`const char *const *` was `*mut c_char`** (one pointer level lost):
  `cui_blame_ex`, `cui_feature_flags_ex`, `cui_input_file_drop`,
  `cui_multi_select_ex`, `cui_path_bar_ex`, `cui_pipeline_ex`,
  `cui_prop_enum_ex`, `cui_query_match`, `cui_radar_chart_ex`,
  `cui_sankey_ex`, `cui_split_button_ex`, `cui_stepper`,
  `cui_toggle_group_ex`, `cui_wheel_picker_ex`, `cui_word_rotate_ex` — now
  `*const *const c_char`. The same bug in 14 opts-struct fields (`labels`,
  `group_names`, `places`, `options`, `row_labels`, `col_labels`,
  `categories`, `month_names`, `day_names`, `icons` ×2, `choices`,
  `item_icons`, `source`).
- **Pointer out-parameters lost a level**: `cui_regex_search`'s `error`
  (`*mut *const c_char`) and `cui_signature_points`' `points` /
  `stroke_ends` (`*mut *const T`).
- **Variadics were declared non-variadic** (undefined behaviour to call a
  variadic C function through a fixed prototype): `cui_textf`,
  `cui_table_cell_textf`, `cui_terminal_printf`, `cui_log_append` now end in
  `...`.
- **`cui_log_appendv` is no longer bound**: its `va_list` was declared as
  `c_void`, an ABI mismatch with no portable Rust spelling. Use the
  variadic `cui_log_append` or `cui_log_append_text`.
- **`cui_create` takes `*const cui_ctx_desc`** (was `*const c_void`); the
  `cui_ctx_desc` and `cui_allocator` structs are now bound (with layout
  checks).

Fixed — constants:

- **`1 << N` enum initializers were evaluated as the running counter**:
  `CUI_TREE_HAS_CHILDREN/OPEN/SELECTED/LOADING` were 0/1/2/3 instead of
  1/2/4/8 (`CUI_MOD_*` had the same bug in `gen.rs` and was only hidden by
  hand-written copies). The generator now evaluates constant expressions and
  fails on anything it cannot evaluate.
- The 59 constants duplicated by hand in `lib.rs` are gone (`gen.rs` is the
  single source, checked against C). **Removed**: `CUI_COMPOSER_RECORD`,
  `CUI_COMPOSER_CANCEL`, `CUI_COMPOSER_VOICE` (32/64/128) — they do not
  exist upstream, whose `cui_composer` flags end at `MODEL` (16).

Fixed — generated docs: rustdoc comments were attached to the wrong
function (comment offsets were taken from the wrong text); each item now
carries the comment directly above it in the header. The fix missed one
attachment case, now handled too: a comment hanging off the end of one
`CUI_API` declaration was still hung on the next one (the two are
separated by only a newline, which read as "directly above") —
`kanban_card_end` documented itself with `kanban_card_begin`'s "true when
clicked". `scripts/gen_ffi.py` captures a same-line trailing comment for
its own function, requires a standalone comment's `/*` to start its own
line, and skips divider banners; the generated files are regenerated, and
`gen_safe.rs` drops its `missing_docs` allow so a method without any doc
line fails the build.

Added — the checks that would have caught all of the above:

- **`probe/sigcheck.c`** (generated) assigns every Rust extern, mapped back
  to C, to a function pointer; `scripts/sigcheck.sh` builds it with
  `-Werror`, so a parameter count, pointer level, qualifier or variadic
  mismatch against `cui.h` fails. Runs in CI and from `vendor.sh`.
- **Every enum value is checked**: all 314 header members and every variant
  of the hand-written `#[repr]` enums against the C probe (`tests/layout.rs`;
  the old probe spot-checked 18).
- The generator now fails (instead of skipping) on any parameter, field or
  enum initializer it cannot parse, and CI fails when the committed
  generated files are stale.

Changed:

- `build.rs` matches macOS targets exactly (`*-apple-darwin`) and fails with
  a named error on the other Apple targets (iOS, tvOS, watchOS, visionOS,
  Catalyst), which it used to arm with Objective-C flags and Cocoa
  frameworks those targets do not have.
- The packaged crate no longer ships `probe/` — the C sources of the ABI
  checks are repo-side inputs (`vendor.sh`, `scripts/sigcheck.sh`), and
  nothing inside the package reads them. `layout/` stays: the packaged
  layout tests check their tables against it.
- Both crates declare `rust-version = "1.81"` (workspace-wide): the
  documented behavior that a panic in a `Ui::canvas` paint callback aborts
  the process — an unwind across a C callback — is only defined from 1.81.
- `build.rs` links Cocoa/QuartzCore/OpenGL (macOS) and X11 (Linux) only with
  the `app` feature, the only code that uses them.
- `build.rs` error messages no longer send crates.io users to `./vendor.sh`
  (it is not in the package) when it is absent.
- `CUI_VERSION_MAJOR` / `CUI_VERSION_MINOR` are extracted from the pinned
  header by `build.rs` instead of being hand-written copies nothing checked
  (a pin move would have left them behind silently), and a test pins them
  against `CUI_VERSION_STRING`.
- `cui/src/icons.rs` is generated by `scripts/gen_ffi.py` from the pinned
  header's `CUI_ICON_*` defines, under the same rule as the bindings: one
  generator run after a pin change, checked by CI's freshness step (the
  icons used to be `vendor.sh <checkout>`'s job alone, so `--pin` left them
  stale).
- The `ffi-hand.txt` check now requires a real `ffi::…` call in the
  hand-written layer (a name in a comment or a test used to pass), and the
  three `_ex`-shaped wrappers — `kv_editor`, `query_builder`,
  `curve_editor` — count as their `_ex` form. The generator's summary also
  counts only methods it actually emitted (it used to report 255 where the
  file holds 227 plus `Ui::cstr`).
- `vendor.sh --pin` rewrote `UPSTREAM.toml` without its `supported` line, so
  `build.rs` then refused the pinned version (`declares support for CUI
  []`). It updates the pin keys in place now, and says when `supported`
  does not list the new version.
- `vendor.sh --fetch` downloaded straight into `cui-sys/c/`, so a digest
  mismatch left unverified files in the tree (which `build.rs` then
  compiled with a warning). It verifies in a staging directory first and
  only then replaces the cache, and names its checksum tool: `sha256sum`,
  falling back to `shasum -a 256` (macOS ships no `sha256sum`).
- The license texts of the embedded fonts and icons (Inter and Geist: SIL
  OFL 1.1; Lucide: ISC) ship in the package as `licenses/`, copied from the
  pinned release's `assets/fonts/` by `vendor.sh --pin`.
- **`build.rs` no longer touches the network.** With `cui-sys/c/` missing
  (or emptied) it used to download the pinned release — against its own
  docs ("no network access") and crates.io's guideline that build scripts
  stay offline. It fails with instructions now;
  `CUI_SYS_ALLOW_FETCH=1` opts back into the download (digest-checked as
  before). The published package always carries `cui-sys/c/`, so only a
  git checkout that emptied the directory needs it.

## 0.1.3+cui1.4.0

Fixed:

- **`cui_log_get` was declared as `cui_log_get_raw`** — a symbol the C
  library does not export, so downstream `cui::log_get` failed to link.
- **A link test now covers every extern declaration**
  (`tests/link.rs`, generated): each of the 500 symbols is materialized as a
  typed function pointer in the test binary, so a declaration naming
  something the vendored CUI does not export fails `cargo test -p cui-sys`
  instead of a user's build.
- **The layout probe and tests cover every struct size and field offset**
  (*not* enum values or function signatures: the next release found 25 wrong
  declarations (24 changed, 1 removed) that this did not see, and adds those checks).
  The probe used to print its
  generated `SZ()` lines after `base_probe` had switched the TOML section to
  `[enum]`, so 233 struct sizes landed in the enum table and were never
  checked (the tests also spot-checked only 69 sizes / 16 offsets by hand).
  `gen_probe.c` now emits proper `[size]`/`[offset]` sections, and
  `tests/layout.rs` (generated) checks **every field offset of every FFI
  struct** — 302 sizes and 1716 offsets — against the C compiler's answers.
  That caught three real bugs, fixed with it:
  - `cui_chart_opts` and `cui_progress_opts` carried a `dither` field the
    C struct does not have (silently ignored by C, wrong `size_of`);
  - `cui_tree_table_opts` was missing the `label` callback field, so its
    `user` field sat at C's `label` offset — a passed function pointer
    would have been called as data;
  - `cui_platform_iface` and `cui_renderer_iface` were missing all their
    callback fields (function-pointer fields now map to
    `Option<unsafe extern "C" fn(..)>` instead of being dropped).
- **Packaging**: `c/keep.c` and `c/keep.h` — byte-identical duplicates of
  the amalgamation left over from an earlier fetching scheme — are gone;
  the packaged crate halves from 7.5 MiB to 3.8 MiB.
- `cui-rs` now requires `cui-sys = "0.1.3"` (the 0.1.0 requirement could
  have combined with the pre-0.1.2 wrong `cui_file_entry` layout).

## 0.1.2+cui1.4.0

- macOS window-layer build fixed: the amalgamation is compiled as
  Objective-C with `_DARWIN_C_SOURCE` (the amalgamation defines
  `_POSIX_C_SOURCE` mid-file, hiding the BSD types `netinet/ip.h` needs on
  the Cocoa → PrintCore → CUPS include path).

## 0.1.1+cui1.4.0

- Generated FFI extended to the complete release API (500 `CUI_API`
  functions).

## 0.1.0+cui1.4.0

- First release: digest-checked vendored sources (offline, crates.io-
  compatible), the `links = "cui"` guarantee, capability cfgs and the
  per-version ABI probe plumbing.
