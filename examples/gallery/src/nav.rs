//! The page tree of the gallery: sections and a `Page` handle into the registry. The list of pages
//! (ids, titles, order) lives in `pages/registry.rs`; nothing here changes when a page is added.

use crate::i18n::Lang;
use crate::pages::registry::{PageDef, REGISTRY};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Foundations,
    Icons,
    Components,
    Panels,
}

impl Section {
    /// Sidebar order. The registry lists its pages in this same order.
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

/// A page of the gallery: an index into [`REGISTRY`] (cheap to copy and compare).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page(usize);

impl Page {
    /// The first page of the registry (the one the gallery opens on).
    pub const FIRST: Page = Page(0);

    /// Every page, in registry order.
    pub fn all() -> impl Iterator<Item = Page> {
        (0..REGISTRY.len()).map(Page)
    }

    pub fn def(self) -> &'static PageDef {
        &REGISTRY[self.0]
    }

    /// The `--page` value.
    pub fn id(self) -> &'static str {
        self.def().id
    }

    /// Accepts the id or any alias, case-insensitively.
    pub fn from_id(id: &str) -> Option<Page> {
        let id = id.trim().to_ascii_lowercase();
        Page::all().find(|p| p.id() == id || p.def().aliases.contains(&id.as_str()))
    }

    pub fn section(self) -> Section {
        self.def().section
    }

    /// Sidebar label and page title (component pages keep the type name in both languages).
    pub fn label(self, l: Lang) -> &'static str {
        let (es, en) = self.def().title;
        l.t(es, en)
    }

    pub fn next(self) -> Page {
        Page((self.0 + 1) % REGISTRY.len())
    }

    pub fn prev(self) -> Page {
        Page((self.0 + REGISTRY.len() - 1) % REGISTRY.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_are_unique() {
        for p in Page::all() {
            assert_eq!(Page::from_id(p.id()), Some(p));
            for alias in p.def().aliases {
                assert_eq!(Page::from_id(alias), Some(p), "alias {alias}");
            }
        }
        let mut ids: Vec<_> = Page::all().map(|p| p.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), REGISTRY.len());
        assert_eq!(Page::from_id("Colors"), Page::from_id("colores"));
        assert!(Page::from_id("colores").is_some());
        assert_eq!(Page::from_id("nope"), None);
    }

    /// Aliases never shadow an id or another page's alias.
    #[test]
    fn aliases_are_unambiguous() {
        let mut names: Vec<&str> = Vec::new();
        for def in REGISTRY {
            names.push(def.id);
            names.extend(def.aliases.iter().copied());
        }
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "an id or alias is repeated");
    }

    /// The registry is grouped by section in sidebar order, so Alt+Up/Down follows the sidebar.
    #[test]
    fn registry_is_grouped_in_section_order() {
        let rank = |s: Section| {
            Section::ALL
                .iter()
                .position(|x| *x == s)
                .unwrap_or(usize::MAX)
        };
        let ranks: Vec<_> = REGISTRY.iter().map(|d| rank(d.section)).collect();
        assert!(
            ranks.windows(2).all(|w| w[0] <= w[1]),
            "pages out of section order"
        );
    }

    #[test]
    fn next_and_prev_wrap() {
        let last = Page(REGISTRY.len() - 1);
        assert_eq!(last.next(), Page::FIRST);
        assert_eq!(Page::FIRST.prev(), last);
    }
}
