//! [`TimeField`]: hours, minutes (and seconds) in the locale's order over the segmented field.
//!
//! The web `components/time-field` is a [`SegmentField`] with `kind: 'time'` plus two things of its
//! own:
//!
//! - **`min` / `max`** mark the group invalid while the complete value is out of range (the value
//!   is still reported, like a native input; `time-field/engine.ts:64-69`).
//! - **One shake** when it becomes invalid, never on the first paint (`engine.ts:67`, the field
//!   shake: ±5 px in 300 ms).
//!
//! Everything else — the 12/24-hour cycle, the locale order, `a.m.`/`p.m.`, arrow / page / Home /
//! End stepping with wrap, digit typing with auto-advance, Backspace, the rolling digits and the
//! gliding focus pill — lives in [`crate::segment_field`] and is reused as is.
//!
//! Keep the [`TimeFieldState`] in the entity that renders the field (like
//! [`SegmentFieldState`](crate::segment_field::SegmentFieldState)) and clone its [`Rc`] into the
//! element on every render.
//!
//! ```ignore
//! let state = TimeFieldState::shared(SegmentFieldModel::new(
//!     SegmentKind::Time,
//!     "es",
//!     None, // the locale's cycle: es = 24 h, en-US = 12 h
//!     false,
//! ));
//! let field = TimeField::new("hora", &theme, state.clone())
//!     .min(parse_time("09:00"))
//!     .max(parse_time("17:30"));
//! // `state.borrow().value()` / `.time()` / `.is_invalid()`
//! ```

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, IntoElement, RenderOnce, SharedString, Window};
use mk_theme::Theme;

use crate::layout_probe::{self, BoxKind};
use crate::motion::{self, SHAKE_FIELD_AMPLITUDE, SHAKE_FIELD_DURATION, shake_with};
use crate::segment_field::{
    SegmentField, SegmentFieldModel, SegmentFieldState, SegmentType, TimeValue, format_time,
    parse_time, time_minutes,
};

type ChangeFn = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;

/// Whether a complete time falls outside `[min, max]` (each bound is minutes since midnight, like
/// the web `timeMinutes`; an empty or incomplete time is never out of range).
pub fn out_of_range(
    time: Option<TimeValue>,
    min: Option<TimeValue>,
    max: Option<TimeValue>,
) -> bool {
    let Some(time) = time else {
        return false;
    };
    let minutes = time_minutes(time);
    min.is_some_and(|min| minutes < time_minutes(min))
        || max.is_some_and(|max| minutes > time_minutes(max))
}

/// The shared state of a [`TimeField`]: the segmented model and motion plus the range validity and
/// the one-shot shake. Keep it in the host entity and clone its [`Rc`] into the element.
pub struct TimeFieldState {
    segmented: Rc<RefCell<SegmentFieldState>>,
    invalid: bool,
    initialized: bool,
    shook_at: Option<Instant>,
    last_reported: Option<Option<String>>,
}

impl TimeFieldState {
    /// Wraps a time model (`SegmentKind::Time`, with the locale's 12/24-hour cycle).
    pub fn new(model: SegmentFieldModel) -> Self {
        let segmented = Rc::new(RefCell::new(SegmentFieldState::new(model)));
        let last_reported = {
            let state = segmented.borrow();
            state
                .model
                .time_value()
                .map(|time| format_time(time, state.model.seconds()))
        };
        Self {
            segmented,
            invalid: false,
            initialized: false,
            shook_at: None,
            last_reported: Some(last_reported),
        }
    }

    /// The shared handle a [`TimeField`] takes.
    pub fn shared(model: SegmentFieldModel) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self::new(model)))
    }

    /// The inner segmented state (the model and its rolling digits / focus pill).
    pub fn segmented(&self) -> &Rc<RefCell<SegmentFieldState>> {
        &self.segmented
    }

    /// The 24-hour text (`"13:05"`, `"13:05:09"` with seconds) or `None` while a segment is empty.
    pub fn value(&self) -> Option<String> {
        let state = self.segmented.borrow();
        state
            .model
            .time_value()
            .map(|time| format_time(time, state.model.seconds()))
    }

    /// The parsed time, when complete.
    pub fn time(&self) -> Option<TimeValue> {
        self.segmented.borrow().model.time_value()
    }

    /// Whether the complete value is out of the element's `min`/`max` (set by the element each
    /// render; a state read after the last paint).
    pub fn is_invalid(&self) -> bool {
        self.invalid
    }

    /// Sets a 24-hour time without reporting it (`on_change` only fires for user edits).
    pub fn set_time(&mut self, time: TimeValue) {
        self.segmented.borrow_mut().set_time(time);
        self.mark_reported();
    }

    /// Parses `"HH:MM"` / `"HH:MM:SS"` and sets it; invalid or empty text clears the field.
    pub fn set_text(&mut self, text: &str) {
        match parse_time(text) {
            Some(time) => self.set_time(time),
            None => self.clear(),
        }
    }

    /// Empties every segment without reporting.
    pub fn clear(&mut self) {
        self.segmented.borrow_mut().clear();
        self.mark_reported();
    }

    fn mark_reported(&mut self) {
        self.last_reported = Some(self.value());
        self.shook_at = None;
        self.initialized = false;
    }
}

