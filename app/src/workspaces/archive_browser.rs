//! Shared NSH archive browser. The workspace supplies its folder tree, columns,
//! inspector and commands. Formats keep their own document and selection keys.
mod clicks;
pub(super) mod entry;
pub(crate) mod preview;
mod selection;
pub(super) mod tree;

pub(super) use clicks::Clicks;
pub(super) use selection::{SelectionList, SelectionStore};

use lawnforge_browser::{BrowserSort, BrowserSortKey};
use nsh_base::CheckboxElement;
use nsh_core::{LiveRegion, element::IntoChild, prelude::*};

use crate::file_io::Tone;
use crate::ui::{
    Palette, button, expressive, form, icon, icons, label, list::live_rows, panels, studio,
    workspace as ui,
};

pub(super) const ROW_HEIGHT: f32 = 56.0;
const TILE_PITCH: f32 = 116.0;
const TILE_GAP: f32 = 6.0;
const ENTRY_INSET: f32 = 7.0;

pub(super) fn tile_columns(width: f32) -> usize {
    ((width / 158.0) as usize).clamp(2, 8)
}

pub(super) fn row_pitch(tiles: bool) -> f32 {
    if tiles { TILE_PITCH } else { ROW_HEIGHT }
}

pub(super) fn entries() -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .px(px(ENTRY_INSET))
        .py(px(5.0))
}

/// Render only visible rows. The selection model retains every filtered item.
pub(super) fn entry_rows(
    len: impl Fn() -> usize + Copy + 'static,
    columns: usize,
    tiles: bool,
    render: impl Fn(usize) -> View + Clone + 'static,
) -> List {
    if !tiles {
        return live_rows(len, ROW_HEIGHT, render);
    }
    live_rows(
        move || len().div_ceil(columns),
        TILE_PITCH,
        move |position| {
            let start = position * columns;
            let end = (start + columns).min(len());
            view()
                .h_full()
                .min_w(px(0.0))
                .grid()
                .grid_cols(columns as u16)
                .grid_template_rows("minmax(0px,1fr)")
                .gap(px(TILE_GAP))
                .pb(px(TILE_GAP))
                .children((start..end).map(&render))
        },
    )
}

#[derive(Clone, Copy)]
pub(super) struct Panes {
    pub left: panels::Splitter,
    pub right: panels::Splitter,
    pub center: Memo<f32>,
}

