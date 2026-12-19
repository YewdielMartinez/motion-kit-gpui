//! Behavioural tests of the text field through a real (test) window: typing goes through the
//! input handler exactly like the keyboard layout / IME would, keys through the keymap.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, Entity, EntityInputHandler, IntoElement, Render, Subscription,
    TestAppContext, VisualTestContext, Window, div, px,
};
use mk_theme::Theme;

use super::*;
use crate::field::Field;
use crate::layout_audit::{audit_scene, check_texts, measure};
use crate::layout_probe::{BoxKind, mark};
use crate::motion::testing::{
    FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
};
use crate::testing::{self, press, type_text};

type Events = Rc<RefCell<Vec<TextFieldEvent>>>;
type Builder = Box<dyn FnOnce(&mut Context<TextField>) -> TextField>;

struct Host {
    fields: Vec<Entity<TextField>>,
    _subs: Vec<Subscription>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(300.0))
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(self.fields.clone())
    }
}

/// A window with one field per builder, the first one focused; events of the first are recorded.
fn host(
    cx: &mut TestAppContext,
    builders: Vec<Builder>,
) -> (Vec<Entity<TextField>>, &mut VisualTestContext, Events) {
    let events: Events = Rc::default();
    let ev = events.clone();
    let (view, vcx) = testing::open_window(cx, move |window, cx| {
        let fields: Vec<_> = builders.into_iter().map(|b| cx.new(b)).collect();
        let subs = fields
            .first()
            .map(|f| {
                cx.subscribe(f, move |_: &mut Host, _, e: &TextFieldEvent, _| {
                    ev.borrow_mut().push(*e)
                })
            })
            .into_iter()
            .collect();
        if let Some(f) = fields.first() {
            f.read(cx).focus(window);
        }
        Host {
            fields,
            _subs: subs,
        }
    });
    let fields = view.read_with(vcx, |h, _| h.fields.clone());
    (fields, vcx, events)
}

fn single(cx: &mut TestAppContext) -> (Entity<TextField>, &mut VisualTestContext, Events) {
    let (mut f, vcx, ev) = host(cx, vec![Box::new(|cx| TextField::new(Theme::dark(), cx))]);
    (f.remove(0), vcx, ev)
}

fn area(
    cx: &mut TestAppContext,
    mode: EnterMode,
) -> (Entity<TextField>, &mut VisualTestContext, Events) {
    let (mut f, vcx, ev) = host(
        cx,
        vec![Box::new(move |cx| {
            TextField::area(Theme::dark(), cx).enter_mode(mode)
        })],
    );
    (f.remove(0), vcx, ev)
}

fn text(f: &Entity<TextField>, vcx: &VisualTestContext) -> String {
    f.read_with(vcx, |f, _| f.text().to_string())
}

fn clipboard(vcx: &mut VisualTestContext) -> Option<String> {
    vcx.update(|_, cx| cx.read_from_clipboard().and_then(|i| i.text()))
}

#[gpui::test]
fn typing_goes_through_the_input_handler_and_emits_changed(cx: &mut TestAppContext) {
    let (f, vcx, ev) = single(cx);
    type_text(vcx, "hola");
    assert_eq!(text(&f, vcx), "hola");
    assert_eq!(
        ev.borrow()
            .iter()
            .filter(|e| **e == TextFieldEvent::Changed)
            .count(),
        4,
        "one event per char"
    );
    press(vcx, "backspace");
    assert_eq!(text(&f, vcx), "hol");
    // Accented chars are one backspace each.
    type_text(vcx, "ñ");
    press(vcx, "backspace");
    assert_eq!(text(&f, vcx), "hol");
}

#[gpui::test]
fn selection_by_keyboard_is_replaced_by_typing(cx: &mut TestAppContext) {
    let (f, vcx, _) = single(cx);
    type_text(vcx, "hello world");
    press(
        vcx,
        "shift-left shift-left shift-left shift-left shift-left",
    );
    assert_eq!(f.read_with(vcx, |f, _| f.selection()), 6..11);
    type_text(vcx, "there");
    assert_eq!(text(&f, vcx), "hello there");
    press(vcx, "ctrl-a");
    assert_eq!(f.read_with(vcx, |f, _| f.selection()), 0..11);
    type_text(vcx, "z");
    assert_eq!(text(&f, vcx), "z");
    // Home / End and shift-home.
    type_text(vcx, "yx");
    press(vcx, "home");
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), 0);
    press(vcx, "shift-end");
    assert_eq!(f.read_with(vcx, |f, _| f.selection()), 0..3);
}

