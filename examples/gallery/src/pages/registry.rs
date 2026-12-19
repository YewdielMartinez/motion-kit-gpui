//! The page registry: the one list of every page of the gallery (id, section, title, renderer,
//! snippets). The sidebar, `--page`, Alt+Up/Down and the snippet tests all read it.
//!
//! # Adding a component page
//!
//! 1. Create `pages/components/<name>.rs` with
//!    `pub fn render(g: &mut Gallery, p: &P, cx: &mut Context<Gallery>) -> AnyElement` that ends in
//!    `p.section_page(lead, blocks)` (the section eyebrow and the title come from the registry).
//! 2. Add `pub mod <name>;` to `pages/components/mod.rs`.
//! 3. Add a line to [`REGISTRY`] inside the "Componentes" group:
//!    `PageDef::new("<id>", Components, same("<Title>"), components::<name>::render)`
//!    plus `.snippets(&["<key>"])`, `.aliases(&["<alias>"])` or `.on_open(components::<name>::open)`
//!    when needed. The render function gets `window` too when it is written as
//!    `|g, p, window, cx| ...`.
//! 4. If it shows code, create `snippets/<name>.rs` and list it in `snippets/mod.rs`.
//!
//! The integrator of each batch applies steps 2-4 (rule 2 of `docs/plan-de-port.md`); the page file
//! and the snippet file belong to whoever builds the component.

use gpui::{AnyElement, Context, Window};

use super::{P, components, motion};
use crate::app::Gallery;
use crate::nav::Section::{self, Components, Foundations};

/// Builds the whole page (scaffold included).
pub type RenderFn = fn(&mut Gallery, &P, &mut Window, &mut Context<Gallery>) -> AnyElement;

/// Opens the page's overlay for `--open` (a select list, a popover, a focused field).
pub type OpenFn = fn(&mut Gallery, &mut Window, &mut Context<Gallery>);

/// One page. Build with [`PageDef::new`] and the `const` builders.
pub struct PageDef {
    /// The `--page` value.
    pub id: &'static str,
    /// Other accepted `--page` values.
    pub aliases: &'static [&'static str],
    pub section: Section,
    /// Sidebar label and page title, `(es, en)`.
    pub title: (&'static str, &'static str),
    pub render: RenderFn,
    /// Keys of the snippets the page shows (`snippets/<page>.rs`); a test checks they exist.
    pub snippets: &'static [&'static str],
    /// `--open` hook; without it `--open` opens the header's accent popover.
    pub open: Option<OpenFn>,
}

/// A title that is the same in both languages (component type names).
pub const fn same(s: &'static str) -> (&'static str, &'static str) {
    (s, s)
}

impl PageDef {
    pub const fn new(
        id: &'static str,
        section: Section,
        title: (&'static str, &'static str),
        render: RenderFn,
    ) -> Self {
        Self {
            id,
            aliases: &[],
            section,
            title,
            render,
            snippets: &[],
            open: None,
        }
    }

    pub const fn aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }

    pub const fn snippets(mut self, keys: &'static [&'static str]) -> Self {
        self.snippets = keys;
        self
    }

    pub const fn on_open(mut self, open: OpenFn) -> Self {
        self.open = Some(open);
        self
    }
}

