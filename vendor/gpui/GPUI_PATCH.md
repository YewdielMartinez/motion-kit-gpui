motion-kit-gpui fork of gpui 0.2.2 (Apache-2.0, (c) Zed Industries; see LICENSE-APACHE). Patch: ../../patches/gpui-motion-kit.patch
To update: copy the new gpui from ~/.cargo/registry/src/*/gpui-X.Y.Z into vendor/gpui, rm .cargo-ok, then
`patch -p1 < ../../patches/gpui-motion-kit.patch` from inside vendor/gpui (regenerate the patch with `diff -u` against the pristine copy).

Consumers of the kit need this fork too (see the README: `[patch.crates-io] gpui = { git = ... }`). The kit is written against
upstream gpui 0.2.2 APIs; the patch only changes behavior (idle CPU, memory, text measurement) and adds `gpui::text_probe`
(used by `mk_ui::layout_audit`, feature `test-support`).

## What the patch changes

1. Windows vsync thread wake-ups (`wake_frame_clock`, `src/platform/**`, `src/window.rs`): 0 % CPU at rest.
2. `src/elements/text.rs` (`TextLayout`, the engine of `StyledText`, `&str` and `String` elements):
   text that painted at a width other than its box's (one letter per line, descriptions running
   under the controls, no ellipsis).
   * Upstream kept ONE measurement and answered every later query with it when the query had no
     width (`wrap_width.is_none()`). Taffy asks a flex row's text for `Definite(0)`, MaxContent and
     MinContent in a row, so a max-content query got the size shaped for width 0 (a tall, 0 px wide
     column). The same early return made `nowrap + ellipsis` text keep its first unconstrained
     measure forever (never truncated), and `truncate_line` rewrote the shared `runs` on every call.
   * Now: measures are cached by the exact key (wrap width, truncate width); each shaping clones
     the runs; the element keeps what it needs to shape again (`Shaping`).
   * Min-content (CSS): a wrapping text answers `MinContent` with the width of its widest
     unbreakable word (`min_content::widest_word`: the segments are the ones `LineWrapper` can
     break at, i.e. after a space and before a non-word character), so a flex item stays inside
     its row without `min_w_0()` AND a pill, a field's error text or a label squeezed in a row
     never collapses into a column of letters. (An earlier revision answered 0 here: wrong, it
     let taffy shrink such items to nothing.) A word wider than the box is only broken when the
     final width is definite and smaller (the `prepaint` reshape). The widths are cached per
     text + font size + run fonts (thread local, one hash lookup per query, emptied at 4096
     entries); nothing is shaped again while the cache holds. Nowrap text keeps max-content.
   * `TextLayout::prepaint` now takes `window` and `cx`. Taffy may answer the final layout from its
     own cache, so the lines left by the last measure call can belong to another width than the
     final bounds; `ShapeFit::is_stale_for` decides (1 px tolerance for DPI rounding: a box 0.5 px
     narrower than its text does not wrap the last word; widening reflows wrapped text; nowrap text
     without an ellipsis never changes) and the text is shaped again for the final width. The line
     layout cache of gpui makes this free when nothing changed.
   * `gpui::text_probe` (feature `test-support` / tests only): records what each text painted
     (rows, widest row, bounds, line height, whether it wraps, the clip of its ancestors) so layouts
     can be asserted without pixels. `mk_ui::layout_audit` builds the reusable layout probe on it
     (no letter column, no text over a widget, nothing past its region, box as tall as the rows
     painted, no empty gap in a flow).
   * Engine finding (wave 12, not changed here, see the README design notes): taffy measures a flex item's
     height under whatever width it has in that pass (content, min-content, 0 for `flex: 1`) and
     the parent keeps that height; a block that gets its width by stretching or by a percentage
     inside a block parent can end up laid out at its content width. The text measure is right for
     every width it is asked; the layouts avoid the two shapes (explicit widths for the blocks of
     a panel, flex columns instead of block boxes around flex children, no content-sized wrapping
     text as a flex item).
   Tests: `crates/mk_ui/src/text_layout_tests.rs` and the segment rule in `min_content::tests`.
3. Tooltip placement (`src/window.rs` `place_tooltip`, `AnyTooltip::anchor_bounds` in `src/app.rs`,
   `src/elements/div.rs`, `src/elements/text.rs`): upstream put every tooltip at the pointer + 1 px, so the
   cursor covered its first letters and the bubble hid the control it described. A `div` tooltip now
   carries its element's bounds and is centred 6 px below it (above when it does not fit), clamped 4 px
   inside the window. An element taller than 64 px (a row, a card) or wider than 320 px keeps the
   tooltip at the pointer's x, 20 px under the pointer so the cursor stays clear; text-range tooltips
   (`InteractiveText`) have no anchor and use that pointer placement too.
   Tests: `window::tooltip_placement_tests`.

4. Window drag areas on Windows (`src/window.rs`, `on_hit_test_window_control`): the caption hit test
   answered from `mouse_hit_test`, i.e. the last mouse-move position. `WM_NCHITTEST` arrives before that
   move is dispatched, and over an `HTCAPTION` area Windows sends non-client moves only, so a press on a
   `WindowControlArea::Drag` row could be tested against a stale point (no drag, or a click). It now
   hit-tests the live cursor (`PlatformWindow::mouse_position`) against the rendered frame through the
   new public `Window::window_control_area_at(point)`, which apps also use in tests to check their drag areas.

5. Nested deferred draws (`src/window.rs`, `prepaint_deferred_draws`): upstream asserted
   "cannot call defer_draw during deferred drawing", so a `Select`/menu (deferred) opened inside a
   `Dialog` (deferred) aborted the app (release builds use `panic = "abort"`). Deferred draws are now
   prepainted in rounds: what a deferred element defers goes to the next round and paints above it
   (each round sorted by priority; at most 10 levels). Test: `mk_ui` `dialog::tests::a_select_opens_inside_a_dialog`.

`patches/gpui-motion-kit.patch` holds every change (one hunk set per file, `patch -p1`).
It was regenerated with `diff -u` against a pristine gpui 0.2.2 (`~/.cargo/registry/src/*/gpui-0.2.2`)
and checked: applying it to a fresh copy of that `src/` gives a tree identical (`diff -r`) to
`vendor/gpui/src`.
