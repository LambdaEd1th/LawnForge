//! Presentation shared by NSH trees and the virtual fallback for large catalogs.
use nsh_core::prelude::*;

use crate::ui::{Palette, button, icon, label};

pub(crate) const ROW_HEIGHT: f32 = 40.0;

pub(crate) struct DirectoryRow {
    pub name: String,
    pub glyph: &'static str,
    pub depth: usize,
    pub count: Option<usize>,
    pub native: bool,
}

impl DirectoryRow {
    pub fn render(
        self,
        p: Palette,
        active: impl Fn() -> bool + Clone + 'static,
        navigate: impl Fn() + 'static,
        toggle: Option<View>,
    ) -> View {
        let selected = active.clone();
        let name = self.name;
        let folder = button(name.clone(), navigate)
            .when(!self.native, |v| {
                v.role(AccessibilityRole::TreeItem)
                    .accessibility_state(move || AccessibilityState {
                        selected: selected(),
                        ..Default::default()
                    })
            })
            .min_w(px(0.0))
            .h_full()
            .pl(px(8.0 + 10.0 * self.depth.min(8) as f32))
            .pr(px(if toggle.is_some() { 34.0 } else { 9.0 }))
            .gap(px(7.0))
            .justify_start();
        let ink = active.clone();
        view()
            .test_id("archive-directory-painted-row")
            .relative()
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .child(
                super::row(folder, p, active, false)
                    .rounded(px(11.0))
                    .child(dynamic(move || {
                        let color = if ink() { p.accent_text } else { p.muted };
                        view()
                            .flex_row()
                            .items_center()
                            .min_w(px(0.0))
                            .flex_1()
                            .gap(px(7.0))
                            .child(
                                view()
                                    .test_id("archive-tree-glyph")
                                    .size(px(16.0))
                                    .flex_shrink_0()
                                    .child(icon(self.glyph, color, 16.0)),
                            )
                            .child(label(name.clone(), 12.0, 560, color).truncate())
                    }))
                    .child(self.count.map(|n| {
                        label(n.to_string(), 10.0, 550, p.faint)
                            .tabular_nums()
                            .flex_shrink_0()
                    })),
            )
            .child(toggle)
    }
}

/// The disclosure control changes expansion without navigating to the folder.
pub(crate) fn disclosure(
    p: Palette,
    id: &'static str,
    expanded: impl Fn() -> bool + 'static,
    toggle: impl Fn() + 'static,
) -> View {
    let expanded = computed(expanded);
    button(nsh_core::t!("archive-toggle-folder"), toggle)
        .test_id(id)
        .accessibility_state(move || AccessibilityState {
            expanded: Some(expanded.get()),
            ..Default::default()
        })
        .absolute()
        .right(px(3.0))
        .top(px(5.0))
        .size(px(30.0))
        .rounded(px(10.0))
        .hover(move |s| s.bg(rgb(p.control_hover)))
        .focusable(true)
        .child(dynamic(move || {
            icon(
                if expanded.get() {
                    "m6 9 6 6 6-6"
                } else {
                    "m9 6 6 6-6 6"
                },
                p.muted,
                14.0,
            )
        }))
}