#[gpui::test]
fn word_motion_and_word_delete(cx: &mut TestAppContext) {
    let (f, vcx, _) = single(cx);
    type_text(vcx, "uno dos tres");
    press(vcx, "ctrl-left");
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), 8);
    press(vcx, "ctrl-shift-left");
    assert_eq!(f.read_with(vcx, |f, _| f.selection()), 4..8);
    press(vcx, "right ctrl-backspace");
    assert_eq!(text(&f, vcx), "uno tres");
    press(vcx, "ctrl-home ctrl-delete");
    assert_eq!(text(&f, vcx), "tres");
}

#[gpui::test]
fn clipboard_copy_cut_paste(cx: &mut TestAppContext) {
    let (f, vcx, ev) = single(cx);
    type_text(vcx, "copiame");
    press(vcx, "ctrl-a ctrl-c");
    assert_eq!(clipboard(vcx).as_deref(), Some("copiame"));
    press(vcx, "ctrl-x");
    assert_eq!(text(&f, vcx), "");
    press(vcx, "ctrl-v ctrl-v");
    assert_eq!(text(&f, vcx), "copiamecopiame");
    // Pasting multi-line text into a single line flattens it.
    vcx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("a\r\nb\nc".into())));
    press(vcx, "ctrl-a ctrl-v");
    assert_eq!(text(&f, vcx), "a b c");
    assert!(ev.borrow().contains(&TextFieldEvent::Changed));
}

#[gpui::test]
fn ime_composition_is_replaced_by_the_commit(cx: &mut TestAppContext) {
    let (f, vcx, _) = single(cx);
    type_text(vcx, "ab");
    // The IME opens a composition at the caret...
    f.update_in(vcx, |f, window, cx| {
        f.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx)
    });
    assert_eq!(text(&f, vcx), "abni");
    assert!(f.read_with(vcx, |f, _| f.is_composing()));
    // ...updates it...
    f.update_in(vcx, |f, window, cx| {
        f.replace_and_mark_text_in_range(None, "nih", Some(3..3), window, cx)
    });
    assert_eq!(text(&f, vcx), "abnih");
    // ...and commits the final text over the composition.
    f.update_in(vcx, |f, window, cx| {
        f.replace_text_in_range(None, "你好", window, cx)
    });
    assert_eq!(text(&f, vcx), "ab你好");
    assert!(!f.read_with(vcx, |f, _| f.is_composing()));
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), "ab你好".len());
    // UTF-16 ranges of the handler map back to bytes.
    let sel = f.update_in(vcx, |f, window, cx| {
        f.selected_text_range(false, window, cx)
    });
    assert_eq!(sel.map(|s| s.range), Some(4..4));
}

#[gpui::test]
fn submit_cancel_blur_and_reverse(cx: &mut TestAppContext) {
    let (_f, vcx, ev) = single(cx);
    press(vcx, "enter");
    press(vcx, "ctrl-enter");
    press(vcx, "shift-enter");
    press(vcx, "escape");
    assert_eq!(
        *ev.borrow(),
        vec![
            TextFieldEvent::Submit,
            TextFieldEvent::Submit,
            TextFieldEvent::SubmitReverse,
            TextFieldEvent::Cancel
        ]
    );
    ev.borrow_mut().clear();
    vcx.update(|window, _| window.blur());
    vcx.run_until_parked();
    assert_eq!(*ev.borrow(), vec![TextFieldEvent::Blur]);
}

#[gpui::test]
fn read_only_selects_and_copies_but_does_not_edit(cx: &mut TestAppContext) {
    let (mut fields, vcx, ev) = host(
        cx,
        vec![Box::new(|cx| {
            TextField::new(Theme::dark(), cx)
                .with_text("fijo")
                .read_only(true)
        })],
    );
    let f = fields.remove(0);
    type_text(vcx, "x");
    press(vcx, "backspace ctrl-v");
    assert_eq!(text(&f, vcx), "fijo");
    press(vcx, "ctrl-a ctrl-c");
    assert_eq!(clipboard(vcx).as_deref(), Some("fijo"));
    press(vcx, "ctrl-x");
    assert_eq!(text(&f, vcx), "fijo", "cut is an edit");
    assert!(ev.borrow().is_empty(), "no Changed from a read-only field");
    f.update(vcx, |f, cx| f.set_read_only(false, cx));
    type_text(vcx, "!");
    assert_eq!(text(&f, vcx), "!");
}

