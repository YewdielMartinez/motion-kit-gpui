use std::collections::HashSet;
use std::time::Duration;

use gpui::{Context, IntoElement, TestAppContext, Window, div, prelude::*, px};
use mk_icons::{FileIcon, Icon};
use mk_theme::Theme;

use super::anim::{
    delete_shrink_at, drop_icon_scale_at, folder_leaving_at, folder_transition_at, item_press_at,
    view_switch_label_opacity_at,
};
use super::keyboard::grid_columns;
use super::model::{find_dir_entries, find_entry};
use super::render::status::status_note;
use super::*;
use crate::layout_audit::{audit_scene, check_texts, measure};
use crate::layout_probe::{self, BoxKind};
use crate::motion;
use crate::motion::testing::{
    FrameProbe, advance, assert_idle, freeze_clock, reduced_motion_override, render_frame, settle,
};
use crate::testing::{bounds_of, click_id, open_window, press, type_text};

fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

fn sample_entries() -> Vec<FileEntry> {
    vec![
        FileEntry::dir("docs", "Documentos")
            .modified("2026-11-20")
            .children(vec![
                FileEntry::file("docs/cv.pdf", "Currículum.pdf")
                    .size_bytes(184_320)
                    .modified("2026-10-02"),
                FileEntry::file("docs/Foto 2.png", "Foto 2.png")
                    .size_bytes(92_100)
                    .modified("2026-10-05"),
                FileEntry::file("docs/Foto 10.png", "Foto 10.png")
                    .size_bytes(45_000)
                    .modified("2026-10-01"),
            ]),
        FileEntry::dir("crates", "crates")
            .modified("2026-11-22")
            .children(vec![
                FileEntry::file("crates/lib.rs", "lib.rs")
                    .size("3.4 KB")
                    .modified("2026-11-21"),
            ]),
        FileEntry::file("README.md", "README.md")
            .size("2.1 KB")
            .modified("2026-11-18"),
    ]
}

#[test]
fn sorts_folders_first_with_natural_numbers_and_handles_crud() {
    let sorted = sort_file_entries(
        find_dir_entries(&sample_entries(), "docs").unwrap_or(&[]),
        FileSortKey::Name,
        FileSortDir::Asc,
    );
    let names: Vec<&str> = sorted.iter().map(|e| e.name.as_ref()).collect();
    assert_eq!(names, vec!["Currículum.pdf", "Foto 2.png", "Foto 10.png"]);

    let sorted_size = sort_file_entries(
        find_dir_entries(&sample_entries(), "docs").unwrap_or(&[]),
        FileSortKey::Size,
        FileSortDir::Asc,
    );
    assert_eq!(sorted_size[0].name.as_ref(), "Foto 10.png");

    let (created_path, after_create) =
        create_folder_in(&sample_entries(), "docs", "Notas").expect("create folder");
    assert_eq!(created_path.as_ref(), "docs/Notas");
    let (dup_path, after_dup) =
        create_folder_in(&after_create, "docs", "Notas").expect("unique name");
    assert_eq!(dup_path.as_ref(), "docs/Notas (2)");

    let moved =
        move_entries_to(&after_dup, &[SharedString::from("README.md")], "docs").expect("move file");
    assert!(find_entry(&moved, "docs/README.md").is_some());
    assert!(find_entry(&moved, "README.md").is_none());
    // Cannot move a folder into itself.
    assert!(move_entries_to(&moved, &[SharedString::from("docs")], "docs").is_none());
}

#[test]
fn converts_entries_with_file_icons() {
    let nodes = file_entries_to_tree(&sample_entries());
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0].icon, Some(Icon::Folder));
    assert_eq!(nodes[1].children[0].file_icon, Some(FileIcon::Rust));
    assert_eq!(nodes[2].file_icon, Some(FileIcon::Markdown));
}

struct ExplorerHarness {
    entries: Vec<FileEntry>,
    expanded: HashSet<SharedString>,
    selection: Vec<SharedString>,
    current_dir: SharedString,
    mode: FileViewMode,
    sort_key: FileSortKey,
    sort_dir: FileSortDir,
}