/// A time field: [`SegmentField`] over `kind: 'time'` plus range validity and the one-shot shake.
#[derive(IntoElement)]
pub struct TimeField {
    id: SharedString,
    theme: Theme,
    state: Rc<RefCell<TimeFieldState>>,
    min: Option<TimeValue>,
    max: Option<TimeValue>,
    minute_step: u32,
    disabled: bool,
    on_change: Option<ChangeFn>,
}

impl TimeField {
    pub fn new(
        id: impl Into<SharedString>,
        theme: &Theme,
        state: Rc<RefCell<TimeFieldState>>,
    ) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            state,
            min: None,
            max: None,
            minute_step: 1,
            disabled: false,
            on_change: None,
        }
    }

    /// Lower bound; a complete value before it turns the group invalid (the value is still
    /// reported).
    pub fn min(mut self, min: Option<TimeValue>) -> Self {
        self.min = min;
        self
    }

    /// Upper bound; a complete value after it turns the group invalid.
    pub fn max(mut self, max: Option<TimeValue>) -> Self {
        self.max = max;
        self
    }

    /// Arrow / PageUp / PageDown step of the minutes (and seconds); default 1.
    pub fn minute_step(mut self, step: u32) -> Self {
        self.minute_step = step.max(1);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called once per committed change with the 24-hour text (`None` while incomplete).
    pub fn on_change(
        mut self,
        callback: impl Fn(Option<String>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(callback));
        self
    }
}

impl RenderOnce for TimeField {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let state = self.state.clone();

        // Apply the configured step and update the range validity (one shake when it turns on; not
        // on the first paint, like `!initial` in `time-field/engine.ts:67`).
        {
            let mut guard = state.borrow_mut();
            let step = self.minute_step;
            if step > 1 {
                let mut segmented = guard.segmented.borrow_mut();
                segmented.model.set_step(SegmentType::Minute, step);
                segmented.model.set_step(SegmentType::Second, step);
            }
            let time = guard.time();
            let invalid = out_of_range(time, self.min, self.max);
            if !guard.initialized {
                guard.initialized = true;
                guard.invalid = invalid;
            } else if invalid && !guard.invalid {
                guard.shook_at = Some(motion::now());
            }
            guard.invalid = invalid;
        }

        let (shook_at, invalid, segmented) = {
            let guard = state.borrow();
            (guard.shook_at, guard.invalid, guard.segmented.clone())
        };

        let report_state = state;
        let callback = self.on_change.clone();
        let id = self.id.clone();
        let field = SegmentField::new(id.clone(), &theme, segmented)
            .disabled(self.disabled)
            .invalid(invalid)
            .on_change(move |_, window, cx| {
                let value = {
                    let mut guard = report_state.borrow_mut();
                    let value = guard.value();
                    if guard.last_reported.as_ref() == Some(&value) {
                        return;
                    }
                    guard.last_reported = Some(value.clone());
                    value
                };
                if let Some(callback) = &callback {
                    callback(value, window, cx);
                }
            });

