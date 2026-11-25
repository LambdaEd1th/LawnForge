use nsh_core::prelude::*;
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::pam as tr,
    tab_order::{self, Insertion, TabOrder},
    ui::{Palette, button, icon, label},
    workspaces::pam::workspace::{PamTab, PamWorkspace},
};

const GAP: f32 = 1.0;
const PLUS: &str = "M12 5v14m-7-7h14";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

pub(super) fn strip(state: PamWorkspace, palette: Palette, locale: Locale, width: f32) -> View {
    let tab_width = (width * 0.22).clamp(150.0, 260.0);
    let reorder = TabOrder::new(state.tabs, |tab| tab.id, tab_width, GAP);
    let insertion = reorder.insertion();
    view()
        .test_id("pam-tab-strip")
        .h(px(34.0))
        .px(px(8.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            reorder
                .viewport(
                    scroll()
                        .horizontal()
                        .scrollbar(false)
                        .h_full()
                        .role(AccessibilityRole::Tablist)
                        .label(tr(locale, "animations")),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(GAP))
                        .child(each(
                            state.tabs,
                            |tab| tab.id,
                            move |tab, _| {
                                header(
                                    state,
                                    tab.get_untracked(),
                                    reorder,
                                    insertion,
                                    tab_width,
                                    palette,
                                    locale,
                                )
                            },
                        ))
                        .child(
                            button(tr(locale, "load"), move || state.open(true))
                                .test_id("pam-open-tab")
                                .w(px(32.0))
                                .h(px(32.0))
                                .flex_shrink_0()
                                .focusable(true)
                                .child(icon(PLUS, palette.muted, 14.0)),
                        ),
                ),
        )
}

fn header(
    state: PamWorkspace,
    tab: PamTab,
    reorder: TabOrder<PamTab>,
    insertion: Memo<Option<Insertion>>,
    width: f32,
    palette: Palette,
    locale: Locale,
) -> View {
    let active = move || state.active.get() == Some(tab);
    let name = computed(move || tab.model.with(EditorTab::display_name));
    let dirty = computed(move || tab.model.with(EditorTab::is_dirty));
    let choose = button("", move || {
        if reorder.allows_press(tab.id) {
            state.activate(tab);
        }
    })
    .test_id(&format!("pam-tab-{}", tab.id))
    .role(AccessibilityRole::Tab)
    .label(move || SharedString::from(name.get()))
    .focusable(active)
    .accessibility_state(move || AccessibilityState {
        selected: active(),
        ..Default::default()
    })
    .flex_1()
    .min_w(px(0.0))
    .h_full()
    .pl(px(13.0))
    .pr(px(4.0))
    .justify_start()
    .child(
        view()
            .w(px(6.0))
            .h(px(6.0))
            .flex_shrink_0()
            .rounded_full()
            .bg(move || {
                rgb(if active() || dirty.get() {
                    palette.accent
                } else {
                    palette.faint
                })
            }),
    )
    .child(dynamic(move || {
        let name = if dirty.get() {
            format!("{} •", name.get())
        } else {
            name.get()
        };
        label(
            name,
            11.0,
            700,
            if active() { palette.ink } else { palette.muted },
        )
        .flex_1()
        .number_of_lines(1)
    }));

    view()
        .w(px(width))
        .h(px(33.0))
        .flex_shrink_0()
        .relative()
        .flex_row()
        .items_center()
        .rounded_t(px(10.0))
        .style_when(move || reorder.dragging(tab.id), |style| style.opacity(0.5))
        .bg(move || {
            if active() {
                rgb(palette.control_hover)
            } else {
                rgba(0x00000000)
            }
        })
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .child(reorder.handle(choose, tab.id))
        .child(
            button("", move || state.request_close(tab))
                .label(move || {
                    SharedString::from(format!("{} {}", tr(locale, "close_tab"), name.get()))
                })
                .focusable(true)
                .w(px(26.0))
                .mr(px(3.0))
                .h(px(28.0))
                .flex_shrink_0()
                .child(icon(CLOSE, palette.muted, 12.0)),
        )
        .child(when(active, move || {
            view()
                .absolute()
                .left(px(10.0))
                .right(px(10.0))
                .bottom_0()
                .h(px(2.0))
                .rounded_t(px(2.0))
                .bg(rgb(palette.accent))
                .pointer_events(PointerEvents::None)
        }))
        .child(tab_order::marker(
            insertion,
            tab.id,
            palette,
            "pam-tab-insertion-marker",
        ))
}
