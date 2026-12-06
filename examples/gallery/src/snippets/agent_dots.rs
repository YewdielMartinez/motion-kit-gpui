//! Snippets of the `agent-dots` page (compile-checked; see `snippets/mod.rs`).

use gpui::{div, prelude::*};
use mk_theme::Theme;
use mk_ui::{AgentDots, AgentDotsState};

fn agent_dots(theme: &Theme) -> impl IntoElement {
    // [agent-dots]
    div().child(
        AgentDots::new("voice", theme)
            .state(AgentDotsState::Listening)
            .count(4)
            .size(15.0)
            .simulate_listening(true),
    )
    // [/]
}
