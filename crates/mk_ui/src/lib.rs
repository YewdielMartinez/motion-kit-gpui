//! motion-kit-gpui UI kit: theme-driven gpui components.
//!
//! Design rules (motion-kit line): zones are separated by tone, never by lines; the only 1 px
//! border is `outline_soft` on floating surfaces; the accent (`#00AAFF`) is the signal color and
//! `accent_strong` (`#005EEB`) the action color (one `ActionButton` per view); pixel art is an
//! accent, not noise.
//!
//! Every component takes a `&Theme` (see [`mk_theme`]) and is stateless (the caller owns the value
//! and re-renders from callbacks). Register the icon assets once and call [`init`]:
//!
//! ```ignore
//! Application::new().with_assets(mk_icons::Assets).run(|cx| {
//!     mk_ui::init(cx);
//!     /* ... */
//! });
//! ```
//!
//! | Area | Components |
//! |---|---|
//! | Actions | [`Pill`] (`full_width` for nav lists), [`IconButton`], [`GhostButton`], [`Button`] ([`ButtonSize`], [`ButtonKind`] / [`ButtonVariant`]), [`ActionButton`] (`Button::action`), [`LoadingButton`] ([`LoadingState`]), [`Chip`] ([`ChipKind`]), [`CopyButton`] ([`CopyFeedback`]), [`SidebarToggle`] ([`SidebarToggleVariant`]) |
//! | Inputs | [`TextField`] / [`TextArea`] (entity, IME, clipboard, undo/redo, [`FieldSize`]), [`Field`], [`Select`], [`Checkbox`], [`RadioGroup`], [`RadioCards`] ([`RadioCard`]), [`NumberStepper`], [`UndoHistory`] / [`History`] |
//! | Icons | re-exported from [`mk_icons`]: [`Icon`] (+ [`Rotation`]), [`IconSet`], [`icon`], [`icon_in`], [`icon_rotated`], [`icon_rotated_in`], [`icon_set`], [`set_icon_set`], plus [`AnimatedCheck`] |
//! | Feedback | [`DitherMeter`], [`Progress`] ([`ProgressKind`], [`ProgressTone`]), [`Skeleton`] ([`SkeletonKind`], [`SkeletonAnimation`]), [`SaveStatus`] ([`SavePhase`]), [`AsyncState`] ([`AsyncPhase`]), [`FadeIn`], [`Spinner`], [`StatusGlyph`], [`StatusDot`], [`StatusPill`], [`StatusTone`], [`NotificationBell`], [`Tooltip`] ([`TooltipWrap`], [`TooltipTimer`]), [`Toaster`] / [`Toast`], [`ToastManager`] |
//! | Data | [`TreeView`] ([`TreeNode`], [`FlatTreeRow`], [`CheckState`]), [`FileExplorer`] ([`FileEntry`], [`FileViewMode`], [`FileSortKey`], [`FileSortDir`], [`FileChange`]), [`JsonViewer`] ([`JsonValue`], [`parse_json`]), [`CodeBlock`], [`Timeline`] ([`TimelineItem`], [`TimelineTone`]), [`ActivityFeed`] ([`ActivityItem`]), [`Heatmap`] ([`HeatmapDay`], [`HeatmapPalette`]), [`Sparkline`], [`StatCard`] ([`TrendDirection`]), [`Chart`] ([`ChartKind`], [`ChartSeries`]), [`ChartTooltip`] ([`ChartTooltipEntry`]), [`RadialMeter`] ([`RadialRing`]) |
//! | Color | [`ThemePicker`], [`ColorPicker`], [`ColorArea`], [`ColorSlider`] ([`ColorChannel`]), [`ColorField`] ([`SwatchSide`]), [`SwatchRow`], [`color_math`] ([`Hsva`], [`ColorFormat`], [`parse_color`], [`format_color`]) |
//! | Settings | [`SettingRow`], [`SegmentedControl`], [`Tabs`] ([`TabItem`], [`TabsVariant`]), [`Toggle`], [`Slider`], [`RangeSlider`] |
//! | Overlays | [`Popover`], [`Positioned`] ([`positioner`]), [`Menu`], [`ContextMenu`], [`Dialog`], [`Drawer`], [`CommandPalette`] ([`CommandItem`], [`CommandGroup`], [`fuzzy_match`]) |
//! | Text | [`SelectableText`] + [`SelectionGroup`] (drag, word and paragraph selection, `Ctrl+C`, `Ctrl+A`, links) |
//! | Lists | [`VirtualList`], [`ListRow`], [`RadioRow`], [`FocusCard`], [`EmptyState`], [`DropZone`] |
//! | Layout | [`Toolbar`] ([`ToolbarItem`]), [`Breadcrumb`] ([`BreadcrumbItem`]), [`ScrollArea`] ([`ScrollAxis`]), [`Resizable`] ([`ResizablePane`], [`SplitDirection`]), [`SplitView`], [`Pagination`], [`StepIndicator`] + [`Steps`] ([`StepItem`], [`StepLayout`]), [`SectionLabel`], [`Card`], [`Disclosure`], [`Accordion`] ([`AccordionMode`], [`AccordionItem`]), [`MeasuredWidth`] + [`WidthClass`] |
//! | Motion | [`motion`] (all of it; the main items are also at the crate root): values [`Tween`], [`SpringValue`], [`Stagger`]; element effects [`press_squash`], [`shake`], [`ring_pulse`], [`enter`] / [`exit`] ([`Enter`], [`Exit`]), [`collapse`]; text [`RollingText`], [`TweenNumber`], [`NumberFormat`]; origin [`SlideIndicator`] ([`IndicatorMotion`]), [`Morph`]; canvas [`Burst`], [`DrawPath`], [`Confetti`]; plus [`state_layer`], [`DISABLED_OPACITY`], [`elevation`], [`reduced_motion`] / [`set_motion_preference`] |
//! | Tests | [`testing`], [`layout_audit`] (feature `test-support`) |
//!
//! # Motion
//!
//! The motion layer ([`motion`]) follows the web kit's curves and durations and always lets the
//! control act first (the animation only decorates the change). Every primitive animates only
//! while something runs (0 frames asked at rest), reaches its final state at once under reduced
//! motion ([`set_motion_preference`] / the Windows "Show animations" setting) and takes its time
//! from [`motion::now`], so tests can freeze it (`motion::testing`, feature `test-support`).
//!
//! ```
//! use mk_ui::{Tween, motion::{duration, ease}};
//!
//! let mut thumb = Tween::new(0.0_f32);
//! thumb.to(16.0, duration::BASE, ease::SWATCH); // retargets from wherever it is painted now
//! # let _ = thumb.target();
//! ```
//!
//! # Keyboard
//!
//! Every clickable component is a tab stop with a keyboard-only focus ring and an opt-out
//! `.focusable(false)` (see [`focus`]). Call [`init`] once at startup (components also call it
//! lazily, so a missing call is harmless) to bind `Tab` / `Shift+Tab`, the text field keys, the
//! slider keys and the select keys.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod action_button;
pub mod activity_feed;
pub mod animated_check;
pub mod async_state;
pub mod attachments;
pub mod breadcrumb;
mod button;
mod calendar;
pub mod chart;
pub mod chart_tooltip;
mod checkbox;
mod chip;
pub mod code_block;
pub mod color_area;
pub mod color_field;
pub mod color_math;
pub mod color_picker;
pub mod color_slider;
mod combo_panel;
pub mod command_palette;
pub mod context_menu;
pub mod copy_button;
pub mod dates;
pub mod dialog;
pub mod disclosure;
pub mod drawer;
mod drop_zone;
mod empty_state;
pub mod fade_in;
mod field;
pub mod file_explorer;
pub mod focus;
pub mod heatmap;
pub mod hover_card;
pub mod json_viewer;
#[cfg(any(test, feature = "test-support"))]
pub mod layout_audit;
pub mod layout_probe;
mod list;
pub mod loading_button;
mod measure;
pub mod menu;
mod meter;
pub mod motion;
pub mod multi_select;
pub mod notification_bell;
pub mod number_stepper;
mod overlay;
pub mod pagination;
mod paint;
pub mod password_field;
mod pill;
mod popover;
pub mod positioner;
mod press_wiring;
pub mod progress;
pub mod radial_meter;
mod range_calendar;
pub mod resizable;
mod rows;
pub mod save_status;
pub mod scroll_area;
pub mod segment_field;
mod segmented;
mod select;
pub mod selectable;
mod setting_row;
pub mod sidebar_toggle;
pub mod skeleton;
mod slider;
pub mod sparkline;
pub mod split_view;
pub mod stat_card;
pub mod status;
pub mod steps;
mod surface;
mod swatch;
mod tabs;
pub mod tag_input;
pub mod text_field;
pub mod theme_picker;
pub mod time_field;
pub mod timeline;
pub mod toast;
pub mod toast_manager;
mod toggle;
pub mod toolbar;
pub mod tooltip;
pub mod tree_view;
pub mod undo_history;

