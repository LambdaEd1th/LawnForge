use nsh_core::{RevealOptions, prelude::*};

use crate::{
    i18n::I18n,
    navigation::AppRoute,
    preferences::{self, Preference},
    shell::{
        Shell,
        desk::{self, Sheet},
    },
    tool_registry::{Family, TOOLS, ToolDescriptor},
    ui::{Palette, button, checked, icon, icons, label, mix, workspace},
};

mod art;
mod library_page;
pub(crate) use library_page::page as libraries;

const DEFAULT_SHORTCUTS: &str = "rsb,rton,pam,pak,wem,newton";

fn shortcuts(ids: &str) -> Vec<ToolDescriptor> {
    let mut result = Vec::new();
    for slug in ids.split(',') {
        if let Some(tool) = TOOLS.iter().find(|tool| tool.slug == slug)
            && !result.contains(tool)
        {
            result.push(*tool);
        }
    }
    result
}

/// Keep the user's filter and shortcut order when a workspace is opened.
/// Recent tools are session-only. No source file names are persisted.
#[derive(Clone, Copy)]
pub(crate) struct Dashboard {
    pins: Signal<Vec<ToolDescriptor>>,
    filter: Signal<Option<Family>>,
    reveal_catalog: Stored<bool>,
    editing: Signal<bool>,
    library_query: Signal<String>,
    pub(crate) recent: Signal<Vec<ToolDescriptor>>,
}

impl Dashboard {
    pub(crate) fn new() -> Self {
        let saved = preferences::read(Preference::Shortcuts);
        Self {
            pins: signal(shortcuts(saved.as_deref().unwrap_or(DEFAULT_SHORTCUTS))),
            filter: signal(None),
            reveal_catalog: stored(false),
            editing: signal(false),
            library_query: signal(String::new()),
            recent: signal(Vec::new()),
        }
    }

    pub(crate) fn visit(self, route: AppRoute) {
        self.editing.set(false);
        if let Some(tool) = TOOLS.iter().find(|t| t.route() == route) {
            self.recent.update(|items| {
                items.retain(|t| t != tool);
                items.insert(0, *tool);
            });
        }
    }

    /// Only a breadcrumb link should skip the welcome and recent files.
    pub(crate) fn browse_family(self, family: Family) {
        self.filter.set(Some(family));
        self.reveal_catalog.replace(true);
    }

    fn save(self, tools: Vec<ToolDescriptor>) {
        let slugs = tools.iter().map(|t| t.slug).collect::<Vec<_>>().join(",");
        preferences::save(Preference::Shortcuts, &slugs);
        self.pins.set(tools);
    }

    fn toggle(self, tool: ToolDescriptor) {
        let mut tools = self.pins.get_untracked();
        if let Some(i) = tools.iter().position(|&candidate| candidate == tool) {
            tools.remove(i);
        } else {
            tools.push(tool);
        }
        self.save(tools);
    }
}