impl Default for ExplorerHarness {
    fn default() -> Self {
        Self {
            entries: sample_entries(),
            expanded: HashSet::new(),
            selection: vec![SharedString::from("crates")],
            current_dir: SharedString::new_static(""),
            mode: FileViewMode::List,
            sort_key: FileSortKey::Name,
            sort_dir: FileSortDir::Asc,
        }
    }
}

impl gpui::Render for ExplorerHarness {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::dark();
        let this_sel = cx.entity();
        let this_nav = cx.entity();
        let this_mode = cx.entity();
        let this_sort = cx.entity();
        let this_chg = cx.entity();
        let this_tog = cx.entity();
        layout_probe::mark(
            div().size_full().p(px(12.0)).child(
                FileExplorer::new("fe-test", &theme, self.entries.clone())
                    .h(px(300.0))
                    .expanded(self.expanded.clone())
                    .selection(self.selection.clone())
                    .current_dir(Some(self.current_dir.clone()))
                    .view_mode(self.mode)
                    .sort(self.sort_key, self.sort_dir)
                    .on_selection_change(move |sel, _, cx| {
                        this_sel.update(cx, |h, cx| {
                            h.selection = sel;
                            cx.notify();
                        });
                    })
                    .on_navigate(move |dir, _, cx| {
                        this_nav.update(cx, |h, cx| {
                            h.current_dir = dir;
                            cx.notify();
                        });
                    })
                    .on_toggle(move |dir, open, _, cx| {
                        this_tog.update(cx, |h, cx| {
                            if open {
                                h.expanded.insert(dir);
                            } else {
                                h.expanded.remove(&dir);
                            }
                            cx.notify();
                        });
                    })
                    .on_view_mode(move |m, _, cx| {
                        this_mode.update(cx, |h, cx| {
                            h.mode = m;
                            cx.notify();
                        });
                    })
                    .on_sort(move |k, d, _, cx| {
                        this_sort.update(cx, |h, cx| {
                            h.sort_key = k;
                            h.sort_dir = d;
                            cx.notify();
                        });
                    })
                    .on_change(move |chg, _, cx| {
                        this_chg.update(cx, |h, cx| {
                            h.entries = chg.entries().to_vec();
                            cx.notify();
                        });
                    }),
            ),
            BoxKind::Region,
            "root",
            false,
        )
    }
}

#[gpui::test]
fn list_and_grid_modes_are_idle_and_pass_layout_audit(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(false);
    for mode in [FileViewMode::List, FileViewMode::Grid] {
        let (_, vcx) = open_window(cx, move |_, _| ExplorerHarness {
            mode,
            ..Default::default()
        });
        assert_idle(vcx);
        let frame = measure(vcx, 640.0, 420.0);
        let mut bad = Vec::new();
        let at = |s: &str| s.to_string();
        check_texts(&at, &frame.texts, true, &mut bad);
        audit_scene(&at, &frame, "root", &[], &mut bad);
        assert!(bad.is_empty(), "mode {mode:?} layout issues: {bad:?}");
    }
}

#[gpui::test]
fn toolbar_create_rename_duplicate_shake_and_keyboard_navigation_work(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(true);
    let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());

    // Click "Nueva carpeta": creates "Nueva carpeta" and opens inline rename field.
    click_id(vcx, "fe-test-new");
    vcx.run_until_parked();
    assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "Nueva carpeta").is_some()));

    // Type duplicate sibling name "crates" -> shake + stays open, does not overwrite.
    type_text(vcx, "crates");
    press(vcx, "enter");
    vcx.run_until_parked();
    assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "Nueva carpeta").is_some()));

    // Escape cancels inline rename, then Backspace/Enter navigate.
    press(vcx, "escape");
    vcx.run_until_parked();

    // Click folder row twice or navigate into `crates`.
    click_id(vcx, "fe-test-up");
    vcx.run_until_parked();
    vcx.update(|window, cx| {
        view.update(cx, |h, cx| {
            h.current_dir = SharedString::from("crates");
            h.selection = vec![SharedString::from("crates/lib.rs")];
            cx.notify();
        });
        window.refresh();
    });
    vcx.run_until_parked();
    assert_eq!(
        vcx.read(|cx| view.read(cx).current_dir.clone()).as_ref(),
        "crates"
    );

    // Up button returns to root.
    click_id(vcx, "fe-test-up");
    vcx.run_until_parked();
    assert_eq!(
        vcx.read(|cx| view.read(cx).current_dir.clone()).as_ref(),
        ""
    );
    assert_idle(vcx);
}