        let shaken = shake_with(field, shook_at, SHAKE_FIELD_AMPLITUDE, SHAKE_FIELD_DURATION);
        layout_probe::mark(shaken, BoxKind::Field, id.to_string(), false)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div, prelude::*, px};
    use mk_theme::Theme;

    use super::*;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::mark;
    use crate::motion::testing::{
        FrameProbe, assert_idle, freeze_clock, reduced_motion_override, settle,
    };
    use crate::segment_field::{SegmentKind, TimeValue};
    use crate::testing;

    fn es_state(text: Option<&str>) -> Rc<RefCell<TimeFieldState>> {
        let state =
            TimeFieldState::shared(SegmentFieldModel::new(SegmentKind::Time, "es", None, false));
        if let Some(text) = text {
            state.borrow_mut().set_text(text);
        }
        state
    }

    fn at(hour: u32, minute: u32) -> TimeValue {
        TimeValue {
            hour,
            minute,
            second: 0,
        }
    }

    struct Host {
        state: Rc<RefCell<TimeFieldState>>,
        theme: Theme,
        last: Rc<RefCell<Vec<Option<String>>>>,
        min: Option<TimeValue>,
        max: Option<TimeValue>,
        disabled: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let last = self.last.clone();
            let field = TimeField::new("time-field", &self.theme, self.state.clone())
                .min(self.min)
                .max(self.max)
                .disabled(self.disabled)
                .on_change(move |value, _, _| last.borrow_mut().push(value));
            mark(
                div().w(px(360.0)).p(px(16.0)).child(mark(
                    div().child(field),
                    BoxKind::Field,
                    "field",
                    false,
                )),
                BoxKind::Region,
                "stage",
                false,
            )
        }
    }

    fn host(
        state: Rc<RefCell<TimeFieldState>>,
        min: Option<TimeValue>,
        max: Option<TimeValue>,
    ) -> Host {
        Host {
            state,
            theme: Theme::dark(),
            last: Rc::new(RefCell::new(Vec::new())),
            min,
            max,
            disabled: false,
        }
    }

    #[test]
    fn out_of_range_only_applies_to_complete_times() {
        assert!(!out_of_range(None, Some(at(9, 0)), Some(at(17, 0))));
        assert!(out_of_range(Some(at(8, 59)), Some(at(9, 0)), None));
        assert!(!out_of_range(Some(at(9, 0)), Some(at(9, 0)), None));
        assert!(!out_of_range(Some(at(17, 0)), None, Some(at(17, 0))));
        assert!(out_of_range(Some(at(17, 1)), None, Some(at(17, 0))));
        assert!(!out_of_range(Some(at(12, 0)), None, None));
    }

    #[test]
    fn state_reports_24h_text_and_never_reports_programmatic_sets() {
        let state = es_state(None);
        assert_eq!(state.borrow().value(), None);
        state.borrow_mut().set_text("09:05");
        assert_eq!(state.borrow().value().as_deref(), Some("09:05"));
        assert_eq!(state.borrow().time(), Some(at(9, 5)));
        state.borrow_mut().clear();
        assert_eq!(state.borrow().value(), None);
        state.borrow_mut().set_text("nope");
        assert_eq!(state.borrow().value(), None);
    }

    #[gpui::test]
    fn typing_reports_the_value_and_shakes_once_when_out_of_range(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let state = es_state(Some("13:05"));
        let (view, vcx) = testing::open_window(cx, |_, _| {
            host(state.clone(), Some(at(9, 0)), Some(at(17, 0)))
        });
        assert_idle(vcx);
        assert!(!state.borrow().is_invalid());

        testing::press(vcx, "tab");
        let probe = FrameProbe::start();
        testing::press(vcx, "2 0");
        let last = view.read_with(vcx, |host, _| host.last.borrow().clone());
        assert_eq!(last.last().cloned().flatten().as_deref(), Some("20:05"));
        assert!(state.borrow().is_invalid(), "20:05 is after the maximum");

        // The invalid transition starts the field shake (and the digits roll): frames are asked.
        vcx.run_until_parked();
        assert!(
            probe.requested() > 0 || crate::motion::frames_requested() > 0,
            "becoming invalid must animate the shake and the rolling digits"
        );
        settle(vcx);
        assert_idle(vcx);
    }

    #[gpui::test]
    fn a_valid_edit_does_not_shake(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(false);
        let _clock = freeze_clock();
        let state = es_state(Some("13:05"));
        let (_view, vcx) = testing::open_window(cx, |_, _| {
            host(state.clone(), Some(at(9, 0)), Some(at(17, 0)))
        });
        testing::press(vcx, "tab");
        testing::press(vcx, "1 5");
        vcx.run_until_parked();
        assert_eq!(state.borrow().value().as_deref(), Some("15:05"));
        assert!(!state.borrow().is_invalid());
    }

    #[gpui::test]
    fn reduced_motion_shakes_with_zero_frames(cx: &mut TestAppContext) {
        let _r = reduced_motion_override(true);
        let _clock = freeze_clock();
        let state = es_state(Some("13:05"));
        let (_view, vcx) = testing::open_window(cx, |_, _| {
            host(state.clone(), Some(at(9, 0)), Some(at(17, 0)))
        });
        testing::press(vcx, "tab");
        testing::press(vcx, "2 0");
        vcx.run_until_parked();
        assert!(state.borrow().is_invalid());
        assert_idle(vcx);
    }

    #[gpui::test]
    fn the_layout_stays_inside_the_field(cx: &mut TestAppContext) {
        let state = es_state(Some("09:30"));
        let (_view, vcx) = testing::open_window(cx, |_, _| host(state, None, None));
        let frame = measure(vcx, 480.0, 220.0);
        assert!(frame.settled, "the field settles");
        let field = frame
            .boxes
            .iter()
            .find(|b| b.label == "field")
            .expect("the field is measured");
        // `time-field.css:14`: `min-height: 2.75rem`.
        assert!((f32::from(field.bounds.size.height) - 44.0).abs() <= 1.0);
        let mut bad = Vec::new();
        check_texts(&|m| format!("layout: {m}"), &frame.texts, false, &mut bad);
        audit_scene(&|m| format!("layout: {m}"), &frame, "stage", &[], &mut bad);
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