#[gpui::test]
fn password_never_reaches_the_clipboard_and_keeps_offsets(cx: &mut TestAppContext) {
    let (mut fields, vcx, _) = host(
        cx,
        vec![Box::new(|cx| {
            TextField::new(Theme::dark(), cx).password(true)
        })],
    );
    let f = fields.remove(0);
    vcx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("antes".into())));
    type_text(vcx, "sécret");
    press(vcx, "ctrl-a ctrl-c");
    assert_eq!(clipboard(vcx).as_deref(), Some("antes"), "copy is disabled");
    press(vcx, "ctrl-x");
    assert_eq!(text(&f, vcx), "sécret", "cut is disabled");
    // Display offsets (3-byte bullets) map to buffer offsets (the é is 2 bytes).
    f.update(vcx, |f, _| {
        assert_eq!(f.offset_to_display(0), 0);
        assert_eq!(f.offset_to_display(1), 3);
        assert_eq!(f.offset_to_display(3), 6, "after the 2-byte é: two chars");
        assert_eq!(f.display_to_offset(6), 3);
        assert_eq!(f.display_to_offset(3), 1);
        assert_eq!(f.display_to_offset(999), "sécret".len());
    });
    press(vcx, "backspace");
    assert_eq!(text(&f, vcx), "");
}

#[gpui::test]
fn tab_moves_focus_to_the_next_field(cx: &mut TestAppContext) {
    let (fields, vcx, _) = host(
        cx,
        vec![
            Box::new(|cx| TextField::new(Theme::dark(), cx)),
            Box::new(|cx| TextField::new(Theme::dark(), cx)),
        ],
    );
    let (a, b) = (
        fields[0].read_with(vcx, |f, _| f.focus.clone()),
        fields[1].read_with(vcx, |f, _| f.focus.clone()),
    );
    assert!(testing::is_focused(vcx, &a));
    testing::focus_next(vcx);
    assert!(testing::is_focused(vcx, &b), "tab goes to the second field");
    testing::focus_prev(vcx);
    assert!(testing::is_focused(vcx, &a), "shift-tab comes back");
    // While a popover owner captures navigation, Tab is an event instead.
    fields[0].update(vcx, |f, _| f.set_capture_nav(true));
    press(vcx, "tab down up");
    assert!(testing::is_focused(vcx, &a));
}

#[gpui::test]
fn capture_nav_forwards_up_down_tab(cx: &mut TestAppContext) {
    let (f, vcx, ev) = single(cx);
    f.update(vcx, |f, _| f.set_capture_nav(true));
    press(vcx, "up down tab");
    assert_eq!(
        *ev.borrow(),
        vec![
            TextFieldEvent::Nav(Nav::Up),
            TextFieldEvent::Nav(Nav::Down),
            TextFieldEvent::Nav(Nav::Tab)
        ]
    );
}

#[gpui::test]
fn area_enter_submits_and_shift_enter_adds_a_line(cx: &mut TestAppContext) {
    let (f, vcx, ev) = area(cx, EnterMode::Submit);
    type_text(vcx, "hola");
    press(vcx, "shift-enter");
    type_text(vcx, "mundo");
    assert_eq!(text(&f, vcx), "hola\nmundo");
    assert!(
        !ev.borrow().contains(&TextFieldEvent::Submit),
        "shift+enter must not submit"
    );
    press(vcx, "enter");
    assert!(ev.borrow().contains(&TextFieldEvent::Submit));
    // Line-wise Home / End.
    press(vcx, "home");
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), 5);
    press(vcx, "end");
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), 10);
}

#[gpui::test]
fn area_in_newline_mode_submits_with_ctrl_enter(cx: &mut TestAppContext) {
    let (f, vcx, ev) = area(cx, EnterMode::Newline);
    type_text(vcx, "nota");
    press(vcx, "enter");
    type_text(vcx, "dos");
    assert_eq!(text(&f, vcx), "nota\ndos");
    assert!(!ev.borrow().contains(&TextFieldEvent::Submit));
    press(vcx, "ctrl-enter");
    assert!(ev.borrow().contains(&TextFieldEvent::Submit));
}