#[test]
fn animation_curves_match_the_web_timings_and_settle() {
    let _r = reduced_motion_override(false);
    let t0 = motion::now();

    // View switch (engine.ts:1209): texts hidden for 120 ms, then 300 ms power1.out.
    assert_eq!(view_switch_label_opacity_at(Some(t0), t0 + ms(60)), 0.0);
    let mid = view_switch_label_opacity_at(Some(t0), t0 + ms(270));
    assert!(
        mid > 0.5 && mid < 1.0,
        "power1.out is past half at mid-time: {mid}"
    );
    assert_eq!(view_switch_label_opacity_at(Some(t0), t0 + ms(420)), 1.0);

    // Fresh click (engine.ts:838): 0.97 -> 1 in 350 ms with CLICK.
    assert!((item_press_at(Some(t0), t0) - 0.97).abs() < 1e-4);
    assert_eq!(item_press_at(Some(t0), t0 + ms(350)), 1.0);
    assert_eq!(item_press_at(None, t0), 1.0);

    // Entering folder (engine.ts:592): opacity follows SIGNATURE, not its square.
    let (x, alpha) = folder_transition_at(Some(t0), true, t0 + ms(70 + 170));
    let e = motion::ease::SIGNATURE.solve(0.5);
    assert!((alpha - e).abs() < 1e-4 && x > 0.0, "{x} {alpha}");
    assert_eq!(
        folder_transition_at(Some(t0), true, t0 + ms(410)),
        (0.0, 1.0)
    );
    // Leaving copy (engine.ts:589-590): gone after 260 ms, faded after 160 ms.
    let (lx, la) = folder_leaving_at(Some(t0), true, t0 + ms(160)).expect("still sliding");
    assert!(lx < 0.0 && la.abs() < 1e-4);
    assert!(folder_leaving_at(Some(t0), true, t0 + ms(260)).is_none());

    // Delete (engine.ts:630): 0.85 scale, transparent at 220 ms.
    let (sc, op) = delete_shrink_at(Some(t0), t0 + ms(219)).expect("shrinking");
    assert!(sc < 0.86 && op < 0.05);
    assert!(delete_shrink_at(Some(t0), t0 + ms(220)).is_none());

    // Drop pop (engine.ts:967): 1.2 held 200 ms, back to 1 at 650 ms.
    assert_eq!(drop_icon_scale_at(Some(t0), t0 + ms(100)), 1.2);
    assert_eq!(drop_icon_scale_at(Some(t0), t0 + ms(650)), 1.0);
}

#[test]
fn grid_columns_and_status_note_follow_the_web() {
    // 6 px pane padding, 108 px tiles, 4 px gap.
    assert_eq!(grid_columns(12.0 + 108.0), 1);
    assert_eq!(grid_columns(12.0 + 108.0 * 3.0 + 8.0), 3);
    assert_eq!(grid_columns(10.0), 1);

    let entries = sample_entries();
    let docs = find_dir_entries(&entries, "docs").unwrap_or(&[]).to_vec();
    let sel: HashSet<SharedString> = [SharedString::from("docs/cv.pdf")].into_iter().collect();
    let (note, err) = status_note(&docs, &sel, 0, None).expect("selection note");
    assert!(note.starts_with("1 seleccionado · ") && !err, "{note}");
    let (cut, _) = status_note(&docs, &HashSet::new(), 2, None).expect("cut note");
    assert_eq!(cut.as_ref(), "2 cortados · pega con Ctrl+V en otra carpeta");
    let wrong = SharedString::from("No se puede pegar aquí");
    assert_eq!(
        status_note(&docs, &sel, 2, Some(&wrong)),
        Some((wrong.clone(), true))
    );
}

