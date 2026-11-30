//! The page tree of the gallery: sections, ids (the `--page` values) and sidebar labels.

use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Foundations,
    Icons,
    Components,
    Panels,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Foundations,
        Section::Icons,
        Section::Components,
        Section::Panels,
    ];

    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Section::Foundations => l.t("Fundamentos", "Foundations"),
            Section::Icons => l.t("Iconos", "Icons"),
            Section::Components => l.t("Componentes", "Components"),
            Section::Panels => l.t("Paneles", "Panels"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Colors,
    Typography,
    Spacing,
    Radii,
    Motion,
    Icons,
    Button,
    ActionButton,
    Pill,
    IconButton,
    Segmented,
    Toggle,
    Slider,
    Swatch,
    Checkbox,
    Select,
    TextField,
    Tooltip,
    Popover,
    List,
    SettingRow,
    Card,
    Meter,
    Status,
    EmptyState,
    DropZone,
    FocusCard,
    SelectableText,
    Panels,
}

impl Page {
    pub const ALL: [Page; 29] = [
        Page::Colors,
        Page::Typography,
        Page::Spacing,
        Page::Radii,
        Page::Motion,
        Page::Icons,
        Page::Button,
        Page::ActionButton,
        Page::Pill,
        Page::IconButton,
        Page::Segmented,
        Page::Toggle,
        Page::Slider,
        Page::Swatch,
        Page::Checkbox,
        Page::Select,
        Page::TextField,
        Page::Tooltip,
        Page::Popover,
        Page::List,
        Page::SettingRow,
        Page::Card,
        Page::Meter,
        Page::Status,
        Page::EmptyState,
        Page::DropZone,
        Page::FocusCard,
        Page::SelectableText,
        Page::Panels,
    ];

    /// The `--page` value.
    pub fn id(self) -> &'static str {
        match self {
            Page::Colors => "colores",
            Page::Typography => "tipografia",
            Page::Spacing => "espaciado",
            Page::Radii => "radios",
            Page::Motion => "movimiento",
            Page::Icons => "iconos",
            Page::Button => "button",
            Page::ActionButton => "action-button",
            Page::Pill => "pill",
            Page::IconButton => "icon-button",
            Page::Segmented => "segmented-control",
            Page::Toggle => "toggle",
            Page::Slider => "slider",
            Page::Swatch => "swatch",
            Page::Checkbox => "checkbox",
            Page::Select => "select",
            Page::TextField => "text-field",
            Page::Tooltip => "tooltip",
            Page::Popover => "popover",
            Page::List => "list",
            Page::SettingRow => "setting-row",
            Page::Card => "card",
            Page::Meter => "meter",
            Page::Status => "status",
            Page::EmptyState => "empty-state",
            Page::DropZone => "drop-zone",
            Page::FocusCard => "focus-card",
            Page::SelectableText => "selectable-text",
            Page::Panels => "paneles",
        }
    }

    pub fn from_id(id: &str) -> Option<Page> {
        let id = id.trim().to_ascii_lowercase();
        let alias = match id.as_str() {
            "colors" | "colours" => "colores",
            "typography" => "tipografia",
            "spacing" => "espaciado",
            "radii" => "radios",
            "motion" => "movimiento",
            "icons" => "iconos",
            "panels" => "paneles",
            "textfield" | "textarea" | "text-area" => "text-field",
            "segmented" => "segmented-control",
            other => other,
        };
        Page::ALL.into_iter().find(|p| p.id() == alias)
    }

    pub fn section(self) -> Section {
        match self {
            Page::Colors | Page::Typography | Page::Spacing | Page::Radii | Page::Motion => {
                Section::Foundations
            }
            Page::Icons => Section::Icons,
            Page::Panels => Section::Panels,
            _ => Section::Components,
        }
    }

    /// Sidebar label (component pages keep the type name in both languages).
    pub fn label(self, l: Lang) -> &'static str {
        match self {
            Page::Colors => l.t("Colores", "Colors"),
            Page::Typography => l.t("Tipografía", "Typography"),
            Page::Spacing => l.t("Espaciado", "Spacing"),
            Page::Radii => l.t("Radios", "Radii"),
            Page::Motion => l.t("Movimiento", "Motion"),
            Page::Icons => "Icon · FileIcon",
            Page::Button => "Button",
            Page::ActionButton => "ActionButton",
            Page::Pill => "Pill",
            Page::IconButton => "IconButton",
            Page::Segmented => "SegmentedControl",
            Page::Toggle => "Toggle",
            Page::Slider => "Slider",
            Page::Swatch => "SwatchRow",
            Page::Checkbox => "Checkbox · Radio",
            Page::Select => "Select",
            Page::TextField => "TextField · TextArea",
            Page::Tooltip => "Tooltip",
            Page::Popover => "Popover",
            Page::List => "ListRow · VirtualList",
            Page::SettingRow => "SettingRow",
            Page::Card => "Card · SectionLabel",
            Page::Meter => "DitherMeter",
            Page::Status => "StatusGlyph · Spinner",
            Page::EmptyState => "EmptyState",
            Page::DropZone => "DropZone",
            Page::FocusCard => "FocusCard",
            Page::SelectableText => "SelectableText",
            Page::Panels => l.t("Zonas y pestañas", "Zones and tabs"),
        }
    }

    pub fn index(self) -> usize {
        Page::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    pub fn next(self) -> Page {
        Page::ALL[(self.index() + 1) % Page::ALL.len()]
    }

    pub fn prev(self) -> Page {
        Page::ALL[(self.index() + Page::ALL.len() - 1) % Page::ALL.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_are_unique() {
        for p in Page::ALL {
            assert_eq!(Page::from_id(p.id()), Some(p));
        }
        let mut ids: Vec<_> = Page::ALL.iter().map(|p| p.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Page::ALL.len());
        assert_eq!(Page::from_id("Colors"), Some(Page::Colors));
        assert_eq!(Page::from_id("nope"), None);
    }

    #[test]
    fn next_and_prev_wrap() {
        assert_eq!(Page::Panels.next(), Page::Colors);
        assert_eq!(Page::Colors.prev(), Page::Panels);
    }
}
