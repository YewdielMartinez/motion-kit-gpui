//! `SectionHeader`: a compact collapsible header for sections of a sidebar or a list
//! ("Proyectos", "Hilos recientes"): a turning chevron, the title, an optional count and optional
//! trailing actions that appear on hover.
//!
//! It is only the header (28 px). The caller owns `open` and renders the body below it when open
//! (fold it with [`motion::collapse`](crate::motion::collapse) or a
//! [`ReflowList`](crate::motion::ReflowList) if it should animate). [`Disclosure`](crate::Disclosure)
//! is the card-like version with its own animated body.
//!
//! ```ignore
//! SectionHeader::new("sec-projects", &theme, "Proyectos")
//!     .open(self.projects_open)
//!     .count(self.projects.len())
//!     .action(IconButton::new("add-project", &theme, Icon::Plus).passthrough(true))
//!     .on_toggle(cx.listener(|this, next, _, cx| { this.projects_open = *next; cx.notify(); }))
//! ```

use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Transformation, Window, div, prelude::*, px, radians,
};
use mk_icons::{Icon, IconSet, icon_in};
use mk_theme::Theme;

use crate::badge::{Badge, BadgeSize};
use crate::focus;
use crate::motion::{self, Tween};

/// The chevron's quarter turn.
pub const SECTION_CHEVRON_DURATION: Duration = Duration::from_millis(200);
/// Header height, px.
pub const SECTION_HEADER_HEIGHT: f32 = 28.0;
const RADIUS: f32 = 8.0;

type ToggleFn = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;

struct ChevronState {
    turn: Tween<f32>,
    last_open: bool,
}

/// A compact collapsible section header (see the [module docs](self)).
#[derive(IntoElement)]
pub struct SectionHeader {
    id: ElementId,
    theme: Theme,
    title: SharedString,
    open: bool,
    count: Option<usize>,
    actions: Vec<AnyElement>,
    actions_on_hover: bool,
    focusable: bool,
    on_toggle: Option<ToggleFn>,
}

impl SectionHeader {
    /// An open header with `title`.
    pub fn new(id: impl Into<ElementId>, theme: &Theme, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            title: title.into(),
            open: true,
            count: None,
            actions: Vec::new(),
            actions_on_hover: true,
            focusable: true,
            on_toggle: None,
        }
    }

    /// Whether the section is expanded (the chevron points down; closed it points right).
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// A small count badge after the title.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// A trailing action (an `IconButton` with `.passthrough(true)`, a menu trigger...). Several
    /// are laid out in a row at the right.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Trailing actions show only while the header is hovered or focused (`true` by default).
    pub fn actions_on_hover(mut self, on: bool) -> Self {
        self.actions_on_hover = on;
        self
    }

    /// Keyboard focus (tab stop + ring); on by default.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Called with `!open` on click or `Enter` / `Space` while the header has focus.
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        crate::ensure_init(cx);
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let open = self.open;
        let at = motion::now();
        let target = if open { 0.0 } else { 1.0 };

        let state = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), "section-chevron".into()),
            cx,
            |_, _| ChevronState {
                turn: Tween::new(target),
                last_open: open,
            },
        );
        let (turn, running) = state.update(cx, |s, _| {
            if s.last_open != open {
                s.last_open = open;
                if motion::reduced_motion() {
                    s.turn.set(target);
                } else {
                    s.turn.to_at(
                        target,
                        SECTION_CHEVRON_DURATION,
                        motion::ease::SIGNATURE,
                        at,
                    );
                }
            }
            (
                s.turn.value_at(at).clamp(0.0, 1.0),
                s.turn.is_running_at(at),
            )
        });
        if running {
            motion::request_frame(window);
        }

        let group: SharedString = format!("{}-grp", self.id).into();
        let focus = (self.focusable && self.on_toggle.is_some())
            .then(|| focus::handle(window, cx, &self.id));
        let chevron = icon_in(IconSet::Stroke, Icon::ChevronDown, 16.0, c.muted)
            .with_transformation(Transformation::rotate(radians(-FRAC_PI_2 * turn)));
        let hover_bg = motion::state_layer(c.text, c.bg, motion::Interaction::Hover);
        let actions_on_hover = self.actions_on_hover;
        let has_actions = !self.actions.is_empty();
        let on_toggle = self.on_toggle;

        let mut header = div()
            .id(self.id.clone())
            .group(group.clone())
            .block_mouse_except_scroll()
            .w_full()
            .h(px(SECTION_HEADER_HEIGHT))
            .flex_none()
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .rounded(px(RADIUS))
            .font_family(ty.ui_family)
            .text_size(px(12.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(c.muted)
            .when(on_toggle.is_some(), |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg).text_color(c.text))
            })
            .child(div().flex_none().size(px(16.0)).child(chevron))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(self.title),
            )
            .when_some(self.count, |d, n| {
                d.child(
                    Badge::new(&self.theme, n.to_string())
                        .size(BadgeSize::Sm)
                        .mono(true),
                )
            })
            .when(has_actions, |d| {
                let row = div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.0))
                    .children(self.actions);
                d.child(if actions_on_hover {
                    row.opacity(0.0)
                        .group_hover(group.clone(), |s| s.opacity(1.0))
                } else {
                    row
                })
            });
        if let Some(f) = on_toggle {
            let next = !open;
            header = header.on_click(move |_, window, cx| f(next, window, cx));
        }
        focus::wire(header, focus, &self.id, RADIUS, self.theme.focus_ring())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{Context, Render, TestAppContext};

    use super::*;
    use crate::motion::testing::{assert_idle, freeze_clock, reduced_motion_override, settle};
    use crate::testing;

    struct Host {
        open: bool,
        toggles: Rc<Cell<u32>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = Theme::dark();
            let this = cx.entity();
            let toggles = self.toggles.clone();
            div().w(px(260.0)).p(px(8.0)).child(
                SectionHeader::new("sec", &t, "Proyectos")
                    .open(self.open)
                    .count(12)
                    .actions_on_hover(false)
                    .action(div().size(px(20.0)).child("+"))
                    .on_toggle(move |next, _, cx| {
                        toggles.set(toggles.get() + 1);
                        this.update(cx, |h, cx| {
                            h.open = next;
                            cx.notify();
                        });
                    }),
            )
        }
    }

    #[gpui::test]
    fn click_and_enter_toggle_and_the_chevron_settles_idle(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let toggles = Rc::new(Cell::new(0));
        let t2 = toggles.clone();
        let (host, vcx) = testing::open_window(cx, move |_, _| Host {
            open: true,
            toggles: t2,
        });
        assert_idle(vcx);
        testing::click_id(vcx, "sec");
        assert!(!host.read_with(vcx, |h, _| h.open));
        settle(vcx);
        assert_idle(vcx);
        testing::press(vcx, "tab enter");
        assert_eq!(toggles.get(), 2);
        assert!(host.read_with(vcx, |h, _| h.open));
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn the_header_is_28_px_high(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let (_h, vcx) = testing::open_window(cx, |_, _| Host {
            open: true,
            toggles: Rc::default(),
        });
        let b = testing::bounds_of(vcx, "sec").expect("header");
        assert_eq!(f32::from(b.size.height), SECTION_HEADER_HEIGHT);
    }
}