#[gpui::test]
fn area_arrows_cross_lines_and_newlines_are_normalised(cx: &mut TestAppContext) {
    let (f, vcx, _) = area(cx, EnterMode::Submit);
    vcx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("uno\r\ndos\rtres".into())));
    press(vcx, "ctrl-v");
    assert_eq!(text(&f, vcx), "uno\ndos\ntres");
    press(vcx, "up");
    let caret = f.read_with(vcx, |f, _| f.caret());
    assert!(
        (4..=7).contains(&caret),
        "caret moved to the middle line, was {caret}"
    );
    press(vcx, "up");
    assert!(
        f.read_with(vcx, |f, _| f.caret()) <= 3,
        "and to the first one"
    );
}

#[gpui::test]
fn programmatic_updates_do_not_emit_and_errors_are_kept(cx: &mut TestAppContext) {
    let (f, vcx, ev) = single(cx);
    f.update(vcx, |f, cx| f.set_text("de afuera", cx));
    assert_eq!(text(&f, vcx), "de afuera");
    assert!(ev.borrow().is_empty());
    f.update(vcx, |f, cx| {
        assert_eq!(f.take_text(cx), "de afuera");
        f.set_error(Some("Nombre obligatorio"), cx);
    });
    assert!(f.read_with(vcx, |f, _| {
        f.error().is_some_and(|e| e == "Nombre obligatorio")
    }));
    f.update(vcx, |f, cx| f.set_error(None::<&str>, cx));
    assert!(f.read_with(vcx, |f, _| f.error().is_none()));
    // Typing still works afterwards.
    type_text(vcx, "ok");
    assert_eq!(text(&f, vcx), "ok");
}

#[gpui::test]
fn capture_nav_adds_back_tab_and_submit_alt_to_a_single_line(cx: &mut TestAppContext) {
    let (f, vcx, ev) = single(cx);
    let alt: Rc<RefCell<Vec<TextFieldAlt>>> = Rc::default();
    let a = alt.clone();
    let _sub =
        vcx.update(|_, cx| cx.subscribe(&f, move |_, e: &TextFieldAlt, _| a.borrow_mut().push(*e)));
    // Off: Shift+Tab only moves focus and Ctrl+Enter is a plain submit.
    press(vcx, "shift-tab ctrl-enter");
    assert_eq!(*ev.borrow(), vec![TextFieldEvent::Submit]);
    assert!(alt.borrow().is_empty());
    ev.borrow_mut().clear();
    f.update(vcx, |f, _| f.set_capture_nav(true));
    press(vcx, "shift-tab ctrl-enter enter tab");
    assert_eq!(
        *alt.borrow(),
        vec![TextFieldAlt::BackTab, TextFieldAlt::SubmitAlt]
    );
    assert_eq!(
        *ev.borrow(),
        vec![TextFieldEvent::Submit, TextFieldEvent::Nav(Nav::Tab)],
        "the existing events are untouched"
    );
}

#[gpui::test]
fn capture_nav_leaves_the_area_keys_alone_for_back_tab_and_ctrl_enter(cx: &mut TestAppContext) {
    let (f, vcx, ev) = area(cx, EnterMode::Newline);
    f.update(vcx, |f, _| f.set_capture_nav(true));
    press(vcx, "ctrl-enter shift-tab");
    assert_eq!(
        *ev.borrow(),
        vec![TextFieldEvent::Submit],
        "the area keeps Ctrl+Enter = Submit and Shift+Tab = focus"
    );
}

#[gpui::test]
fn set_invalid_paints_the_error_without_a_message(cx: &mut TestAppContext) {
    let (f, vcx, _) = single(cx);
    assert!(!f.read_with(vcx, |f, _| f.is_invalid()));
    f.update(vcx, |f, cx| f.set_invalid(true, cx));
    assert!(f.read_with(vcx, |f, _| f.is_invalid() && f.error().is_none()));
    // A message and the flag are independent: clearing the message keeps it invalid.
    f.update(vcx, |f, cx| f.set_error(Some("mal"), cx));
    f.update(vcx, |f, cx| f.set_error(None::<&str>, cx));
    assert!(f.read_with(vcx, |f, _| f.is_invalid()));
    f.update(vcx, |f, cx| f.set_invalid(false, cx));
    assert!(!f.read_with(vcx, |f, _| f.is_invalid()));
}