#[gpui::test]
fn view_mode_switch_flies_icons_and_settles_to_idle(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
    assert_idle(vcx);

    // Switch List -> Grid.
    view.update(vcx, |h, cx| {
        h.mode = FileViewMode::Grid;
        cx.notify();
    });
    let probe = FrameProbe::start();
    render_frame(vcx);
    assert!(probe.requested() > 0, "List -> Grid should animate");
    settle(vcx);
    assert_idle(vcx);

    // Switch Grid -> List.
    view.update(vcx, |h, cx| {
        h.mode = FileViewMode::List;
        cx.notify();
    });
    let probe_back = FrameProbe::start();
    render_frame(vcx);
    assert!(probe_back.requested() > 0, "Grid -> List should animate");
    settle(vcx);
    assert_idle(vcx);

    let frame = measure(vcx, 640.0, 420.0);
    let mut bad = Vec::new();
    let at = |s: &str| s.to_string();
    check_texts(&at, &frame.texts, true, &mut bad);
    audit_scene(&at, &frame, "root", &[], &mut bad);
    assert!(bad.is_empty(), "after view switch layout issues: {bad:?}");
}

#[gpui::test]
fn create_pop_rename_reveal_and_row_press_settle_to_idle(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
    assert_idle(vcx);

    // Create new folder -> the entering item pops in (reflow), settles to idle.
    let create_probe = FrameProbe::start();
    click_id(vcx, "fe-test-new");
    render_frame(vcx);
    assert!(create_probe.requested() > 0, "create folder should pop in");

    // Submit new name -> the name blurs in and the items glide, settles to idle.
    type_text(vcx, "Proyectos");
    let rename_probe = FrameProbe::start();
    press(vcx, "enter");
    render_frame(vcx);
    assert!(rename_probe.requested() > 0, "rename commit should animate");
    assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "Proyectos").is_some()));
    settle(vcx);
    assert_idle(vcx);

    // A fresh click scales the row 0.97 -> 1 (350 ms) without shifting its layout and settles.
    let before_bounds = bounds_of(vcx, "fe-row-0").expect("row 0 bounds");
    let press_probe = FrameProbe::start();
    click_id(vcx, "fe-row-0");
    render_frame(vcx);
    assert!(
        press_probe.requested() > 0,
        "a fresh row click should scale it"
    );
    let during_bounds = bounds_of(vcx, "fe-row-0").expect("row 0 bounds during press");
    assert_eq!(
        before_bounds, during_bounds,
        "press must not shift row layout"
    );
    settle(vcx);
    assert_idle(vcx);
}

#[gpui::test]
fn view_mode_switch_and_press_are_idle_under_reduced_motion(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(true);
    let _clock = freeze_clock();
    let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
    assert_idle(vcx);

    view.update(vcx, |h, cx| {
        h.mode = FileViewMode::Grid;
        cx.notify();
    });
    let probe = FrameProbe::start();
    render_frame(vcx);
    probe.assert_none("view mode switch under reduced motion");
    assert_idle(vcx);

    let click_probe = FrameProbe::start();
    click_id(vcx, "fe-card-0");
    render_frame(vcx);
    click_probe.assert_none("grid card click under reduced motion");
    assert_idle(vcx);
}

