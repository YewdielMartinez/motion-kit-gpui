//! Snippets of the `tag-input` page (compile-checked; see `snippets/mod.rs`).

use gpui::{Context, Entity, prelude::*};
use mk_theme::Theme;
use mk_ui::TagInput;

use super::Settings;

fn tag_input(theme: Theme, cx: &mut Context<Settings>) -> Entity<TagInput> {
    // [tag-input]
    let tags = cx.new(|cx| {
        TagInput::new("tags", theme, cx)
            .suggestions(["rust", "gpui", "motion-kit", "desktop"])
            .value(["rust"])
            .max(6)
            .width(320.0)
    });
    // [/]
    tags
}