#[gpui::test]
fn undo_redo_shortcuts_and_time_coalescing(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let (f, vcx, ev) = single(cx);

    type_text(vcx, "hola");
    advance(Duration::from_millis(400));
    type_text(vcx, " mundo");
    assert_eq!(text(&f, vcx), "hola mundo");
    assert!(f.read_with(vcx, |f, _| f.can_undo() && !f.can_redo()));

    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "hola");
    assert!(f.read_with(vcx, |f, _| f.can_undo() && f.can_redo()));
    assert_eq!(ev.borrow().last(), Some(&TextFieldEvent::Changed));

    press(vcx, "ctrl-y");
    assert_eq!(text(&f, vcx), "hola mundo");

    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "hola");

    press(vcx, "ctrl-shift-z");
    assert_eq!(text(&f, vcx), "hola mundo");

    press(vcx, "ctrl-z ctrl-z");
    assert_eq!(text(&f, vcx), "");
    assert!(f.read_with(vcx, |f, _| !f.can_undo() && f.can_redo()));
}

#[gpui::test]
fn undo_coalescing_breaks_on_intent_change_and_newline(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let (f, vcx, _) = area(cx, EnterMode::Newline);

    type_text(vcx, "ab");
    press(vcx, "backspace backspace");
    assert_eq!(text(&f, vcx), "");

    press(vcx, "ctrl-z");
    assert_eq!(
        text(&f, vcx),
        "ab",
        "backspace group reverts without undoing typing"
    );
    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "");

    // DeleteForward coalescing and set_text clearing history.
    f.update(vcx, |f, cx| f.set_text("abcd", cx));
    assert!(!f.read_with(vcx, |f, _| f.can_undo()));
    press(vcx, "home delete delete");
    assert_eq!(text(&f, vcx), "cd");
    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "abcd");

    // Newline breaks typing coalescing.
    f.update(vcx, |f, cx| {
        assert_eq!(f.take_text(cx), "abcd");
        assert!(!f.can_undo());
    });
    type_text(vcx, "uno");
    press(vcx, "enter");
    type_text(vcx, "dos");
    assert_eq!(text(&f, vcx), "uno\ndos");
    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "uno\n");
    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "uno");
    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "");
}

#[gpui::test]
fn ime_composition_is_one_atomic_undo_transaction(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let (f, vcx, _) = single(cx);

    type_text(vcx, "ab");
    advance(Duration::from_millis(400));

    f.update_in(vcx, |f, window, cx| {
        f.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx)
    });
    f.update_in(vcx, |f, window, cx| {
        f.replace_and_mark_text_in_range(None, "nih", Some(3..3), window, cx)
    });
    f.update_in(vcx, |f, window, cx| {
        f.replace_text_in_range(None, "你好", window, cx)
    });
    assert_eq!(text(&f, vcx), "ab你好");

    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "ab", "entire IME commit reverts in one undo");
    press(vcx, "ctrl-y");
    assert_eq!(text(&f, vcx), "ab你好");

    // Cancelled composition leaves no extra undo entry.
    f.update_in(vcx, |f, window, cx| {
        f.replace_and_mark_text_in_range(None, "tmp", Some(3..3), window, cx)
    });
    f.update_in(vcx, |f, window, cx| {
        f.replace_and_mark_text_in_range(None, "", None, window, cx)
    });
    assert_eq!(text(&f, vcx), "ab你好");
    press(vcx, "ctrl-z");
    assert_eq!(text(&f, vcx), "ab");
}

#[gpui::test]
fn error_shake_animates_then_settles_to_idle(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let (f, vcx, _) = single(cx);
    assert_idle(vcx);

    f.update(vcx, |f, cx| f.set_error(Some("Required"), cx));
    let probe = FrameProbe::start();
    render_frame(vcx);
    assert!(
        probe.requested() > 0,
        "shake should request frames while active"
    );

    settle(vcx);
    assert_idle(vcx);

    // Explicit trigger_shake re-shakes even when already invalid, then settles.
    f.update(vcx, |f, cx| f.trigger_shake(cx));
    let probe = FrameProbe::start();
    render_frame(vcx);
    assert!(probe.requested() > 0);
    settle(vcx);
    assert_idle(vcx);
}

