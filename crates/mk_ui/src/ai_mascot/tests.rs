use std::cell::Cell;
use std::rc::Rc;

use gpui::{Context, IntoElement, Render, TestAppContext, Window, div, px};
use mk_theme::Theme;

use crate::motion::testing::{
    FrameProbe, assert_idle, freeze_clock, reduced_motion_override, render_frame,
};
use crate::testing::{click_id, open_window, press};

use super::*;

struct Host {
    theme: Theme,
    state: AiMascotState,
    character: AiMascotCharacter,
    level: f32,
    animate: bool,
    interactive: bool,
    pokes: Rc<Cell<u32>>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            theme: Theme::dark(),
            state: AiMascotState::Idle,
            character: AiMascotCharacter::Jelly,
            level: 0.0,
            animate: false,
            interactive: false,
            pokes: Rc::new(Cell::new(0)),
        }
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let pokes = self.pokes.clone();
        div().w(px(240.0)).h(px(240.0)).child(
            AiMascot::new("mascot", &self.theme)
                .state(self.state)
                .character(self.character)
                .level(self.level)
                .animate(self.animate)
                .interactive(self.interactive)
                .on_poke(move |_, _| pokes.set(pokes.get() + 1)),
        )
    }
}

fn host(interactive: bool, animate: bool) -> Host {
    Host {
        interactive,
        animate,
        ..Host::default()
    }
}

#[gpui::test]
fn animate_false_is_a_still_pose_and_asks_for_nothing(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let _r = reduced_motion_override(false);
    let (_view, vcx) = open_window(cx, |_, _| host(false, false));
    assert_idle(vcx);
}

#[gpui::test]
fn reduced_motion_asks_for_nothing_even_with_animate(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let _r = reduced_motion_override(true);
    let (_view, vcx) = open_window(cx, |_, _| host(false, true));
    assert_idle(vcx);
}

#[gpui::test]
fn a_living_mascot_asks_for_frames(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let _r = reduced_motion_override(false);
    let (_view, vcx) = open_window(cx, |_, _| host(false, true));
    let probe = FrameProbe::start();
    render_frame(vcx);
    assert!(
        probe.requested() > 0,
        "a breathing mascot must keep asking for frames"
    );
}

#[gpui::test]
fn every_state_renders_from_any_other_without_moving_the_window(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let _r = reduced_motion_override(false);
    let (view, vcx) = open_window(cx, |_, _| host(false, false));
    assert_idle(vcx);
    for character in AiMascotCharacter::ALL {
        for state in AiMascotState::ALL {
            view.update(vcx, |h, cx| {
                h.character = character;
                h.state = state;
                cx.notify();
            });
            vcx.run_until_parked();
            assert_idle(vcx);
        }
    }
}

#[gpui::test]
fn changing_level_does_not_ask_for_frames_when_still(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let _r = reduced_motion_override(false);
    let (view, vcx) = open_window(cx, |_, _| host(false, false));
    assert_idle(vcx);
    let probe = FrameProbe::start();
    view.update(vcx, |h, cx| {
        h.level = 1.0;
        h.state = AiMascotState::Listening;
        cx.notify();
    });
    vcx.run_until_parked();
    probe.assert_none("a still mascot fed a new level");
    assert_idle(vcx);
}

#[gpui::test]
fn interactive_pokes_on_click_enter_and_space(cx: &mut TestAppContext) {
    let _clock = freeze_clock();
    let _r = reduced_motion_override(false);
    let pokes = Rc::new(Cell::new(0));
    let (view, vcx) = open_window(cx, |_, _| Host {
        pokes: pokes.clone(),
        ..host(true, false)
    });
    assert_idle(vcx);
    click_id(vcx, "mascot");
    assert_eq!(pokes.get(), 1);
    press(vcx, "tab enter");
    assert_eq!(pokes.get(), 2);
    press(vcx, "space");
    assert_eq!(pokes.get(), 3);
    // A non-interactive mascot ignores all of them.
    view.update(vcx, |h, cx| {
        h.interactive = false;
        cx.notify();
    });
    vcx.run_until_parked();
    click_id(vcx, "mascot");
    press(vcx, "enter space");
    assert_eq!(pokes.get(), 3);
    assert_idle(vcx);
}
