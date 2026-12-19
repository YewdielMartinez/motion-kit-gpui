//! The code shown in the gallery. Every snippet is real code that compiles with the crate (so it
//! can never drift from the API): the text between `// [key]` and `// [/]` is what the page shows,
//! extracted from the module's own source by [`crate::code::snippet`].
//!
//! One module per page (`snippets/<page>.rs`). To add the snippets of a new page: create its file
//! with `// [key]` ... `// [/]` blocks inside functions that are never called (they exist to be
//! type-checked), add the module name to the list below and the keys to the page's registry entry
//! (`pages/registry.rs`, `.snippets(&[...])`); the tests check that every key exists and that no key
//! is repeated.
#![allow(dead_code, clippy::unwrap_used)]

use gpui::{Context, IntoElement, Render, Window, div};

/// The view the stateful snippets update (`this: Entity<Settings>`).
pub struct Settings {
    dark: bool,
    volume: f32,
    accent: usize,
    density: usize,
    agreed: bool,
    open: bool,
    selected: usize,
}

impl Render for Settings {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Declares the snippet modules and the table of their sources (`include_str!` of each file).
macro_rules! snippet_modules {
    ($($m:ident),* $(,)?) => {
        $(mod $m;)*
        /// The source text of every snippet module, searched by `code::snippet`.
        pub const SOURCES: &[&str] = &[$(include_str!(concat!(stringify!($m), ".rs"))),*];
    };
}

snippet_modules! {
    colors,
    typography,
    spacing,
    radii,
    motion,
    icons,
    button,
    action_button,
    agent_dots,
    ai_mascot,
    waveform_player,
    voice_message_bubble,
    loading_button,
    hold_button,
    pill,
    pill_button,
    icon_button,
    copy_button,
    sidebar_toggle,
    slide_confirm,
    chip,
    calendar,
    date_range_picker,
    toolbar,
    branch_nav,
    breadcrumb,
    segmented,
    tabs,
    toggle,
    slider,
    bidirectional_slider,
    bar_slider,
    number_stepper,
    pagination,
    page_dots,
    star_rating,
    rating_scale,
    drilldown_menu,
    steps,
    swatch,
    checkbox,
    disclosure,
    select,
    multi_select,
    tag_input,
    data_table,
    text_field,
    time_field,
    password_field,
    tooltip,
    popover,
    menu,
    context_menu,
    command_palette,
    dialog,
    drawer,
    toast,
    notification_bell,
    notification_stack,
    badge_button,
    like_button,
    list,
    tree_view,
    file_explorer,
    json_viewer,
    code_block,
    timeline,
    activity_feed,
    heatmap,
    sparkline,
    stat_card,
    theme_picker,
    color_slider,
    color_area,
    color_field,
    color_picker,
    chart,
    chart_tooltip,
    chat_background,
    chat,
    pie_chart,
    radial_meter,
    radar_chart,
    scroll_area,
    resizable,
    split_view,
    setting_row,
    card,
    meter,
    progress,
    skeleton,
    status,
    save_status,
    async_state,
    fade_in,
    empty_state,
    drop_zone,
    hover_card,
    attachments,
    focus_card,
    selectable_text,
    panels,
    voice_aura,
}