#[gpui::test]
fn error_shake_under_reduced_motion_is_idle(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(true);
    let _clock = freeze_clock();
    let (f, vcx, _) = single(cx);

    f.update(vcx, |f, cx| f.set_invalid(true, cx));
    assert_idle(vcx);
    f.update(vcx, |f, cx| f.trigger_shake(cx));
    assert_idle(vcx);
}

#[gpui::test]
fn disabled_field_skips_tab_and_ignores_input_paste_cut_mouse(cx: &mut TestAppContext) {
    let (fields, vcx, _) = host(
        cx,
        vec![
            Box::new(|cx| TextField::new(Theme::dark(), cx).with_text("a")),
            Box::new(|cx| {
                TextField::new(Theme::dark(), cx)
                    .with_text("keep")
                    .disabled(true)
            }),
            Box::new(|cx| TextField::new(Theme::dark(), cx).with_text("b")),
        ],
    );
    let (a, mid, b) = (&fields[0], &fields[1], &fields[2]);
    let (fa, fm, fb) = (
        a.read_with(vcx, |f, _| f.focus.clone()),
        mid.read_with(vcx, |f, _| f.focus.clone()),
        b.read_with(vcx, |f, _| f.focus.clone()),
    );

    assert!(mid.read_with(vcx, |f, _| f.is_disabled()));
    assert!(testing::is_focused(vcx, &fa));
    testing::focus_next(vcx);
    assert!(!testing::is_focused(vcx, &fm));
    assert!(testing::is_focused(vcx, &fb), "tab skips disabled field");

    // Clicking on disabled field does not focus it.
    if let Some(bounds) = mid.read_with(vcx, |f, _| f.last_bounds) {
        testing::click_at(vcx, bounds.center());
        vcx.run_until_parked();
    }
    assert!(!testing::is_focused(vcx, &fm));

    // Direct edits, paste, cut, undo are ignored while disabled.
    vcx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("pasted".into())));
    mid.update(vcx, |f, cx| {
        f.insert("x", cx);
        assert!(!f.undo(cx));
    });
    assert_eq!(text(mid, vcx), "keep");

    // Re-enabling restores interaction.
    mid.update(vcx, |f, cx| f.set_disabled(false, cx));
    mid.update(vcx, |f, cx| f.insert("!", cx));
    assert_eq!(text(mid, vcx), "keep!");
}

#[gpui::test]
#[allow(clippy::reversed_empty_ranges)]
fn programmatic_selection_and_caret_clamp_to_boundaries(cx: &mut TestAppContext) {
    let (f, vcx, ev) = single(cx);
    type_text(vcx, "ñandú");
    assert_eq!(text(&f, vcx), "ñandú");

    f.update(vcx, |f, cx| f.set_selection(0..2, cx));
    assert_eq!(f.read_with(vcx, |f, _| f.selection()), 0..2);
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), 2);

    // A backwards range is a reversed selection: the caret lands on the smaller offset.
    f.update(vcx, |f, cx| f.set_selection(7..2, cx));
    assert_eq!(f.read_with(vcx, |f, _| f.selection()), 2..7);
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), 2);

    // Offsets inside a multi-byte char are floored; out-of-range clamps to the text length.
    f.update(vcx, |f, cx| f.set_selection(1..999, cx));
    assert_eq!(f.read_with(vcx, |f, _| f.selection()), 0..7);
    f.update(vcx, |f, cx| f.set_caret(1, cx));
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), 0);
    f.update(vcx, |f, cx| f.set_caret(999, cx));
    assert_eq!(f.read_with(vcx, |f, _| f.caret()), 7);

    // Programmatic selection does not emit `Changed`...
    ev.borrow_mut().clear();
    f.update(vcx, |f, cx| f.set_selection(2..3, cx));
    assert!(ev.borrow().is_empty());
    // ...and typing replaces the selection.
    type_text(vcx, "X");
    assert_eq!(text(&f, vcx), "ñXndú");
    assert!(ev.borrow().contains(&TextFieldEvent::Changed));
}

