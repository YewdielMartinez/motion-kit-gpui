//! Componentes: one page per mk_ui component, with every variant and state live. Each page is a
//! file here exposing `render`; the registry (`pages/registry.rs`) is what lists them.

use gpui::{App, ClickEvent, Entity, Window};
use mk_ui::RowStatus;

use crate::app::Gallery;
use crate::pages::Demo;

/// Callback that updates the demo state with the value a control reports.
fn upd<A: 'static>(
    this: &Entity<Gallery>,
    f: impl Fn(&mut Demo, A) + 'static,
) -> impl Fn(A, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |v, _, cx| {
        this.update(cx, |g, cx| {
            f(&mut g.demo, v);
            cx.notify();
        })
    }
}

/// Click callback that updates the demo state.
fn click(
    this: &Entity<Gallery>,
    f: impl Fn(&mut Demo) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, _, cx| {
        this.update(cx, |g, cx| {
            f(&mut g.demo);
            cx.notify();
        })
    }
}

fn noop(_: &ClickEvent, _: &mut Window, _: &mut App) {}

const ROWS: [(&str, &str, &str, &str, RowStatus); 6] = [
    (
        "Refactor del parser",
        "Parser refactor",
        "kit · feat/parser",
        "49m",
        RowStatus::Working,
    ),
    (
        "Panel de procesos",
        "Process panel",
        "kit · procs",
        "12m",
        RowStatus::Waiting,
    ),
    (
        "Barra de estado al kit",
        "Status bar into the kit",
        "kit · main",
        "2h",
        RowStatus::Done,
    ),
    (
        "Costes por rama",
        "Costs per branch",
        "kit · billing",
        "3m",
        RowStatus::Error,
    ),
    (
        "Persistencia del layout",
        "Layout persistence",
        "kit · store",
        "1h",
        RowStatus::Done,
    ),
    (
        "Visor con resaltado",
        "Viewer with highlighting",
        "kit · viewer",
        "8m",
        RowStatus::Waiting,
    ),
];

pub mod action_button;
pub mod activity_feed;
pub mod agent_dots;
pub mod ai_mascot;
pub mod async_state;
pub mod attachments;
pub mod badge;
pub mod badge_button;
pub mod bar_slider;
pub mod bidirectional_slider;
pub mod branch_nav;
pub mod breadcrumb;
pub mod button;
pub mod calendar;
pub mod card;
pub mod chart;
pub mod chart_tooltip;
pub mod chat;
pub mod chat_background;
pub mod checkbox;
pub mod chip;
pub mod code_block;
pub mod color_area;
pub mod color_field;
pub mod color_picker;
pub mod color_slider;
pub mod command_palette;
pub mod context_menu;
pub mod copy_button;
pub mod data_table;
pub mod date_range_picker;
pub mod dialog;
pub mod disclosure;
pub mod drawer;
pub mod drilldown_menu;
pub mod drop_zone;
pub mod empty_state;
pub mod fade_in;
pub mod file_explorer;
pub mod focus_card;
pub mod heatmap;
pub mod hold_button;
pub mod hover_card;
pub mod icon_button;
pub mod json_viewer;
pub mod like_button;
pub mod list;
pub mod loading_button;
pub mod menu;
pub mod meter;
pub mod multi_select;
pub mod notification_bell;
pub mod notification_stack;
pub mod number_stepper;
pub mod page_dots;
pub mod pagination;
pub mod password_field;
pub mod pie_chart;
pub mod pill;
pub mod pill_button;
pub mod popover;
pub mod progress;
pub mod radar_chart;
pub mod radial_meter;
pub mod rating_scale;
pub mod reflow_list;
pub mod resizable;
pub mod save_status;
pub mod scroll_area;
pub mod segmented;
pub mod select;
pub mod selectable_text;
pub mod setting_row;
pub mod sidebar_toggle;
pub mod skeleton;
pub mod slide_confirm;
pub mod slider;
pub mod sparkline;
pub mod split_view;
pub mod star_rating;
pub mod stat_card;
pub mod status;
pub mod steps;
pub mod swatch;
pub mod tabs;
pub mod tag_input;
pub mod text_field;
pub mod theme_picker;
pub mod time_field;
pub mod timeline;
pub mod toast;
pub mod toggle;
pub mod toolbar;
pub mod tooltip;
pub mod tree_view;
pub mod voice_aura;
pub mod voice_message_bubble;
pub mod waveform_player;