impl Panes {
    pub fn new(
        keys: [&'static str; 2],
        area: panels::Frame,
        center_min: impl Fn(f32) -> f32 + 'static,
        folders: impl Fn(f32) -> bool + 'static,
        details: impl Fn(f32) -> bool + 'static,
    ) -> Self {
        let tree = panels::Panel::new(keys[0], 174.0, 480.0);
        let info = panels::Panel::new(keys[1], 238.0, 570.0);
        let width = area.width;
        let layout = area.layout(
            center_min,
            move |w| folders(w).then(|| tree.request((w * 0.18).min(340.0))),
            move |w| details(w).then(|| info.request((w * 0.24).min(410.0))),
        );
        let left = layout.left(tree);
        let right = layout.right(info);
        let center = computed(move || (width.get() - left.space() - right.space()).max(0.0));
        Self {
            left,
            right,
            center,
        }
    }

    pub fn entry_width(self) -> f32 {
        (self.center.get() - 2.0 * ENTRY_INSET).max(0.0)
    }

    pub fn body<M>(
        self,
        p: Palette,
        splitters: [&'static str; 2],
        tree: impl IntoChild<M>,
        table: impl IntoElement,
        inspector: impl IntoElement,
    ) -> View {
        view()
            .flex_row()
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .overflow_hidden()
            .child(tree)
            .child(self.left.divider(p, splitters[0]))
            .child(table)
            .child(self.right.divider(p, splitters[1]))
            .child(inspector)
    }
}

pub(super) fn heading(p: Palette, id: &'static str) -> View {
    studio::surface(p)
        .test_id(id)
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(14.0))
        .py(px(11.0))
        .flex_shrink_0()
}

pub(super) fn panel_title(
    p: Palette,
    caption: impl Into<SharedString>,
    glyph: &'static str,
) -> View {
    view()
        .flex_row()
        .h(px(56.0))
        .items_center()
        .gap(px(6.0))
        .px(px(14.0))
        .flex_shrink_0()
        .test_id("archive-panel-heading")
        .child(studio::heading(p, glyph, caption).flex_1())
}

pub(super) fn status_surface(p: Palette) -> View {
    view()
        .flex_shrink_0()
        .min_w(px(0.0))
        .px(px(12.0))
        .rounded(px(14.0))
        .bg(rgb(p.status_surface()))
}

/// Status and action rows need separate hit targets. Keep routine messages
/// quiet and distinguish processing, warnings and failures with an icon.
pub(super) fn notice(p: Palette, message: String, tone: Tone, busy: bool) -> View {
    let (mark, ink) = match tone {
        Tone::Normal => (p.accent_text, p.muted),
        Tone::Warning => (p.warning, p.warning),
        Tone::Error => (p.error, p.error),
    };
    view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .gap(px(8.0))
        .tooltip(crate::ui::tooltip(message.clone()))
        .role(if tone == Tone::Error {
            AccessibilityRole::Alert
        } else {
            AccessibilityRole::Summary
        })
        .accessibility_live_region(|| LiveRegion::Polite)
        .child(ui::notice_mark(mark, tone, busy))
        .child(
            label(message, 12.0, 510, ink)
                .flex_1()
                .line_height(px(16.0))
                .number_of_lines(2),
        )
}

pub(super) fn table(p: Palette, id: &'static str) -> View {
    studio::surface(p).test_id(id).flex_1().overflow_hidden()
}

pub(super) fn search(
    p: Palette,
    title: String,
    query: Signal<String>,
    changed: impl Fn() + Copy + 'static,
    focus: ElementRef,
    configure: impl FnOnce(Input) -> Input,
) -> View {
    let field = form::bound_input(p, title, query, changed).role(AccessibilityRole::Search);
    form::search_box(p, focus, configure(field))
        .pr(px(8.0))
        .child(when(
            move || query.with(|text| !text.is_empty()),
            move || {
                studio::icon_action(
                    p,
                    nsh_core::t!("archive-clear-search"),
                    icons::CLOSE,
                    move || {
                        batch(|| {
                            query.set(String::new());
                            changed();
                        });
                        focus.focus();
                    },
                )
                .test_id("archive-clear-search")
                .size(px(24.0))
            },
        ))
}

pub(super) fn file_badge(glyph: &'static str, ink: u32, tint: Rgba) -> View {
    view()
        .size(px(36.0))
        .rounded(px(11.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .bg(tint)
        .child(icon(glyph, ink, 19.0))
}

pub(super) fn tile_check(checkbox: CheckboxElement) -> CheckboxElement {
    let inset = px(if is_desktop() { 9.0 } else { 0.0 });
    checkbox.absolute().top(inset).left(inset)
}

pub(super) fn name_cell(
    checkbox: Option<CheckboxElement>,
    badge: View,
    title: Text,
    subtitle: Option<Text>,
    narrow: bool,
) -> View {
    view()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(if narrow { 6.0 } else { 10.0 }))
        .child(checkbox)
        .child(badge.style_when(
            move || narrow && window().width.0 <= if is_desktop() { 380.0 } else { 450.0 },
            |s| s.hidden(),
        ))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(title.truncate())
                .child(subtitle.map(|text| text.truncate())),
        )
}

pub(super) fn columns(tracks: &'static str) -> View {
    view()
        .grid()
        .grid_template_columns(SharedString::from(tracks))
        .grid_template_rows("minmax(0px, 1fr)")
        .w_full()
        .min_w(px(0.0))
        .items_center()
}

pub(super) fn table_header(row: View, p: Palette, id: &'static str) -> View {
    row.test_id(id)
        .h(px(crate::ui::target_size(37.0) + 1.0))
        .flex_shrink_0()
        .bg(rgb(p.control))
        .border_b_1()
        .border_color(rgb(p.border))
}

pub(super) fn sort_button(
    p: Palette,
    sort: Signal<BrowserSort>,
    title: String,
    key: BrowserSortKey,
    right: bool,
    reset: impl Fn() + 'static,
) -> View {
    let title = SharedString::from(title);
    button(title.clone(), move || {
        sort.update(|sort| *sort = sort.toggled(key));
        reset();
    })
    .h_full()
    .min_w(px(0.0))
    .focusable(true)
    .when(right, |v| v.justify_end())
    .when(!right, |v| v.justify_start())
    .child(dynamic(move || {
        let sort = sort.get();
        let active = sort.key == key;
        let ink = if active { p.accent_text } else { p.muted };
        view()
            .flex_row()
            .min_w(px(0.0))
            .flex_shrink_1()
            .items_center()
            .gap(px(4.0))
            .child(
                label(title.clone(), 11.0, 600, ink)
                    .flex_shrink_1()
                    .truncate(),
            )
            .child(
                label(sort.indicator(key), 11.0, 600, ink)
                    .w(px(10.0))
                    .text_center()
                    .opacity(if active { 1.0 } else { 0.0 }),
            )
    }))
}

pub(super) fn view_switch(
    p: Palette,
    grid: Signal<bool>,
    ids: [&'static str; 2],
    reset: impl Fn() + Copy + 'static,
) -> View {
    let toggle = |value, title, glyph, id| {
        studio::toggle(
            p,
            title,
            glyph,
            move || grid.get() == value,
            move || {
                reset();
                grid.set(value);
            },
        )
        .test_id(id)
        .size(px(crate::ui::target_size(36.0)))
    };
    expressive::pair(
        toggle(false, nsh_core::t!("studio-list"), studio::LIST, ids[0]),
        toggle(true, nsh_core::t!("studio-grid"), studio::GRID, ids[1]),
        crate::ui::target_size(36.0),
    )
}

pub(super) fn row(
    row: View,
    p: Palette,
    selected: impl Fn() -> bool + Clone + 'static,
    tile: bool,
) -> View {
    let hover = selected.clone();
    let border = selected.clone();
    row.focusable(true)
        .rounded(px(if tile { 16.0 } else { 14.0 }))
        .border_1()
        .border_color(move || {
            if border() {
                rgb(p.accent).alpha(0.28)
            } else {
                rgba(0)
            }
        })
        .cursor(Cursor::Pointer)
        .focus_visible(move |style| {
            style
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(p.accent_text))
        })
        .bg(move || {
            if selected() {
                rgb(p.accent_soft)
            } else if tile {
                rgb(p.background)
            } else {
                rgba(0)
            }
        })
        .hover(move |style| {
            style.bg(move || {
                rgb(if hover() {
                    p.accent_soft
                } else {
                    p.control_hover
                })
            })
        })
}

pub(super) fn hero(
    palette: Palette,
    glyph: &'static str,
    title: &str,
    description: String,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .mb(px(3.0))
        .child(ui::badge(palette, glyph, 39.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(label(title.to_owned(), 15.0, 640, palette.ink).number_of_lines(1))
                .child(label(description, 11.0, 540, palette.muted).number_of_lines(1)),
        )
}

/// Show the selected paths separately from the number of entries they expand to.
/// The preview stays bounded even for Select All on a large catalog.
pub(super) fn selection_summary(
    p: Palette,
    selected: usize,
    entries: usize,
    size: Option<u64>,
    paths: impl Iterator<Item = (String, bool)>,
) -> View {
    const LIMIT: usize = 5;
    let title = nsh_core::t!("archive-selected", count = selected);
    let detail = nsh_core::t!(
        "archive-selection-size",
        count = entries,
        size = size.map_or_else(|| "—".into(), ui::units)
    );
    let paths = paths.take(LIMIT).map(|(path, folder)| {
        view()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(icon(
                if folder { ui::FOLDER } else { ui::FILE },
                p.accent_text,
                16.0,
            ))
            .child(label(path, 12.0, 520, p.ink).min_w(px(0.0)).truncate())
    });
    view()
        .test_id("archive-multi-inspector")
        .gap(px(12.0))
        .child(hero(p, studio::LIST, &title, detail))
        .child(
            view()
                .bg(rgb(p.control))
                .rounded(px(16.0))
                .p(px(12.0))
                .gap(px(10.0))
                .children(paths)
                .child(
                    (selected > LIMIT)
                        .then(|| label(format!("+{}", selected - LIMIT), 11.0, 600, p.muted)),
                ),
        )
}