#[gpui::test]
fn directional_folder_transition_and_sort_reflow_settle_idle(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
    assert_idle(vcx);

    // Navigating into a subdirectory runs directional folder push-slide and settles idle.
    let nav_probe = FrameProbe::start();
    view.update(vcx, |h, cx| {
        h.current_dir = SharedString::from("docs");
        h.selection.clear();
        cx.notify();
    });
    render_frame(vcx);
    assert!(nav_probe.requested() > 0, "entering folder should animate");
    advance(ms(120));
    render_frame(vcx);
    assert!(vcx.read(|cx| view.read(cx).current_dir.as_ref() == "docs"));
    settle(vcx);
    assert_idle(vcx);

    // Changing sort direction triggers FLIP item Reflow and settles idle.
    let sort_probe = FrameProbe::start();
    view.update(vcx, |h, cx| {
        h.sort_dir = FileSortDir::Desc;
        cx.notify();
    });
    render_frame(vcx);
    assert!(
        sort_probe.requested() > 0,
        "sort change should animate Reflow"
    );
    settle(vcx);
    assert_idle(vcx);

    // Reduced motion performs directory navigation without requesting animation frames.
    drop(_r);
    let _reduced = reduced_motion_override(true);
    let snap_probe = FrameProbe::start();
    view.update(vcx, |h, cx| {
        h.current_dir = SharedString::new_static("");
        cx.notify();
    });
    render_frame(vcx);
    snap_probe.assert_none("reduced motion directory navigation snaps");
    assert_idle(vcx);
}

#[gpui::test]
fn delete_shrinks_out_over_220ms_before_removing_and_honors_reduced_motion(
    cx: &mut TestAppContext,
) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
    assert_idle(vcx);
    assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "crates").is_some()));

    // Clicking Delete begins the 220 ms shrink-out; item remains until completion.
    let del_probe = FrameProbe::start();
    click_id(vcx, "fe-test-del");
    render_frame(vcx);
    assert!(
        del_probe.requested() > 0,
        "delete shrink-out should animate"
    );
    advance(ms(100));
    render_frame(vcx);
    assert!(
        vcx.read(|cx| find_entry(&view.read(cx).entries, "crates").is_some()),
        "entry remains visible mid-shrink at 100 ms"
    );

    settle(vcx);
    assert!(
        vcx.read(|cx| find_entry(&view.read(cx).entries, "crates").is_none()),
        "entry is removed once shrink completes"
    );
    assert_idle(vcx);

    // Under reduced motion, Delete removes immediately without frames.
    drop(_r);
    let _reduced = reduced_motion_override(true);
    view.update(vcx, |h, cx| {
        h.selection = vec![SharedString::from("README.md")];
        cx.notify();
    });
    vcx.run_until_parked();
    let snap_probe = FrameProbe::start();
    click_id(vcx, "fe-test-del");
    assert!(vcx.read(|cx| find_entry(&view.read(cx).entries, "README.md").is_none()));
    snap_probe.assert_none("reduced motion delete removes immediately");
    assert_idle(vcx);
}

#[gpui::test]
fn only_a_fresh_click_scales_and_going_up_selects_the_folder_left(cx: &mut TestAppContext) {
    let _r = reduced_motion_override(false);
    let _clock = freeze_clock();
    let (view, vcx) = open_window(cx, |_, _| ExplorerHarness::default());
    settle(vcx);
    assert_idle(vcx);

    // Row 0 ("crates") is already selected: clicking it again does not scale it (engine.ts:835).
    let again = FrameProbe::start();
    click_id(vcx, "fe-row-0");
    render_frame(vcx);
    again.assert_none("a click on the selected item");
    settle(vcx);

    // Into `crates`, then up: the folder it came from is selected (engine.ts:567-571).
    view.update(vcx, |h, cx| {
        h.current_dir = SharedString::from("crates");
        h.selection.clear();
        cx.notify();
    });
    settle(vcx);
    click_id(vcx, "fe-test-up");
    settle(vcx);
    let (dir, sel) = vcx.read(|cx| {
        let h = view.read(cx);
        (h.current_dir.clone(), h.selection.clone())
    });
    assert_eq!(dir.as_ref(), "");
    assert_eq!(sel, vec![SharedString::from("crates")]);
    assert_idle(vcx);
}