pub(crate) fn dashboard(
    shell: Shell,
    p: Palette,
    i18n: &I18n,
    content_width: Memo<f32>,
    viewport_width: Memo<f32>,
) -> impl IntoElement {
    let lang = *i18n;
    let phone = computed(move || viewport_width.get() < 640.0);
    let width = computed(move || {
        (content_width.get() - if phone.get() { 24.0 } else { 40.0 }).clamp(0.0, 1312.0)
    });
    let io = shell.desk.io;
    let state = shell.dashboard;
    let split = computed(move || {
        width.get() >= 896.0
            && !state.editing.get()
            && state.pins.with(|pins| (1..=6).contains(&pins.len()))
    });
    let side = computed(move || {
        if split.get() {
            (width.get() * 0.33).clamp(318.0, 388.0)
        } else {
            width.get()
        }
    });
    let hero = computed(move || {
        if split.get() {
            width.get() - side.get() - 16.0
        } else {
            width.get()
        }
    });
    let small = computed(move || hero.get() < 520.0);
    let sessions_layout = computed(move || {
        let width = width.get();
        let cols = if width < 680.0 {
            1
        } else if width < 980.0 {
            2
        } else {
            3
        };
        (cols, width < 600.0)
    });
    let content = scroll()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .test_id("lawnforge-home-scroll")
        .child(
            view()
                .w(move || px(width.get()))
                .pt(move || px(if phone.get() { 2.0 } else { 8.0 }))
                .pb(px(28.0))
                .gap(px(20.0))
                .child(
                    view()
                        .gap(px(16.0))
                        .style_when(move || split.get(), |s| s.flex_row())
                        .child(dynamic(move || welcome(shell, p, lang, hero, small.get())))
                        .child(shortcut_section(shell, p, lang, side).w(move || px(side.get()))),
                )
                .child(dynamic(move || {
                    io.status.get().map(|(text, _)| {
                        label(text, 14.0, 550, p.error).test_id("lawnforge-open-error")
                    })
                }))
                .child(dynamic(move || {
                    sessions(shell, p, lang, sessions_layout.get())
                }))
                .child(catalog(shell, p, lang, width))
                .child(footer(shell, p, lang)),
        );
    let board = view().flex_1().min_h(px(0.0)).child(content).child(when(
        move || io.drag_over.get(),
        move || {
            view()
                .absolute()
                .inset_0()
                .z_index(10)
                .rounded(px(26.0))
                .bg(rgb(p.accent_soft))
                .items_center()
                .justify_center()
                .border(px(2.0))
                .border_color(rgb(p.accent_text))
                .pointer_events(PointerEvents::None)
                .gap(px(18.0))
                .test_id("lawnforge-home-drop")
                .child(icon(workspace::OPEN_FOLDER, p.on_soft, 48.0))
                .child(heading(p, lang.t("desk-drop-now")))
        },
    ));
    crate::file_io::with_drop(board, "lawnforge-dashboard", io, move |files| {
        shell.receive(files)
    })
}

fn footer(shell: Shell, p: Palette, lang: I18n) -> View {
    view()
        .test_id("lawnforge-home-footer")
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(px(6.0))
        .children(
            [
                ("nav-libraries", AppRoute::Libraries),
                ("nav-about", AppRoute::About),
            ]
            .map(|(key, route)| {
                let title = lang.t(key);
                button(title.clone(), move || shell.open(route))
                    .focusable(true)
                    .rounded_full()
                    .px(px(12.0))
                    .h(px(36.0))
                    .hover(move |s| s.bg(rgb(p.accent_soft)))
                    .child(icon(icons::route(route), p.accent_text, 16.0))
                    .child(label(title, 13.0, 600, p.accent_text))
            }),
        )
}