/// Test-only log of which overlays were rendered visible in the last frame: gpui never clears the
/// `debug_bounds` of a frame, so "is this element gone" cannot be asked of `testing::bounds_of`.
#[cfg(test)]
pub(crate) mod render_log {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static LOG: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
    }

    pub(crate) fn note(id: &str, visible: bool) {
        LOG.with(|l| l.borrow_mut().insert(id.to_string(), visible));
    }

    pub(crate) fn visible(id: &str) -> bool {
        LOG.with(|l| l.borrow().get(id).copied().unwrap_or(false))
    }
}

#[cfg(test)]
mod layout_audit_tests;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_layout_tests;

pub use action_button::{ActionButton, ActionSize};
pub use activity_feed::{
    ACTIVITY_LIVE_HIGHLIGHT_DURATION, ActivityFeed, ActivityItem, activity_live_highlight_at,
    actor_avatar_color, actor_avatar_ink, actor_initials, group_activities_by_day,
};
pub use animated_check::{
    ANIMATED_CHECK_DELAY, ANIMATED_CHECK_DURATION, AnimatedCheck, animated_check_done_at,
};
pub use async_state::{ASYNC_TRANSITION_DURATION, AsyncPhase, AsyncState, async_transition_at};
pub use attachments::{
    ATTACHMENT_COLLAPSE_DELAY, ATTACHMENT_EXIT_DURATION, Attachment, AttachmentReject,
    AttachmentRejection, AttachmentStatus, Attachments, PickedFile, accepts_file,
    attachment_error_banner, describe_accept, extension_label, format_bytes, infer_type,
    validate_paths,
};
pub use breadcrumb::{Breadcrumb, BreadcrumbItem, BreadcrumbSlot, collapse_breadcrumb_indices};
pub use button::{Button, ButtonKind, ButtonSize, ButtonVariant, GhostButton, IconButton};
pub use calendar::{
    CELL_GAP, CELL_STAGGER, Calendar, CalendarEntry, CalendarEntryStatus, CalendarEvent,
    CalendarView, DAY_HEIGHT, DAY_RADIUS, DEFAULT_MAX_EVENTS, EVENT_FLOW_DELAY, EVENT_STAGGER,
    FLOW_DURATION, SLIDE_DISTANCE, SLIDE_GAP, SLIDE_IN, SLIDE_OUT, SLIDE_TOTAL,
};
pub use chart::{
    CHART_ENTER_DURATION, Chart, ChartDomain, ChartKind, ChartSeries, chart_series_color,
    compute_chart_domain, contiguous_runs, nearest_point_index, value_to_y, x_of_index,
};
pub use chart_tooltip::{
    CHART_TOOLTIP_POP_DURATION, ChartTooltip, ChartTooltipEntry, DeltaTrend, compute_delta_pct,
    compute_share_pct, default_format_value, format_delta,
};
pub use checkbox::{Checkbox, RadioCard, RadioCards, RadioGroup};
pub use chip::{Chip, ChipKind, ChipTagSize};
pub use code_block::CodeBlock;
pub use color_area::ColorArea;
pub use color_field::{ColorField, SwatchSide};
pub use color_math::{
    ColorFormat, Hsva, composite_over, contrast_ratio, contrasting_text, contrasting_text_on,
    format_color, hsla_to_rgba, hsva_to_rgba, parse_color, relative_luminance, rgba_to_hsla,
    rgba_to_hsva, same_color_8bit,
};
pub use color_picker::{ColorPicker, DEFAULT_SWATCHES, default_swatches};
pub use color_slider::{ColorChannel, ColorSlider};
pub use command_palette::{
    CommandCancel as CommandPaletteCancel, CommandGroup, CommandItem, CommandPalette, FuzzyMatch,
    fuzzy_match,
};
pub use context_menu::ContextMenu;
pub use copy_button::{COPY_REVERT_DURATION, CopyButton, CopyFeedback};
pub use dates::{Date, DateRange};
pub use dialog::{Cancel as DialogCancel, Dialog, DialogSize, DialogVariant};
pub use disclosure::{
    Accordion, AccordionItem, AccordionMode, DISCLOSURE_BODY_DURATION, DISCLOSURE_CHEVRON_DURATION,
    Disclosure, disclosure_chevron_radians_at, disclosure_progress_at, toggle_multi, toggle_single,
};
pub use drawer::{Cancel as DrawerCancel, Drawer, DrawerSide, DrawerSize};
pub use drop_zone::{DropZone, debug_forced as drop_debug_forced};
pub use empty_state::{EMPTY_STATE_STAGGER, EmptyState};
pub use fade_in::{FadeIn, fade_in_done_at};
pub use field::Field;
pub use file_explorer::{
    FileChange, FileEntry, FileExplorer, FileFamily, FileSortDir, FileSortKey, FileViewMode,
    create_folder_in, delete_entries_in, file_dirs_to_tree, file_entries_to_tree, file_extension,
    file_family, is_file_name_taken, move_entries_to, rename_entry_in, sort_file_entries,
    unique_file_name,
};
pub use focus::{FocusNext, FocusPrev, InputModality, debug_force_focus_ring, input_modality};
pub use heatmap::{Heatmap, HeatmapDay, HeatmapPalette, heatmap_level, heatmap_level_color};
pub use hover_card::{
    HOVER_CARD_CLOSE_DELAY, HOVER_CARD_EDGE, HOVER_CARD_ENTER_DURATION, HOVER_CARD_ENTER_EASE,
    HOVER_CARD_ENTER_SCALE, HOVER_CARD_ENTER_TRAVEL, HOVER_CARD_EXIT_DURATION,
    HOVER_CARD_EXIT_EASE, HOVER_CARD_EXIT_SCALE, HOVER_CARD_EXIT_TRAVEL, HOVER_CARD_GAP,
    HOVER_CARD_OPEN_DELAY, HOVER_CARD_PADDING, HOVER_CARD_RADIUS, HOVER_CARD_WIDTH, HoverCard,
    HoverCardPose, HoverCardPreview, hover_card_enter_pose, hover_card_exit_pose,
};
pub use json_viewer::{JsonParseError, JsonValue, JsonViewer, json_to_tree, parse_json};
pub use list::{ListRow, RowStatus, Spinner, StatusGlyph, UniformListScrollHandle, VirtualList};
pub use loading_button::{
    ERROR_SHAKE_DURATION, LOADING_WIDTH_DURATION, LoadingButton, LoadingState,
};
pub use measure::{MeasuredWidth, WidthClass, WindowClass, is_narrow};
pub use menu::{Menu, MenuAction, MenuDensity, MenuItem};
pub use meter::DitherMeter;
pub use mk_icons::{
    self, Icon, IconSet, IconSize, RotatedIcon, Rotation, icon, icon_at, icon_in, icon_rotated,
    icon_rotated_in, icon_set, set_icon_set,
};
pub use motion::{
    Burst, CHIP_ENTER_DURATION, CHIP_ENTER_SCALE, CHIP_EXIT_DURATION, CHIP_EXIT_SCALE,
    CHIP_STAGGER, ChipExitPose, ChipMotion, Confetti, DISABLED_OPACITY, DrawPath, Enter, Exit,
    FlowIn, HoverIntent, IndicatorMotion, Interaction, Morph, MotionPreference, NumberFormat,
    ReflowContainer, ReflowEnter, ReflowItem, ReflowState, RollingText, SlideIndicator,
    SpringValue, Stagger, Tween, TweenNumber, chip_exit_pose_at, collapse, elevation, enter, exit,
    press_squash, reduced_motion, reflow_container, reflow_item, ring_pulse, set_motion_preference,
    set_reduced_motion, shake, state_layer,
};
pub use multi_select::{
    MultiSelect, MultiSelectEvent, MultiSelectLabels, MultiSelectOption, MultiSelectSize,
    MultiSelectVariant,
};
pub use notification_bell::{
    BELL_RING_DURATION, NotificationBell, bell_angle_radians_at, bell_ripple_at,
};
pub use number_stepper::{NumberStepper, clamp_step_value};
pub use pagination::{PageSlot, Pagination, pagination_items};
pub use password_field::{
    PasswordChecks, PasswordField, PasswordFieldEvent, PasswordLabels, PasswordScore,
    STRENGTH_LABELS, score_password,
};
pub use pill::{Pill, PillSize};
pub use popover::{Cancel as PopoverCancel, Placement, Popover, SHEET_BELOW_WIDTH};
pub use positioner::{
    Align, PositionRequest, Positioned, ResolvedPosition, Side, clamp_to_bounds,
    effective_viewport, resolve_position, resolve_side, side_origin,
};
pub use progress::{
    PROGRESS_SLIDE_PERIOD, PROGRESS_SPIN_PERIOD, PROGRESS_VALUE_DURATION, Progress, ProgressKind,
    ProgressTone, progress_indeterminate_bar_at, progress_indeterminate_ring_at,
};
pub use radial_meter::{
    RADIAL_SWEEP_DURATION, RadialLegendPlacement, RadialMeter, RadialRing, radial_ring_radii,
    radial_start_angle,
};
pub use range_calendar::{
    BAND_DAY, BAND_GAP, BAND_SPREAD, MONTH_GAP as RANGE_MONTH_GAP,
    POP_DURATION as RANGE_POP_DURATION, POP_SCALE, RANGE_DAY, RANGE_ROW_GAP, RangeCalendar,
    RangeCalendarEvent, RangeSelection, band_duration, band_gap,
};
pub use resizable::{
    Resizable, ResizablePane, SplitDirection, clamp_pane_ratios, normalize_ratios,
    rubber_band_pane_ratios,
};
pub use rows::{FocusCard, RADIO_CONTEXT, RADIO_ROLE, RadioNext, RadioPrev, RadioRow};
pub use save_status::{SavePhase, SaveStatus};
pub use scroll_area::{
    ScrollArea, ScrollAxis, ScrollHandle, scroll_offset_from_track, scrollbar_thumb_metrics,
};
pub use segment_field::{
    SegmentAction, SegmentField, SegmentFieldModel, SegmentFieldState, SegmentKind, SegmentLimits,
    SegmentPart, SegmentType, SegmentValues, TimeValue,
};
pub use segmented::{Segment, SegmentedControl};
pub use select::{Select, SelectEvent, SelectOption};
pub use selectable::{
    Gap, SegmentSource, Segments, SelPos, SelectableText, SelectionGroup, clamp_boundary,
    line_range, word_range,
};
pub use setting_row::{RowGeometry, SETTING_ROW_GAP, SettingRow};
pub use sidebar_toggle::{
    BURGER_DURATION, BURGER_STAGGER, CROSSFADE_DURATION, SidebarToggle, SidebarToggleVariant,
    burger_bars_at, crossfade_at,
};
pub use skeleton::{
    SKELETON_PERIOD, Skeleton, SkeletonAnimation, SkeletonKind, skeleton_pulse_at,
    skeleton_shimmer_at,
};
pub use slider::{RangeSlider, Slider};
pub use sparkline::{
    SPARKLINE_DOT_POP_DURATION, SPARKLINE_DRAW_DURATION, Sparkline, sparkline_points,
};
pub use split_view::SplitView;
pub use stat_card::{StatCard, TrendDirection};
pub use status::{STATUS_PULSE_PERIOD_MS, StatusDot, StatusPill, StatusTone, status_pulse_at};
pub use steps::{
    STEP_CHANGE_DURATION, STEP_TRANSITION_DURATION, StepDirection, StepIndicator, StepItem,
    StepLayout, StepState, Steps, step_connector_progress_at, step_flow_pose_at,
};
pub use surface::{Card, CardTone, SectionLabel, glass_hover, glass_selected, glass_tint};
pub use swatch::{SwatchRow, contrast};
pub use tabs::{TabItem, Tabs, TabsVariant};
pub use tag_input::{TagInput, TagInputEvent, TagInputLabels, TagInputSize, TagInputVariant};
pub use text_field::{
    EnterMode, FieldSize, Nav, TextArea, TextBuf, TextChange, TextField, TextFieldAlt,
    TextFieldBoundary, TextFieldEvent,
};
pub use theme_picker::{RADIUS_HOVER, ThemePicker};
pub use time_field::{TimeField, TimeFieldState, out_of_range};
pub use timeline::{
    TIMELINE_DRAW_DURATION, TIMELINE_HIGHLIGHT_DURATION, TIMELINE_POP_DURATION, Timeline,
    TimelineItem, TimelineTone, timeline_highlight_alpha_at, timeline_line_progress_at,
    timeline_node_pop_scale_at, timeline_pulse_at, timeline_reached_index,
};
pub use toast::{Toast, ToastAction, ToastPlacement, ToastTone, Toaster};
pub use toast_manager::{ToastConfig, ToastEntry, ToastManager, ToastPhase};
pub use toggle::Toggle;
pub use toolbar::{
    TOOLBAR_SLIME_DURATION, TOOLBAR_SLIME_LAG, TOOLBAR_SQUISH_DURATION, Toolbar, ToolbarItem,
    ToolbarOrientation, slime_bounds_at, slime_cross_scale_at, slime_squish_scale_at,
};
pub use tooltip::{Tooltip, TooltipTimer, TooltipWrap};
pub use tree_view::{
    CheckState, FlatTreeRow, TreeNode, TreeView, flatten_tree, toggle_check_subtree,
};
pub use undo_history::{EditIntent, History, UndoHistory};

/// Marker: [`init`] already ran for this app.
struct KitReady;

impl gpui::Global for KitReady {}

/// Registers the key bindings and input tracking of the kit: `Tab` / `Shift+Tab` focus movement,
/// the text field, slider and select keys, and the keyboard-modality tracker behind the focus
/// ring. Idempotent: call it once at startup; components also call it on first use, so a missing
/// call still works (an app binding of its own is only overridden where the contexts are the same).
pub fn init(cx: &mut gpui::App) {
    if cx.has_global::<KitReady>() {
        return;
    }
    cx.set_global(KitReady);
    focus::bind_keys(cx);
    focus::install_modality_tracking(cx);
    text_field::bind_keys(cx);
    slider::bind_slider_keys(cx);
    segmented::bind_keys(cx);
    tabs::bind_keys(cx);
    select::bind_keys(cx);
    popover::bind_keys(cx);
    menu::bind_keys(cx);
    dialog::bind_keys(cx);
    drawer::bind_keys(cx);
    resizable::bind_keys(cx);
    command_palette::bind_keys(cx);
    rows::bind_keys(cx);
    selectable::bind_keys(cx);
}

pub(crate) fn ensure_init(cx: &mut gpui::App) {
    init(cx);
}
