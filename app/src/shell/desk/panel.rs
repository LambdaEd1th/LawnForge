//! The same action sheet handles file associations, new documents, and
//! switching between live tabs. Keyboard focus stays inside the sheet.
use super::{Sheet, Shell, TEMPLATES, Template, intake};
use crate::ui::form;
use crate::{
    home::tool_badge,
    i18n::I18n,
    session::Document,
    tool_registry::ToolDescriptor,
    ui::{
        Palette, button, dialog::workspace_modal, icon, icons, label, workspace::document_shadow,
    },
};
use lawnforge_handoff::ToolKind;
use nsh_core::prelude::*;

fn row(
    p: Palette,
    tool: ToolDescriptor,
    title: String,
    detail: String,
    action: impl Fn() + 'static,
) -> View {
    button(format!("{title} · {detail}"), action)
        .focusable(true)
        .h(px(ROW))
        .flex_shrink_0()
        .min_w(px(0.0))
        .px(px(12.0))
        .rounded(px(16.0))
        .gap(px(12.0))
        .justify_start()
        .hover(move |s| s.bg(rgb(p.control)))
        .child(tool_badge(p, tool, 38.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(label(title, 14.0, 650, p.ink).truncate())
                .child(label(detail, 12.0, 450, p.muted).truncate()),
        )
}

const ROW: f32 = 62.0;
const GAP: f32 = 2.0;

#[derive(Clone)]
enum Choice {
    New(Template),
    OpenWith(ToolKind, bool),
    Document(ToolDescriptor, Document),
}

impl Choice {
    fn tool(&self) -> ToolDescriptor {
        match self {
            Self::New(template) => ToolDescriptor::for_kind(template.kind),
            Self::OpenWith(kind, _) => ToolDescriptor::for_kind(*kind),
            Self::Document(tool, _) => *tool,
        }
    }

    fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let tool = self.tool();
        let extra = match self {
            Self::New(t) => t.format,
            Self::OpenWith(..) => {
                return tool
                    .tags
                    .iter()
                    .any(|tag| tag.to_lowercase().contains(query))
                    || tool.label.to_lowercase().contains(query)
                    || tool.slug.contains(query);
            }
            Self::Document(_, doc) => &doc.name,
        };
        format!("{} {extra}", tool.label)
            .to_lowercase()
            .contains(query)
    }

    fn activate(&self, shell: Shell) {
        let tool = self.tool();
        if shell.destination_busy(tool.kind) {
            return;
        }
        let open = || {
            shell.desk.dismiss();
            shell.open(tool.route());
        };
        match self {
            Self::OpenWith(kind, _) => {
                let files = shell.desk.selection.replace(Vec::new());
                shell.open_selection(*kind, files);
            }
            Self::New(template) => batch(|| {
                open();
                (template.create)(shell);
            }),
            Self::Document(_, doc) => batch(|| {
                open();
                (doc.select)();
            }),
        }
    }

    fn button(self, shell: Shell, p: Palette, lang: I18n, home: bool) -> View {
        let tool = self.tool();
        let kind = tool.kind;
        let (title, detail, id, glyph) = match &self {
            Self::New(item) => (
                item.format.to_owned(),
                tool.label.to_owned(),
                format!("create-{}", item.slug),
                Some(icons::PLUS),
            ),
            Self::OpenWith(_, suggested) => {
                let info = if shell.destination_busy(kind) {
                    lang.t("desk-busy")
                } else {
                    lang.t(&format!("tool-{}-summary", tool.slug))
                };
                (
                    tool.label.into(),
                    info,
                    format!("open-with-{}", tool.slug),
                    suggested.then_some(icons::CHECK),
                )
            }
            Self::Document(_, doc) => {
                let context = if home { "continue" } else { "document" };
                let subtitle = if doc.changed {
                    format!("{}  ·  {}", tool.label, lang.t("desk-changed"))
                } else {
                    tool.label.to_owned()
                };
                (
                    doc.name.clone(),
                    subtitle,
                    format!("{context}-{}-{}", tool.slug, doc.id),
                    Some(icons::ARROW),
                )
            }
        };
        let changed = matches!(&self,Self::Document(_,doc) if doc.changed);
        row(p, tool, title, detail, move || self.activate(shell))
            .test_id(&format!("lawnforge-{id}"))
            .disabled(move || shell.destination_busy(kind))
            .child(if changed {
                view()
                    .test_id("lawnforge-modified-dot")
                    .size(px(8.0))
                    .rounded_full()
                    .bg(rgb(p.accent_text))
            } else {
                view().child(glyph.map(|path| {
                    icon(
                        path,
                        if path == icons::ARROW {
                            p.muted
                        } else {
                            p.accent_text
                        },
                        17.0,
                    )
                }))
            })
    }
}

