//! Snippets of the `panels` page (compile-checked; see `snippets/mod.rs`).

use gpui::{AnyView, App, Context, SharedString, Window, div, prelude::*};
use mk_panels::{PanelCtx, PanelId, PanelProvider, PanelRegistry, PanelZone, WidthClass};
use mk_ui::{Icon};

// [panels]
struct Outline {
    ctx: PanelCtx,
}

impl Render for Outline {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let compact = self.ctx.width_class == WidthClass::Compact;
        div().child(if compact {
            "3 símbolos"
        } else {
            "fn main · struct App · impl Render"
        })
    }
}

struct OutlineProvider;

impl PanelProvider for OutlineProvider {
    fn id(&self) -> PanelId {
        PanelId::new("outline")
    }
    fn title(&self) -> SharedString {
        "Esquema".into()
    }
    fn icon(&self) -> Icon {
        Icon::Map
    }
    fn allowed_zones(&self) -> &'static [PanelZone] {
        &[PanelZone::Right, PanelZone::Sidebar]
    }
    fn build(&self, ctx: PanelCtx, _window: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| Outline { ctx }).into()
    }
}

fn register(cx: &mut App) {
    let mut registry = PanelRegistry::default();
    registry.register(OutlineProvider);
    cx.set_global(registry);
}
// [/]