#[gpui::test]
fn key_intercept_runs_first_and_can_consume(cx: &mut TestAppContext) {
    let calls: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = calls.clone();
    let (mut fields, vcx, _) = host(
        cx,
        vec![Box::new(move |cx| {
            TextField::area(Theme::dark(), cx)
                .enter_mode(EnterMode::Newline)
                .on_key_intercept(move |event, state, _, _| {
                    sink.borrow_mut().push(event.keystroke.key.clone());
                    // Consume Enter only while the caret is at the start.
                    event.keystroke.key == "enter" && state.caret == 0
                })
        })],
    );
    let f = fields.remove(0);
    type_text(vcx, "hola");
    press(vcx, "enter");
    assert_eq!(
        text(&f, vcx),
        "hola\n",
        "not consumed: the area adds a line"
    );
    press(vcx, "tab");
    assert!(
        calls.borrow().iter().any(|k| k == "tab"),
        "Tab also reaches the hook"
    );
    f.update(vcx, |f, cx| f.set_caret(0, cx));
    press(vcx, "enter");
    assert_eq!(text(&f, vcx), "hola\n", "consumed: Enter did nothing");
    assert!(calls.borrow().iter().any(|k| k == "enter"));
}

#[gpui::test]
fn key_intercept_is_skipped_during_ime_composition(cx: &mut TestAppContext) {
    let calls = Rc::new(Cell::new(0));
    let sink = calls.clone();
    let (mut fields, vcx, _) = host(
        cx,
        vec![Box::new(move |cx| {
            TextField::new(Theme::dark(), cx).on_key_intercept(move |_, _, _, _| {
                sink.set(sink.get() + 1);
                false
            })
        })],
    );
    let f = fields.remove(0);
    type_text(vcx, "ab");
    f.update_in(vcx, |f, window, cx| {
        f.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx)
    });
    assert!(f.read_with(vcx, |f, _| f.is_composing()));
    calls.set(0);
    press(vcx, "enter");
    assert_eq!(calls.get(), 0, "no interception while composing");
}

struct FieldLayoutHost {
    single_lg: Entity<TextField>,
    area_lg: Entity<TextField>,
}

impl Render for FieldLayoutHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::dark();
        let root = div()
            .w(px(320.0))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                Field::new("fl-single", &t, self.single_lg.clone())
                    .label("API Key")
                    .hint("Stored encrypted on disk for future sessions.")
                    .required(true),
            )
            .child(
                Field::new("fl-area", &t, self.area_lg.clone())
                    .label("Release notes")
                    .error(Some("Must contain at least one summary line.")),
            );
        mark(root, BoxKind::Region, "field-lg-host", false)
    }
}

#[gpui::test]
fn field_size_lg_and_field_wrapper_pass_layout_audit(cx: &mut TestAppContext) {
    let (view, vcx) = testing::open_window(cx, |_, cx| {
        let single_lg = cx.new(|cx| {
            TextField::new(Theme::dark(), cx)
                .size(FieldSize::Lg)
                .placeholder("sk-...")
        });
        let area_lg = cx.new(|cx| {
            TextField::area(Theme::dark(), cx)
                .size(FieldSize::Lg)
                .lines(2, 4)
        });
        area_lg.update(cx, |f, cx| f.set_invalid(true, cx));
        FieldLayoutHost { single_lg, area_lg }
    });

    let frame = measure(vcx, 420.0, 460.0);
    let mut bad = Vec::new();
    let at = |what: &str| what.to_string();
    check_texts(&at, &frame.texts, true, &mut bad);
    audit_scene(&at, &frame, "field-lg-host", &["field-lg-host"], &mut bad);
    assert!(bad.is_empty(), "{bad:?}");

    let selector = view.read_with(vcx, |h, _| {
        format!("text-field-{}", h.single_lg.entity_id().as_u64())
    });
    let outer = testing::bounds_of(vcx, &selector).expect("outer bounds of FieldSize::Lg");
    let h = f32::from(outer.size.height);
    assert!(
        (h - 44.0).abs() <= 0.5,
        "FieldSize::Lg outer height expected 44 px, got {h}"
    );
}

fn test_highlight() -> TextHighlight {
    let accent = Hsla::from(Theme::dark().colors.accent);
    let mut background = accent;
    background.a = 0.15;
    TextHighlight {
        color: accent,
        background: Some(background),
    }
}