pub(crate) fn document_button(
    shell: Shell,
    p: Palette,
    lang: I18n,
    tool: ToolDescriptor,
    doc: Document,
) -> View {
    Choice::Document(tool, doc).button(shell, p, lang, true)
}

fn choices(shell: Shell, page: Sheet) -> Vec<Choice> {
    match page {
        Sheet::New => TEMPLATES.into_iter().map(Choice::New).collect(),
        Sheet::Documents => shell
            .documents()
            .map(|(t, d)| Choice::Document(t, d))
            .collect(),
        Sheet::OpenWith => {
            let mut tools = ToolKind::ALL;
            let suggested = shell.desk.selection.with(|files| {
                files
                    .first()
                    .map(intake::name)
                    .map(|n| intake::candidates(&n))
                    .unwrap_or_default()
            });
            tools.sort_by_key(|k| suggested.iter().position(|c| c == k).unwrap_or(usize::MAX));
            tools
                .into_iter()
                .map(|kind| Choice::OpenWith(kind, suggested.contains(&kind)))
                .collect()
        }
    }
}

pub(in crate::shell) fn overlay(shell: Shell, page: Sheet, p: Palette, lang: I18n) -> Dialog {
    let desk = shell.desk;
    let (title, glyph, slug) = match page {
        Sheet::New => ("desk-new-title", icons::PLUS, "new"),
        Sheet::OpenWith => (
            "desk-open-with",
            crate::ui::workspace::OPEN_FOLDER,
            "open-with",
        ),
        Sheet::Documents => ("desk-documents", icons::STACK, "documents"),
    };
    let heading = lang.t(title);
    let query = signal(String::new());
    let filter = lang.t(if page == Sheet::Documents {
        "desk-filter-documents"
    } else {
        "desk-filter-tools"
    });
    let list = element_ref();
    let height = signal(0.0_f32);
    let offset = signal(0.0_f32);
    let focused = signal(false);
    let selected = signal(0usize);
    let capacity = computed(move || match page {
        Sheet::Documents => shell.document_count(),
        Sheet::New => TEMPLATES.len(),
        Sheet::OpenWith => ToolKind::ALL.len(),
    });
    let rows = computed(move || {
        (0..capacity.get())
            .map(|_| element_ref())
            .collect::<Vec<_>>()
    });
    let visible = stored(Vec::<Choice>::new());
    super::super::search::navigate_list(
        focused,
        selected,
        list,
        offset,
        move || height.get_untracked(),
        move || visible.with(|items| items.len()),
        ROW + GAP,
    );
    let body = dynamic(move || {
        let query = query.get().trim().to_lowercase();
        let items = choices(shell, page)
            .into_iter()
            .filter(|item| item.matches(&query))
            .collect::<Vec<_>>();
        let refs = rows.get();
        visible.replace(items.clone());
        if items.is_empty() {
            let message = if page == Sheet::Documents && query.is_empty() {
                "desk-empty"
            } else {
                "desk-no-results"
            };
            return view()
                .items_center()
                .p(px(24.0))
                .child(label(lang.t(message), 14.0, 450, p.muted).text_center());
        }
        view()
            .gap(px(GAP))
            .children(items.into_iter().enumerate().map(|(index, choice)| {
                let active = move || focused.get() && selected.get() == index;
                choice
                    .button(shell, p, lang, false)
                    .role(AccessibilityRole::Option)
                    .element_ref(&refs[index])
                    .accessibility_state(move || AccessibilityState {
                        selected: active(),
                        ..Default::default()
                    })
                    .bg(move || {
                        if active() {
                            rgb(p.accent_soft)
                        } else {
                            rgba(0)
                        }
                    })
            }))
    });
    workspace_modal()
        .animation(ModalAnimation::None)
        .label(heading.clone())
        .close_on_escape(true)
        .close_on_backdrop_press(true)
        .on_cancel(move || desk.dismiss())
        .items_center()
        .justify_center()
        .p(px(12.0))
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(crate::ui::dialog::scrim())
                .focusable(false)
                .accessibility_elements_hidden(true)
                .on_press(move || desk.dismiss()),
        )
        .child(
            view()
                .test_id(&format!("lawnforge-{}-sheet", slug))
                .w_full()
                .max_w(px(540.0))
                .h(move || {
                    let max_height = (window().height.0 - 64.0).clamp(216.0, 590.0);
                    // Use the unfiltered count to avoid jumping as the user types.
                    let content = if page == Sheet::Documents {
                        190.0 + (ROW + GAP) * capacity.get().max(2) as f32
                    } else {
                        max_height
                    };
                    px(content.min(max_height))
                })
                .max_h_full()
                .rounded(px(28.0))
                .bg(rgb(p.tool_surface()))
                .shadow(document_shadow(p.dark))
                .p(px(14.0))
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .pl(px(8.0))
                        .gap(px(12.0))
                        .flex_shrink_0()
                        .child(icon(glyph, p.accent_text, 23.0))
                        .child(
                            label(heading, 19.0, 680, p.ink)
                                .role(AccessibilityRole::Header)
                                .flex_1()
                                .truncate(),
                        )
                        .child(
                            button(lang.t("settings-close"), move || desk.dismiss())
                                .test_id("lawnforge-sheet-close")
                                .focusable(true)
                                .size(px(40.0))
                                .rounded_full()
                                .bg(rgb(p.control))
                                .hover(move |s| s.bg(rgb(p.control_hover)))
                                .child(icon(icons::CLOSE, p.ink, 18.0)),
                        ),
                )
                .when(page == Sheet::Documents, |v| {
                    v.child(
                        view()
                            .flex_row()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(
                                crate::ui::launch::action(
                                    p,
                                    lang.t("desk-open"),
                                    Some(crate::ui::workspace::OPEN_FOLDER),
                                    true,
                                    move || {
                                        desk.dismiss();
                                        shell.browse();
                                    },
                                )
                                .test_id("lawnforge-sheet-open")
                                .flex_1(),
                            )
                            .child(
                                crate::ui::launch::action(
                                    p,
                                    lang.t("desk-new"),
                                    Some(icons::PLUS),
                                    false,
                                    move || {
                                        desk.dismiss();
                                        shell.show_sheet(Sheet::New);
                                    },
                                )
                                .test_id("lawnforge-sheet-new")
                                .flex_1(),
                            ),
                    )
                })
                .when(page == Sheet::OpenWith, |v| {
                    let title = desk.selection.with(|files| {
                        let first = files.first().map(intake::name).unwrap_or_default();
                        if files.len() > 1 {
                            format!("{first}  +{}", files.len() - 1)
                        } else {
                            first
                        }
                    });
                    v.child(
                        view()
                            .flex_shrink_0()
                            .px(px(12.0))
                            .child(label(title, 13.0, 600, p.accent_text).truncate()),
                    )
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(16.0))
                        .bg(rgb(p.control))
                        .px(px(14.0))
                        .h(px(44.0))
                        .flex_shrink_0()
                        .child(icon(icons::SEARCH, p.muted, 18.0))
                        .child(
                            form::text_input(p)
                                .test_id("lawnforge-sheet-filter")
                                .auto_focus(window().width.0 > 720.0)
                                .auto_capitalize(AutoCapitalize::None)
                                .auto_correct(false)
                                .submit_behavior(SubmitBehavior::Submit)
                                .accessibility_controls(Some(list))
                                .accessibility_active_descendant(move || {
                                    rows.with(|rows| rows.get(selected.get()).copied())
                                })
                                .on_focus(move || focused.set(true))
                                .on_blur(move || focused.set(false))
                                .on_submit(move |_: &str| {
                                    let chosen = visible
                                        .with(|items| items.get(selected.get_untracked()).cloned());
                                    if let Some(item) = chosen {
                                        item.activate(shell);
                                    }
                                })
                                .label(filter.clone())
                                .placeholder(filter)
                                .value(move || query.get())
                                .on_change(move |v: &str| {
                                    selected.set(0);
                                    query.set(v.to_owned());
                                    list.scroll_to(point(px(0.0), px(0.0)), false);
                                })
                                .flex_1()
                                .min_w(px(0.0))
                                .h(px(42.0))
                                .border(px(0.0))
                                .px(px(0.0))
                                .bg(rgba(0))
                                .text_size(px(16.0))
                                .text_color(rgb(p.ink)),
                        ),
                )
                .child(
                    scroll()
                        .element_ref(&list)
                        .role(AccessibilityRole::Listbox)
                        .test_id("lawnforge-sheet-options")
                        .label(lang.t(title))
                        .on_layout(move |bounds: &Bounds<Points>| height.set(bounds.size.height.0))
                        .on_scroll(move |event: &ScrollEvent| offset.set(event.offset.y.0.max(0.0)))
                        .flex_1()
                        .min_h(px(0.0))
                        .child(body),
                ),
        )
}