fn welcome(shell: Shell, p: Palette, lang: I18n, width: Memo<f32>, small: bool) -> View {
    let inset = computed(move || {
        if small {
            20.0
        } else if width.get() < 735.0 {
            24.0
        } else {
            32.0
        }
    });
    let copy = computed(move || {
        if small {
            width.get() - 2.0 * inset.get()
        } else {
            width.get() * 0.54 - inset.get()
        }
    });
    let title = lang.t("desk-title");
    let measured = measure_text("800 44px system-ui, sans-serif", &title).0;
    let size = computed(move || {
        (44.0 * copy.get() / measured.max(1.0)).clamp(24.0, if small { 32.0 } else { 44.0 })
    });
    let opening = lang.t("desk-open");
    let create = lang.t("desk-new");
    let ink = if p.dark { 0x17181a } else { 0xffffff };
    let action = |name: String, run: Box<dyn Fn()>, path: &str, primary: bool| {
        let fg = if primary { ink } else { p.ink };
        button(name.clone(), run)
            .focusable(true)
            .flex_shrink_0()
            .rounded_full()
            .h(px(if small { 43.0 } else { 48.0 }))
            .px(px(if small { 15.0 } else { 18.0 }))
            .gap(px(7.0))
            .bg(rgb(if primary { p.ink } else { p.card }))
            .hover(move |s| {
                s.bg(rgb(if primary {
                    mix(p.ink, p.accent, 20)
                } else {
                    mix(p.card, p.accent, 10)
                }))
            })
            .child(icon(path, fg, 19.0))
            .child(label(name, 14.0, 620, fg))
    };
    view()
        .test_id("lawnforge-welcome")
        .w(move || px(width.get()))
        .min_h(px(if small { 294.0 } else { 288.0 }))
        .rounded(px(if small { 26.0 } else { 32.0 }))
        .overflow_hidden()
        .bg_linear_to_r()
        .gradient_from(rgb(p.accent_soft))
        .gradient_to(rgb(mix(
            p.accent_soft,
            p.accent,
            if p.dark { 14 } else { 26 },
        )))
        .justify_center()
        .when(small, |s| s.justify_start())
        .child(art::scene(p, width))
        .child(
            view()
                .w(move || px(copy.get()))
                .ml(move || px(inset.get()))
                .py(px(if small { 20.0 } else { 24.0 }))
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .self_start()
                        .child(icon(workspace::SHIELD, p.on_soft, 15.0))
                        .child(label(lang.t("home-local"), 12.0, 580, p.on_soft)),
                )
                .child(dynamic(move || {
                    crate::ui::portal::wordmark(p, title.clone(), size.get())
                }))
                .child(
                    label(
                        lang.t("desk-drop"),
                        if small { 14.0 } else { 15.0 },
                        470,
                        p.on_soft,
                    )
                    .line_height(px(21.0)),
                )
                .child(
                    view()
                        .test_id("lawnforge-home-actions")
                        .self_start()
                        .when(!small, |v| v.flex_row().flex_wrap())
                        .when(small, |v| v.items_start())
                        .gap(px(9.0))
                        .mt(px(if small { 5.0 } else { 12.0 }))
                        .child(
                            action(
                                opening,
                                Box::new(move || shell.browse()),
                                workspace::OPEN_FOLDER,
                                true,
                            )
                            .test_id("lawnforge-open-files")
                            .disabled(move || shell.desk.io.busy.get()),
                        )
                        .child(
                            action(
                                create,
                                Box::new(move || shell.show_sheet(Sheet::New)),
                                icons::PLUS,
                                false,
                            )
                            .test_id("lawnforge-new-file"),
                        ),
                ),
        )
}

fn sessions(shell: Shell, p: Palette, lang: I18n, (cols, compact): (usize, bool)) -> Option<View> {
    let last = shell.dashboard.recent.with(|items| items.first().copied());
    let n = shell.document_count();
    if n == 0 && last.is_none() {
        return None;
    }
    let resume = last.map(|tool| {
        let name = lang.with_tool("home-resume", tool.label);
        button(name.clone(), move || shell.open(tool.route()))
            .test_id("lawnforge-resume")
            .focusable(true)
            .h(px(38.0))
            .px(px(13.0))
            .rounded_full()
            .bg(rgb(p.accent_soft))
            .hover(move |s| s.bg(rgb(mix(p.accent_soft, p.accent, 16))))
            .child(icon(icons::RESUME, p.on_soft, 17.0))
            .child(label(
                if compact { tool.label.to_owned() } else { name },
                13.0,
                620,
                p.on_soft,
            ))
    });
    Some(
        view()
            .test_id("lawnforge-sessions")
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(heading(p, lang.t("desk-continue")))
                    .child(resume),
            )
            .when(n > 0, |s| {
                s.child(
                    view()
                        .gap(px(5.0))
                        .when(cols > 1, |v| v.flex_row())
                        .children(
                            shell
                                .documents()
                                .take(if cols == 1 { 2 } else { cols })
                                .map(|(tool, doc)| {
                                    view()
                                        .min_w(px(0.0))
                                        .when(cols > 1, |v| v.flex_1())
                                        .bg(rgb(p.tool_surface()))
                                        .rounded(px(18.0))
                                        .child(desk::document_button(shell, p, lang, tool, doc))
                                }),
                        )
                        .when(n > if cols == 1 { 2 } else { cols }, |v| {
                            let title = lang.t("desk-all");
                            v.child(
                                button(title.clone(), move || shell.show_sheet(Sheet::Documents))
                                    .test_id("lawnforge-all-documents")
                                    .focusable(true)
                                    .rounded(px(16.0))
                                    .px(px(18.0))
                                    .h(px(if cols > 1 { 62.0 } else { 40.0 }))
                                    .bg(rgb(p.control_hover))
                                    .hover(move |s| s.bg(rgb(p.accent_soft)))
                                    .child(label(
                                        format!("{title} ({n})"),
                                        13.0,
                                        620,
                                        p.accent_text,
                                    )),
                            )
                        }),
                )
            }),
    )
}