/// Every page, grouped by section in sidebar order (a test checks the grouping).
pub static REGISTRY: &[PageDef] = &[
    // --- Fundamentos ---------------------------------------------------------------------
    PageDef::new(
        "colores",
        Foundations,
        ("Colores", "Colors"),
        |g, p, _, _| g.page_colors(p),
    )
    .aliases(&["colors", "colours"])
    .snippets(&["colors"]),
    PageDef::new(
        "tipografia",
        Foundations,
        ("Tipografía", "Typography"),
        |g, p, _, _| g.page_typography(p),
    )
    .aliases(&["typography"])
    .snippets(&["typography"]),
    PageDef::new(
        "espaciado",
        Foundations,
        ("Espaciado", "Spacing"),
        |g, p, _, _| g.page_spacing(p),
    )
    .aliases(&["spacing"])
    .snippets(&["spacing"]),
    PageDef::new("radios", Foundations, ("Radios", "Radii"), |g, p, _, _| {
        g.page_radii(p)
    })
    .aliases(&["radii"])
    .snippets(&["radii"]),
    PageDef::new(
        "movimiento",
        Foundations,
        ("Movimiento", "Motion"),
        motion::render,
    )
    .aliases(&["motion"])
    .snippets(motion::SNIPPETS),
    // --- Iconos --------------------------------------------------------------------------
    PageDef::new(
        "iconos",
        Section::Icons,
        same("Icon · FileIcon"),
        |g, p, _, cx| g.page_icons(p, cx),
    )
    .aliases(&["icons"])
    .snippets(&["icons"]),
    // --- Componentes ---------------------------------------------------------------------
    PageDef::new(
        "button",
        Components,
        same("Button"),
        components::button::render,
    )
    .snippets(&["button-variants", "button-states", "button-celebrate"]),
    PageDef::new(
        "action-button",
        Components,
        same("ActionButton"),
        components::action_button::render,
    )
    .snippets(&["action-button"]),
    PageDef::new(
        "loading-button",
        Components,
        same("LoadingButton"),
        components::loading_button::render,
    )
    .snippets(&["loading-button"]),
    PageDef::new(
        "like-button",
        Components,
        same("LikeButton"),
        components::like_button::render,
    )
    .aliases(&["like", "me-gusta"])
    .snippets(&["like-button"]),
    PageDef::new("pill", Components, same("Pill"), components::pill::render)
        .snippets(&["pill-tabs", "pill-nav"]),
    PageDef::new(
        "pill-button",
        Components,
        same("PillButton"),
        components::pill_button::render,
    )
    .snippets(&["pill-button", "pill-button-expand"]),
    PageDef::new(
        "icon-button",
        Components,
        same("IconButton"),
        components::icon_button::render,
    )
    .snippets(&["icon-button", "icon-button-badge"]),
    PageDef::new(
        "calendar",
        Components,
        same("Calendar"),
        components::calendar::render,
    )
    .aliases(&["range-calendar", "date-range"])
    .snippets(&["calendar", "range-calendar"]),
    PageDef::new(
        "date-range-picker",
        Components,
        same("DateRangePicker"),
        components::date_range_picker::render,
    )
    .aliases(&["daterangepicker", "date-range-field", "range-picker"])
    .snippets(&["date-range-picker", "date-range-picker-presets"]),
    PageDef::new("chip", Components, same("Chip"), components::chip::render)
        .aliases(&["chips"])
        .snippets(&["chip"]),
    PageDef::new(
        "segmented-control",
        Components,
        same("SegmentedControl"),
        components::segmented::render,
    )
    .aliases(&["segmented"])
    .snippets(&["segmented", "segmented-icons"]),
    PageDef::new("tabs", Components, same("Tabs"), components::tabs::render).snippets(&["tabs"]),
    PageDef::new(
        "toggle",
        Components,
        same("Toggle"),
        components::toggle::render,
    )
    .snippets(&["toggle"]),
    PageDef::new(
        "slider",
        Components,
        same("Slider · RangeSlider"),
        components::slider::render,
    )
    .aliases(&["range-slider"])
    .snippets(&["slider", "range-slider"]),
    PageDef::new(
        "bidirectional-slider",
        Components,
        same("BidirectionalSlider"),
        components::bidirectional_slider::render,
    )
    .aliases(&["bislider", "balance-slider"])
    .snippets(&["bidirectional-slider"]),
    PageDef::new(
        "bar-slider",
        Components,
        same("BarSlider"),
        components::bar_slider::render,
    )
    .aliases(&["equalizer-slider", "equalizer"])
    .snippets(&["bar-slider"]),
    PageDef::new(
        "slide-confirm",
        Components,
        same("SlideConfirm"),
        components::slide_confirm::render,
    )
    .aliases(&["slideconfirm", "slide_confirm", "slide-to-confirm"])
    .snippets(&["slide-confirm"]),
    PageDef::new(
        "number-stepper",
        Components,
        same("NumberStepper"),
        components::number_stepper::render,
    )
    .aliases(&["quantity", "stepper-number"])
    .snippets(&["number-stepper"]),
    PageDef::new(
        "swatch",
        Components,
        same("SwatchRow"),
        components::swatch::render,
    )
    .snippets(&["swatch"]),
    PageDef::new(
        "checkbox",
        Components,
        same("Checkbox · Radio"),
        components::checkbox::render,
    )
    .snippets(&["checkbox", "radio-group", "radio-cards", "radio-row"]),
    PageDef::new(
        "select",
        Components,
        same("Select"),
        components::select::render,
    )
    .snippets(&["select"])
    .on_open(components::select::open),
    PageDef::new(
        "multi-select",
        Components,
        same("MultiSelect"),
        components::multi_select::render,
    )
    .aliases(&["multiselect", "multi_select"])
    .snippets(&["multi-select"])
    .on_open(components::multi_select::open),
    PageDef::new(
        "tag-input",
        Components,
        same("TagInput"),
        components::tag_input::render,
    )
    .aliases(&["taginput", "tag_input", "tags"])
    .snippets(&["tag-input"]),
    PageDef::new(
        "data-table",
        Components,
        same("DataTable"),
        components::data_table::render,
    )
    .aliases(&["datatable", "data_table", "table"])
    .snippets(&["data-table"]),
    PageDef::new(
        "text-field",
        Components,
        same("TextField · TextArea"),
        components::text_field::render,
    )
    .aliases(&["textfield", "textarea", "text-area", "field"])
    .snippets(&["text-field", "text-field-variants", "text-field-field"])
    .on_open(components::text_field::open),
    PageDef::new(
        "time-field",
        Components,
        same("TimeField"),
        components::time_field::render,
    )
    .aliases(&["timefield", "time-input", "segment-field"])
    .snippets(&["time-field", "time-field-range"]),
    PageDef::new(
        "password-field",
        Components,
        same("PasswordField"),
        components::password_field::render,
    )
    .aliases(&["passwordfield", "password-strength", "password"])
    .snippets(&["password-field", "password-field-variants"]),
    PageDef::new(
        "tooltip",
        Components,
        same("Tooltip"),
        components::tooltip::render,
    )
    .snippets(&["tooltip"]),
    PageDef::new(
        "popover",
        Components,
        same("Popover"),
        components::popover::render,
    )
    .snippets(&["popover"])
    .on_open(components::popover::open),
    PageDef::new("menu", Components, same("Menu"), components::menu::render)
        .snippets(&["menu"])
        .on_open(components::menu::open),
    PageDef::new(
        "context-menu",
        Components,
        ("Menú contextual", "ContextMenu"),
        components::context_menu::render,
    )
    .aliases(&["contextmenu", "context_menu"])
    .snippets(&["context-menu"]),
    PageDef::new(
        "command-palette",
        Components,
        same("CommandPalette"),
        components::command_palette::render,
    )
    .aliases(&["command-search", "palette"])
    .snippets(&["command-palette"])
    .on_open(components::command_palette::open),
    PageDef::new(
        "dialog",
        Components,
        same("Dialog"),
        components::dialog::render,
    )
    .snippets(&["dialog"])
    .on_open(components::dialog::open),
    PageDef::new(
        "drawer",
        Components,
        same("Drawer"),
        components::drawer::render,
    )
    .snippets(&["drawer"])
    .on_open(components::drawer::open),
    PageDef::new(
        "toast",
        Components,
        same("Toast · Toaster"),
        components::toast::render,
    )
    .snippets(&["toast"])
    .on_open(components::toast::open),
    PageDef::new(
        "list",
        Components,
        same("ListRow · VirtualList"),
        components::list::render,
    )
    .snippets(&["list-row", "virtual-list"]),
    PageDef::new(
        "setting-row",
        Components,
        same("SettingRow"),
        components::setting_row::render,
    )
    .snippets(&["setting-row"]),
    PageDef::new(
        "card",
        Components,
        same("Card · SectionLabel"),
        components::card::render,
    )
    .snippets(&["card"]),
    PageDef::new(
        "meter",
        Components,
        same("DitherMeter"),
        components::meter::render,
    )
    .snippets(&["meter"]),
    PageDef::new(
        "progress",
        Components,
        same("Progress"),
        components::progress::render,
    )
    .snippets(&["progress"]),
    PageDef::new(
        "skeleton",
        Components,
        same("Skeleton"),
        components::skeleton::render,
    )
    .snippets(&["skeleton"]),
    PageDef::new(
        "status",
        Components,
        same("StatusDot · StatusPill · Spinner"),
        components::status::render,
    )
    .aliases(&["status-dot", "status-pill"])
    .snippets(&["status", "status-pill"]),
    PageDef::new(
        "save-status",
        Components,
        same("SaveStatus"),
        components::save_status::render,
    )
    .aliases(&["savestatus"])
    .snippets(&["save-status"]),
    PageDef::new(
        "async-state",
        Components,
        same("AsyncState"),
        components::async_state::render,
    )
    .aliases(&["asyncstate"])
    .snippets(&["async-state"]),
    PageDef::new(
        "fade-in",
        Components,
        same("FadeIn"),
        components::fade_in::render,
    )
    .aliases(&["fadein", "fade-content"])
    .snippets(&["fade-in"]),
    PageDef::new(
        "copy-button",
        Components,
        same("AnimatedCheck · CopyButton"),
        components::copy_button::render,
    )
    .aliases(&["animated-check", "copy"])
    .snippets(&["copy-button"]),
    PageDef::new(
        "disclosure",
        Components,
        same("Disclosure · Accordion"),
        components::disclosure::render,
    )
    .aliases(&["accordion", "details"])
    .snippets(&["disclosure"]),
    PageDef::new(
        "sidebar-toggle",
        Components,
        same("SidebarToggle"),
        components::sidebar_toggle::render,
    )
    .aliases(&["burger"])
    .snippets(&["sidebar-toggle"]),
    PageDef::new(
        "notification-bell",
        Components,
        same("NotificationBell"),
        components::notification_bell::render,
    )
    .aliases(&["bell", "notifications"])
    .snippets(&["notification-bell"]),
    PageDef::new(
        "notification-stack",
        Components,
        same("NotificationStack"),
        components::notification_stack::render,
    )
    .aliases(&["notifications-stack", "local-notifications"])
    .snippets(&["notification-stack"]),
    PageDef::new(
        "badge-button",
        Components,
        same("BadgeButton"),
        components::badge_button::render,
    )
    .aliases(&["badgebutton", "badge_button", "counter-button"])
    .snippets(&["badge-button"]),
    PageDef::new(
        "toolbar",
        Components,
        same("Toolbar"),
        components::toolbar::render,
    )
    .aliases(&["slime-toolbar"])
    .snippets(&["toolbar"]),
    PageDef::new(
        "breadcrumb",
        Components,
        same("Breadcrumb"),
        components::breadcrumb::render,
    )
    .snippets(&["breadcrumb"]),
    PageDef::new(
        "badge",
        Components,
        ("Badge · SectionHeader", "Badge · SectionHeader"),
        components::badge::render,
    )
    .aliases(&["section-header", "sectionheader"]),
    PageDef::new(
        "reflow-list",
        Components,
        same("ReflowList"),
        components::reflow_list::render,
    )
    .aliases(&["reflow", "reflowlist"]),
    PageDef::new(
        "scroll-area",
        Components,
        same("ScrollArea"),
        components::scroll_area::render,
    )
    .aliases(&["scrollarea", "scrollbar"])
    .snippets(&["scroll-area"]),
    PageDef::new(
        "resizable",
        Components,
        same("Resizable"),
        components::resizable::render,
    )
    .aliases(&["resizable-panel"])
    .snippets(&["resizable"]),
    PageDef::new(
        "split-view",
        Components,
        same("SplitView"),
        components::split_view::render,
    )
    .aliases(&["splitview"])
    .snippets(&["split-view"]),
    PageDef::new(
        "pagination",
        Components,
        same("Pagination"),
        components::pagination::render,
    )
    .snippets(&["pagination"]),
    PageDef::new(
        "page-dots",
        Components,
        same("PageDots"),
        components::page_dots::render,
    )
    .aliases(&["pagedots", "page_dots", "morphing-page-dots"])
    .snippets(&["page-dots"]),
    PageDef::new(
        "star-rating",
        Components,
        same("StarRating"),
        components::star_rating::render,
    )
    .aliases(&["stars", "star_rating", "star"])
    .snippets(&["star-rating"]),
    PageDef::new(
        "rating-scale",
        Components,
        same("RatingScale"),
        components::rating_scale::render,
    )
    .aliases(&["rating_scale", "nps", "scale"])
    .snippets(&["rating-scale", "rating-scale-sentiment"]),
    PageDef::new(
        "drilldown-menu",
        Components,
        same("DrilldownMenu"),
        components::drilldown_menu::render,
    )
    .aliases(&["drilldown", "drilldownmenu", "drilldown_menu"])
    .snippets(&["drilldown-menu"]),
    PageDef::new(
        "steps",
        Components,
        same("StepIndicator · Steps"),
        components::steps::render,
    )
    .aliases(&["stepper", "step-indicator"])
    .snippets(&["steps", "step-indicator"]),
    PageDef::new(
        "tree-view",
        Components,
        same("TreeView"),
        components::tree_view::render,
    )
    .aliases(&["treeview", "tree"])
    .snippets(&["tree-view"]),
    PageDef::new(
        "file-explorer",
        Components,
        same("FileExplorer"),
        components::file_explorer::render,
    )
    .aliases(&["fileexplorer", "explorer"])
    .snippets(&["file-explorer"]),
    PageDef::new(
        "json-viewer",
        Components,
        same("JsonViewer"),
        components::json_viewer::render,
    )
    .aliases(&["jsonviewer", "json"])
    .snippets(&["json-viewer"]),
    PageDef::new(
        "code-block",
        Components,
        same("CodeBlock"),
        components::code_block::render,
    )
    .aliases(&["codeblock", "code"])
    .snippets(&["code-block"]),
    PageDef::new(
        "timeline",
        Components,
        same("Timeline"),
        components::timeline::render,
    )
    .snippets(&["timeline"]),
    PageDef::new(
        "activity-feed",
        Components,
        same("ActivityFeed"),
        components::activity_feed::render,
    )
    .aliases(&["activityfeed", "activity"])
    .snippets(&["activity-feed"]),
    PageDef::new(
        "heatmap",
        Components,
        same("Heatmap"),
        components::heatmap::render,
    )
    .aliases(&["heatmap-chart"])
    .snippets(&["heatmap"]),
    PageDef::new(
        "sparkline",
        Components,
        same("Sparkline"),
        components::sparkline::render,
    )
    .snippets(&["sparkline"]),
    PageDef::new(
        "stat-card",
        Components,
        same("StatCard"),
        components::stat_card::render,
    )
    .aliases(&["statcard", "kpi"])
    .snippets(&["stat-card"]),
    PageDef::new(
        "theme-picker",
        Components,
        same("ThemePicker"),
        components::theme_picker::render,
    )
    .aliases(&["themepicker", "theme_picker"])
    .snippets(&["theme-picker"]),
    PageDef::new(
        "color-slider",
        Components,
        same("ColorSlider"),
        components::color_slider::render,
    )
    .snippets(&["color-slider"]),
    PageDef::new(
        "color-area",
        Components,
        same("ColorArea"),
        components::color_area::render,
    )
    .snippets(&["color-area"]),
    PageDef::new(
        "color-field",
        Components,
        same("ColorField"),
        components::color_field::render,
    )
    .snippets(&["color-field"]),
    PageDef::new(
        "color-picker",
        Components,
        same("ColorPicker"),
        components::color_picker::render,
    )
    .aliases(&["colorpicker", "color_picker"])
    .snippets(&["color-picker"])
    .on_open(components::color_picker::open),
    PageDef::new(
        "chart",
        Components,
        same("Chart"),
        components::chart::render,
    )
    .snippets(&["chart"]),
    PageDef::new(
        "chart-tooltip",
        Components,
        same("ChartTooltip"),
        components::chart_tooltip::render,
    )
    .aliases(&["charttooltip"])
    .snippets(&["chart-tooltip"]),
    PageDef::new("chat", Components, same("Chat"), components::chat::render).snippets(&[
        "chat",
        "chat-colors",
        "chat-metrics",
        "chat-full",
    ]),
    PageDef::new(
        "chat-background",
        Components,
        same("ChatBackground"),
        components::chat_background::render,
    )
    .aliases(&["chat-bg", "chatbackground"])
    .snippets(&[
        "chat-background",
        "chat-background-configured",
        "chat-background-options",
        "chat-background-live",
    ]),
    PageDef::new(
        "pie-chart",
        Components,
        same("PieChart"),
        components::pie_chart::render,
    )
    .aliases(&["pie", "piechart", "donut"])
    .snippets(&["pie-chart"]),
    PageDef::new(
        "radar-chart",
        Components,
        same("RadarChart"),
        components::radar_chart::render,
    )
    .aliases(&["radar", "radarchart"])
    .snippets(&["radar-chart"]),
    PageDef::new(
        "radial-meter",
        Components,
        same("RadialMeter"),
        components::radial_meter::render,
    )
    .aliases(&["radial-chart", "radial"])
    .snippets(&["radial-meter"]),
    PageDef::new(
        "empty-state",
        Components,
        same("EmptyState"),
        components::empty_state::render,
    )
    .snippets(&["empty-state"]),
    PageDef::new(
        "drop-zone",
        Components,
        same("DropZone"),
        components::drop_zone::render,
    )
    .snippets(&["drop-zone"]),
    PageDef::new(
        "hover-card",
        Components,
        same("HoverCard"),
        components::hover_card::render,
    )
    .aliases(&["hovercard"])
    .snippets(&["hover-card"]),
    PageDef::new(
        "hold-button",
        Components,
        same("HoldButton"),
        components::hold_button::render,
    )
    .aliases(&["holdbutton", "hold_button", "hold-confirm"])
    .snippets(&["hold-button"]),
    PageDef::new(
        "attachments",
        Components,
        same("Attachments"),
        components::attachments::render,
    )
    .aliases(&["attachment"])
    .snippets(&["attachments"]),
    PageDef::new(
        "focus-card",
        Components,
        same("FocusCard"),
        components::focus_card::render,
    )
    .snippets(&["focus-card"]),
    PageDef::new(
        "selectable-text",
        Components,
        same("SelectableText"),
        components::selectable_text::render,
    )
    .snippets(&["selectable-text"]),
    PageDef::new(
        "branch-nav",
        Components,
        same("BranchNav"),
        components::branch_nav::render,
    )
    .aliases(&["branchnav"])
    .snippets(&["branch-nav"]),
    PageDef::new(
        "agent-dots",
        Components,
        same("AgentDots"),
        components::agent_dots::render,
    )
    .aliases(&["agentdots", "voice-dots"])
    .snippets(&["agent-dots"]),
    PageDef::new(
        "ai-mascot",
        Components,
        same("AiMascot"),
        components::ai_mascot::render,
    )
    .aliases(&["aimascot", "assistant", "mascot"])
    .snippets(&["ai-mascot"]),
    PageDef::new(
        "voice-aura",
        Components,
        same("VoiceAura"),
        components::voice_aura::render,
    )
    .aliases(&["voiceaura", "aura"])
    .snippets(&["voice-aura", "voice-aura-colors", "voice-aura-show"]),
    PageDef::new(
        "waveform-player",
        Components,
        same("WaveformPlayer"),
        components::waveform_player::render,
    )
    .aliases(&["waveform", "waveformplayer", "wave_player"])
    .snippets(&["waveform-player"]),
    PageDef::new(
        "voice-message-bubble",
        Components,
        same("VoiceMessageBubble"),
        components::voice_message_bubble::render,
    )
    .aliases(&["voice-message", "voicemessage", "voice_bubble"])
    .snippets(&["voice-message-bubble"]),
    // --- Paneles -------------------------------------------------------------------------
    PageDef::new(
        "paneles",
        Section::Panels,
        ("Zonas y pestañas", "Zones and tabs"),
        |g, p, window, cx| g.page_panels(p, window, cx),
    )
    .aliases(&["panels"])
    .snippets(&["panels"]),
];