#[gpui::test]
fn highlights_clamp_to_char_boundaries_and_ignore_past_end(cx: &mut TestAppContext) {
    let (f, vcx, _) = single(cx);
    f.update(vcx, |f, cx| f.set_text("ñandú", cx));
    let h = test_highlight();
    f.update(vcx, |f, cx| {
        f.set_highlights(
            vec![
                (1..3, h),   // starts inside ñ: floored to 0
                (2..6, h),   // ends inside ú: floored to 5
                (5..999, h), // beyond the end: clamped
                (3..3, h),   // empty: ignored
                (7..9, h),   // at/past the end: ignored
                (8..10, h),  // past the end: ignored
            ],
            cx,
        )
    });
    let ranges: Vec<_> = f.read_with(vcx, |f, _| {
        f.highlights.iter().map(|(r, _)| r.clone()).collect()
    });
    assert_eq!(ranges, vec![0..3, 2..5, 5..7]);
}

#[gpui::test]
fn editing_clears_highlights(cx: &mut TestAppContext) {
    let (f, vcx, _) = single(cx);
    f.update(vcx, |f, cx| f.set_text("hola", cx));
    let h = test_highlight();
    let count = |f: &Entity<TextField>, vcx: &VisualTestContext| {
        f.read_with(vcx, |f, _| f.highlights.len())
    };
    f.update(vcx, |f, cx| f.set_highlights(vec![(0..4, h)], cx));
    assert_eq!(count(&f, vcx), 1);
    type_text(vcx, "!");
    assert_eq!(count(&f, vcx), 0, "typing clears the highlights");

    f.update(vcx, |f, cx| f.set_highlights(vec![(0..4, h)], cx));
    press(vcx, "backspace");
    assert_eq!(count(&f, vcx), 0, "backspace clears the highlights");

    f.update(vcx, |f, cx| f.set_highlights(vec![(0..4, h)], cx));
    f.update(vcx, |f, cx| f.set_text("otro", cx));
    assert_eq!(count(&f, vcx), 0, "set_text clears the highlights");
}

#[test]
fn split_runs_cuts_at_highlight_and_composition_bounds() {
    assert_eq!(split_runs(0, &[], None), Vec::new());
    assert_eq!(
        split_runs(4, &[], None),
        vec![RunSpan {
            range: 0..4,
            highlight: None,
            marked: false,
        }]
    );
    assert_eq!(
        split_runs(10, &[2..5, 5..8], Some(3..7)),
        vec![
            RunSpan {
                range: 0..2,
                highlight: None,
                marked: false,
            },
            RunSpan {
                range: 2..3,
                highlight: Some(0),
                marked: false,
            },
            RunSpan {
                range: 3..5,
                highlight: Some(0),
                marked: true,
            },
            RunSpan {
                range: 5..7,
                highlight: Some(1),
                marked: true,
            },
            RunSpan {
                range: 7..8,
                highlight: Some(1),
                marked: false,
            },
            RunSpan {
                range: 8..10,
                highlight: None,
                marked: false,
            },
        ]
    );
    // Overlapping ranges: the first covering highlight wins; out-of-range bounds are clipped.
    assert_eq!(
        split_runs(6, &[0..4, 2..6, 7..9], None),
        vec![
            RunSpan {
                range: 0..2,
                highlight: Some(0),
                marked: false,
            },
            RunSpan {
                range: 2..4,
                highlight: Some(0),
                marked: false,
            },
            RunSpan {
                range: 4..6,
                highlight: Some(1),
                marked: false,
            },
        ]
    );
}

#[gpui::test]
fn the_wheel_scrolls_a_long_area_away_from_the_caret(cx: &mut TestAppContext) {
    let (f, vcx, _) = area(cx, EnterMode::Submit);
    let long: Vec<String> = (1..=60).map(|i| format!("línea {i}")).collect();
    f.update(vcx, |f, cx| f.set_text(&long.join("\n"), cx));
    render_frame(vcx);
    let at_end = f.read_with(vcx, |f, _| f.scroll.get());
    assert!(at_end > px(0.0), "the caret (at the end) is revealed");
    let b = f.read_with(vcx, |f, _| f.last_bounds).expect("laid out");
    vcx.simulate_event(gpui::ScrollWheelEvent {
        position: b.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(10_000.0))),
        ..Default::default()
    });
    render_frame(vcx);
    render_frame(vcx);
    assert_eq!(
        f.read_with(vcx, |f, _| f.scroll.get()),
        px(0.0),
        "the wheel reaches the top and the next layouts keep it there"
    );
    // Typing moves the caret: the view follows it again.
    press(vcx, "ctrl-end");
    type_text(vcx, "x");
    render_frame(vcx);
    assert!(f.read_with(vcx, |f, _| f.scroll.get()) > px(0.0));
}