fn catalog(shell: Shell, p: Palette, lang: I18n, width: Memo<f32>) -> View {
    let columns = computed(move || {
        if width.get() >= 1070.0 {
            4
        } else if width.get() >= 566.0 {
            2
        } else {
            1
        }
    });
    let filtered_columns = computed(move || {
        if width.get() > 970.0 {
            3
        } else if width.get() > 626.0 {
            2
        } else {
            1
        }
    });
    let state = shell.dashboard;
    let target = element_ref();
    if state.reveal_catalog.replace(false) {
        after_answer(move || target.reveal(RevealOptions::default().animated(false)));
    }
    view()
        .element_ref(&target)
        .test_id("lawnforge-catalog")
        .gap(px(14.0))
        .child(
            view()
                .gap(px(10.0))
                .style_when(
                    move || width.get() >= 780.0,
                    |s| s.flex_row().justify_between().items_center(),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(heading(p, lang.t("desk-catalog")))
                        .child(
                            view()
                                .rounded_full()
                                .px(px(8.0))
                                .py(px(3.0))
                                .bg(rgb(p.control_hover))
                                .child(
                                    text(move || {
                                        SharedString::from(
                                            TOOLS
                                                .iter()
                                                .filter(|t| {
                                                    state.filter.get().is_none_or(|g| t.family == g)
                                                })
                                                .count()
                                                .to_string(),
                                        )
                                    })
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight(650))
                                    .text_color(rgb(p.muted)),
                                ),
                        ),
                )
                .child(filters(state, p, lang)),
        )
        .child(dynamic(move || {
            if let Some(group) = state.filter.get() {
                let items = TOOLS
                    .into_iter()
                    .filter(|t| t.family == group)
                    .collect::<Vec<_>>();
                return grid(&items, filtered_columns.get(), 6.0, |t| {
                    workspace_card(shell, p, lang, t, true)
                });
            }
            let columns = columns.get();
            view()
                .gap(px(12.0))
                .children(Family::ALL.chunks(columns).map(|groups| {
                    view().flex_row().gap(px(12.0)).items_start().children(
                        groups.iter().copied().map(|family| {
                            let members = TOOLS.into_iter().filter(|t| t.family == family);
                            let (fg, bg) = family_colors(family, p);
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(3.0))
                                .child(
                                    button(lang.t(family.key()), move || {
                                        state.filter.set(Some(family))
                                    })
                                    .test_id(&format!("lawnforge-family-{}", family.key()))
                                    .justify_start()
                                    .h(px(46.0))
                                    .px(px(16.0))
                                    .rounded(px(15.0))
                                    .rounded_t(px(22.0))
                                    .focusable(true)
                                    .bg(rgb(bg))
                                    .hover(move |s| s.bg(rgb(mix(bg, fg, 8))))
                                    .child(
                                        label(lang.t(family.key()), 15.0, 680, fg)
                                            .flex_1()
                                            .truncate(),
                                    )
                                    .child(icon(
                                        icons::ARROW,
                                        fg,
                                        17.0,
                                    )),
                                )
                                .children(members.map(|t| workspace_card(shell, p, lang, t, false)))
                        }),
                    )
                }))
        }))
}

fn heading(p: Palette, title: String) -> Text {
    label(title, 21.0, 650, p.ink)
        .line_height(px(28.0))
        .role(AccessibilityRole::Header)
}

fn grid<T: Copy>(tools: &[T], columns: usize, gap: f32, render: impl Fn(T) -> View) -> View {
    view()
        .gap(px(gap))
        .children(tools.chunks(columns).map(|row| {
            view()
                .flex_row()
                .gap(px(gap))
                .children(row.iter().copied().map(&render))
                .children((row.len()..columns).map(|_| view().flex_1()))
        }))
}

