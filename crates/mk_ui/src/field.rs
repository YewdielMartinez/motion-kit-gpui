//! [`Field`]: form field wrapper providing a label, optional required indicator, helper hint,
//! error message and disabled opacity around any input control.

use gpui::{
    AnyElement, App, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, px,
};
use mk_theme::{Theme, tokens::type_scale};

use crate::DISABLED_OPACITY;

/// Form field wrapper matching `.mk-field` from the web kit: `LABEL_MEDIUM` muted label (with an
/// optional `error`-coloured `*` when required), the wrapped control, and a `BODY_SMALL` helper or
/// error line below.
///
/// When wrapping a [`TextField`](crate::TextField), prefer [`TextField::set_invalid`](crate::TextField::set_invalid)
/// on the input and [`Field::error`] on the wrapper so the error message appears once below the
/// field.
///
/// ```ignore
/// Field::new("preset-name", &theme, name_field.clone())
///     .label("Preset name")
///     .hint("Visible in the command palette.")
///     .required(true)
///     .error(error_msg)
/// ```
#[derive(IntoElement)]
pub struct Field {
    id: SharedString,
    theme: Theme,
    control: AnyElement,
    label: Option<SharedString>,
    hint: Option<SharedString>,
    error: Option<SharedString>,
    invalid: bool,
    required: bool,
    disabled: bool,
}

impl Field {
    /// Creates a new form field wrapper around `control`.
    pub fn new(id: impl Into<SharedString>, theme: &Theme, control: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            theme: *theme,
            control: control.into_any_element(),
            label: None,
            hint: None,
            error: None,
            invalid: false,
            required: false,
            disabled: false,
        }
    }

    /// Sets the field label (`LABEL_MEDIUM`, `c.muted`).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the helper text shown under the control when no error is present (`BODY_SMALL`, `c.muted`).
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Sets the error message shown under the control in `c.error` (`BODY_SMALL`), overriding [`Field::hint`].
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// Marks the field as invalid even when no error message is shown: the hint turns `error`.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Shows a subtle `*` in `c.error` next to the label.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Dims the entire field wrapper with [`DISABLED_OPACITY`].
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Returns `true` when either [`Field::invalid`] is set or [`Field::error`] is `Some`.
    pub fn is_invalid(&self) -> bool {
        self.invalid || self.error.is_some()
    }
}

impl RenderOnce for Field {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let c = self.theme.colors;
        let ty = self.theme.typography;
        let label_ts = type_scale::LABEL_MEDIUM;
        let body_ts = type_scale::BODY_SMALL;
        // An invalid field paints its hint in `error` too (`.mk-field:has([aria-invalid]) .mk-field__hint`,
        // `field.css:115-116`).
        let hint_color = if self.invalid { c.error } else { c.muted };
        let message = self
            .error
            .map(|e| (e, c.error))
            .or_else(|| self.hint.map(|h| (h, hint_color)));

        div()
            .id(ElementId::from(self.id))
            .w_full()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .when(self.disabled, |d| d.opacity(DISABLED_OPACITY))
            .when_some(self.label, |d, label| {
                d.child(
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .font_family(ty.ui_family)
                        .text_size(px(label_ts.size))
                        .line_height(px(label_ts.line_height))
                        .font_weight(label_ts.font_weight())
                        .text_color(c.muted)
                        .child(div().min_w(px(0.0)).flex_shrink().child(label))
                        .when(self.required, |row| {
                            row.child(
                                div()
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .text_color(c.error)
                                    .child("*"),
                            )
                        }),
                )
            })
            .child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .flex()
                    .flex_row()
                    .child(self.control),
            )
            .when_some(message, |d, (text, color)| {
                d.child(
                    div()
                        .w_full()
                        .min_w(px(0.0))
                        .font_family(ty.ui_family)
                        .text_size(px(body_ts.size))
                        .line_height(px(body_ts.line_height))
                        .font_weight(body_ts.font_weight())
                        .text_color(color)
                        .child(text),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Entity, IntoElement, Render, TestAppContext, Window, div, prelude::*, px};
    use mk_theme::Theme;

    use super::Field;
    use crate::TextField;
    use crate::layout_audit::{audit_scene, check_texts, measure};
    use crate::layout_probe::{BoxKind, mark};
    use crate::testing;

    struct Host {
        theme: Theme,
        input: Entity<TextField>,
        area: Entity<TextField>,
        error: Option<&'static str>,
        disabled: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let root = div()
                .w(px(300.0))
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    Field::new("f-single", &self.theme, self.input.clone())
                        .label("Nombre del perfil")
                        .hint("Usa letras, números o guiones para identificar este perfil.")
                        .required(true)
                        .error(self.error)
                        .disabled(self.disabled),
                )
                .child(
                    Field::new("f-area", &self.theme, self.area.clone())
                        .label("Notas de la versión")
                        .hint("Se mostrará al publicar el cambio en el registro.")
                        .invalid(self.error.is_some()),
                );
            mark(root, BoxKind::Region, "field-host", false)
        }
    }

    #[gpui::test]
    fn field_wraps_single_and_area_without_layout_issues(cx: &mut TestAppContext) {
        let (_view, vcx) = testing::open_window(cx, |_, cx| Host {
            theme: Theme::dark(),
            input: cx.new(|cx| TextField::new(Theme::dark(), cx).placeholder("default")),
            area: cx.new(|cx| {
                TextField::area(Theme::dark(), cx)
                    .lines(2, 4)
                    .placeholder("Escribe una nota")
            }),
            error: Some("Este nombre ya existe en el proyecto actual."),
            disabled: false,
        });

        for width in [240.0_f32, 340.0, 560.0] {
            let frame = measure(vcx, width, 400.0);
            let mut bad = Vec::new();
            let at = |what: &str| format!("w={width} {what}");
            check_texts(&at, &frame.texts, true, &mut bad);
            audit_scene(&at, &frame, "field-host", &["field-host"], &mut bad);
            assert!(bad.is_empty(), "layout errors at {width}: {bad:?}");
        }
    }

    #[test]
    fn field_is_invalid_tracks_error_or_flag() {
        let t = Theme::dark();
        let f = Field::new("a", &t, div());
        assert!(!f.is_invalid());
        assert!(Field::new("b", &t, div()).invalid(true).is_invalid());
        assert!(Field::new("c", &t, div()).error(Some("bad")).is_invalid());
    }
}