fn shortcut_section(shell: Shell, p: Palette, lang: I18n, width: Memo<f32>) -> View {
    let state = shell.dashboard;
    let columns = computed(move || {
        if width.get() < 500.0 {
            3
        } else if width.get() < 720.0 {
            4
        } else {
            6
        }
    });
    view()
        .p(move || px(if width.get() < 360.0 { 12.0 } else { 16.0 }))
        .rounded(px(28.0))
        .bg(rgb(p.tool_surface()))
        .gap(px(10.0))
        .child(
            view()
                .flex_row()
                .justify_between()
                .gap(px(6.0))
                .items_center()
                .child(
                    heading(p, lang.t("home-quick-access"))
                        .flex_1()
                        .text_size(px(18.0))
                        .number_of_lines(2),
                )
                .child(
                    button("", move || {
                        state.editing.update(|editing| *editing = !*editing)
                    })
                    .test_id("lawnforge-customize")
                    .focusable(true)
                    .label(move || {
                        SharedString::from(lang.t(if state.editing.get() {
                            "home-done"
                        } else {
                            "home-customize"
                        }))
                    })
                    .rounded_full()
                    .h(px(34.0))
                    .px(px(13.0))
                    .bg(rgb(p.accent_soft))
                    .hover(move |s| s.bg(rgb(mix(p.accent_soft, p.accent, 14))))
                    .child(dynamic(move || {
                        let (glyph, key) = if state.editing.get() {
                            (icons::CHECK, "home-done")
                        } else {
                            (icons::EDIT, "home-customize")
                        };
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon(glyph, p.on_soft, 15.0))
                            .child(label(lang.t(key), 12.0, 650, p.on_soft))
                    })),
                ),
        )
        .child(dynamic(move || {
            if state.editing.get() {
                let reset = lang.t("home-reset");
                view()
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(label(lang.t("home-choose"), 13.0, 400, p.muted).flex_1())
                            .child(
                                button(reset.clone(), move || {
                                    state.save(shortcuts(DEFAULT_SHORTCUTS))
                                })
                                .test_id("lawnforge-shortcuts-reset")
                                .focusable(true)
                                .h(px(34.0))
                                .px(px(12.0))
                                .rounded_full()
                                .bg(rgb(p.control_hover))
                                .child(label(
                                    reset,
                                    12.0,
                                    600,
                                    p.accent_text,
                                )),
                            ),
                    )
                    .child(grid(
                        &Family::ALL
                            .into_iter()
                            .flat_map(|group| TOOLS.into_iter().filter(move |t| t.family == group))
                            .collect::<Vec<_>>(),
                        columns.get(),
                        8.0,
                        |t| shortcut(shell, p, lang, t, true),
                    ))
            } else {
                let pins = state.pins.get();
                if pins.is_empty() {
                    return view().child(label(lang.t("home-empty"), 14.0, 450, p.muted));
                }
                grid(&pins, columns.get().min(pins.len().max(3)), 8.0, |t| {
                    shortcut(shell, p, lang, t, false)
                })
            }
        }))
}

fn shortcut(shell: Shell, p: Palette, lang: I18n, tool: ToolDescriptor, editing: bool) -> View {
    let state = shell.dashboard;
    let selected = move || editing && state.pins.with(|tools| tools.contains(&tool));
    let title = if editing {
        tool.label.to_owned()
    } else {
        tool.open_label(lang)
    };
    button(title, move || {
        if editing {
            state.toggle(tool)
        } else {
            shell.open(tool.route())
        }
    })
    .test_id(&format!("lawnforge-shortcut-{}", tool.slug))
    .accessibility_state(move || AccessibilityState {
        pressed: editing.then(|| checked(selected())),
        ..Default::default()
    })
    .focusable(true)
    .flex_1()
    .min_w(px(0.0))
    .h(px(96.0))
    .flex_col()
    .gap(px(7.0))
    .rounded(px(18.0))
    .border_1()
    .border_color(move || rgb(if selected() { p.accent } else { p.surface }))
    .bg(move || {
        rgb(if selected() {
            p.accent_soft
        } else {
            p.tool_surface()
        })
    })
    .hover(move |s| s.bg(rgb(mix(p.tool_surface(), p.accent, 9))))
    .child(tool_badge(p, tool, 40.0))
    .child(
        label(tool.label, 12.0, 600, p.ink)
            .line_height(px(15.0))
            .text_center()
            .px(px(4.0))
            .number_of_lines(2),
    )
    .child(when(selected, move || {
        view()
            .absolute()
            .top(px(5.0))
            .right(px(5.0))
            .size(px(19.0))
            .rounded_full()
            .bg(rgb(p.accent))
            .items_center()
            .justify_center()
            .child(icon(icons::CHECK, Palette::ON_ACCENT, 13.0))
    }))
}

fn filters(state: Dashboard, p: Palette, lang: I18n) -> View {
    view().flex_row().flex_wrap().gap(px(6.0)).children(
        std::iter::once(None)
            .chain(Family::ALL.map(Some))
            .map(|group| {
                let key = group.map_or("tools-all", Family::key);
                let title = lang.t(key);
                let active = move || state.filter.get() == group;
                button(title.clone(), move || state.filter.set(group))
                    .test_id(&format!(
                        "lawnforge-filter-{}",
                        key.trim_start_matches("tools-")
                    ))
                    .accessibility_state(move || AccessibilityState {
                        pressed: Some(checked(active())),
                        ..Default::default()
                    })
                    .focusable(true)
                    .h(px(34.0))
                    .px(px(13.0))
                    .rounded(px(10.0))
                    .bg(move || rgb(if active() { p.accent } else { p.control_hover }))
                    .hover(move |s| {
                        s.bg(move || rgb(if active() { p.accent } else { p.accent_soft }))
                    })
                    .child(label(title, 13.0, 600, p.ink).text_color(move || {
                        rgb(if active() {
                            Palette::ON_ACCENT
                        } else {
                            p.muted
                        })
                    }))
            }),
    )
}

pub(crate) fn family_colors(family: Family, p: Palette) -> (u32, u32) {
    match (family, p.dark) {
        (Family::Archives, _) => (p.on_soft, p.accent_soft),
        (Family::Data, false) => (0x325f9d, 0xe2efff),
        (Family::Data, true) => (0xadcfff, 0x273d56),
        (Family::Motion, false) => (0x8553a1, 0xf1e7ff),
        (Family::Motion, true) => (0xe0baff, 0x483451),
        (Family::Audio, false) => (0x985014, 0xffecd3),
        (Family::Audio, true) => (0xffca86, 0x503a25),
    }
}

pub(crate) fn tool_badge(p: Palette, tool: ToolDescriptor, size: f32) -> View {
    let (ink, fill) = family_colors(tool.family, p);
    view()
        .size(px(size))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.34))
        .bg(rgb(fill))
        .child(icon(icons::tool(tool.kind), ink, size * 0.55))
}

fn workspace_card(
    shell: Shell,
    p: Palette,
    lang: I18n,
    tool: ToolDescriptor,
    standalone: bool,
) -> View {
    let title = tool.open_label(lang);
    button(title, move || shell.open(tool.route()))
        .test_id(&format!("lawnforge-home-workspace-card-{}", tool.slug))
        .focusable(true)
        .when(standalone, |s| s.flex_1())
        .min_w(px(0.0))
        .justify_start()
        .gap(px(11.0))
        .px(px(13.0))
        .py(px(12.0))
        .min_h(px(81.0))
        .rounded(px(if standalone { 18.0 } else { 12.0 }))
        .bg(rgb(p.tool_surface()))
        .hover(move |s| s.bg(rgb(mix(p.tool_surface(), p.accent, 9))))
        .child(tool_badge(p, tool, 36.0))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(4.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(label(tool.label, 14.0, 650, p.ink).truncate())
                        .child(
                            tool.experimental
                                .then(|| label("EXP", 10.0, 650, p.warning)),
                        ),
                )
                .child(
                    label(
                        lang.t(&format!("tool-{}-summary", tool.slug)),
                        12.0,
                        430,
                        p.muted,
                    )
                    .line_height(px(17.0))
                    .number_of_lines(2),
                ),
        )
        .when(standalone, |v| v.child(icon(icons::CHEVRON, p.faint, 16.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_keep_user_order_without_stale_or_duplicate_tools() {
        let tools = shortcuts("pam,removed,rsb,pam,newton");
        assert_eq!(
            tools.iter().map(|t| t.slug).collect::<Vec<_>>(),
            ["pam", "rsb", "newton"]
        );
        assert!(shortcuts("").is_empty());
        assert_eq!(shortcuts(DEFAULT_SHORTCUTS).len(), 6);
    }
}
