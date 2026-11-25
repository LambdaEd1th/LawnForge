use nsh_core::prelude::*;
use toolkit_handoff::{ToolFile, ToolKind};

use crate::{
    bnk_page,
    bnk_workspace::Workspace as BnkWorkspace,
    compiled_page, compiled_workspace,
    crypt_page::{CryptWorkspace, crypt_page},
    home::{dashboard, libraries},
    i18n::{self, I18n},
    navigation::AppRoute,
    newton_page,
    newton_workspace::Workspace as NewtonWorkspace,
    open_in_tool::OpenInTool,
    particle_page::{self, ParticleWorkspace},
    preferences, reanim_page,
    reanim_workspace::ReanimWorkspace,
    rsb_patch_page, rsb_patch_workspace,
    settings::{self, Settings},
    smf_page::{self, SmfWorkspace},
    tool_registry::TOOLS,
    ui::{Palette, appearance_motion, button, icon, island, label},
    wem_page,
    wem_workspace::Workspace as WemWorkspace,
    workspaces::archives::{
        Kind as ArchiveKind, Workspace as ArchiveWorkspace, page as archive_page,
    },
    workspaces::pam::{PamWorkspace, pam_page},
    workspaces::rsb::{RsbWorkspace, preview_overlay, rsb_page},
    workspaces::rton::{RtonWorkspace, rton_page},
};

mod sidebar;

#[derive(Clone, Copy)]
pub(crate) struct Shell {
    route: Signal<AppRoute>,
    sidebar: Signal<Option<bool>>,
    nav_focus: sidebar::Focus,
    settings: Settings,
    appearance: Signal<Appearance>,
    locale: Signal<&'static str>,
    crypt: CryptWorkspace,
    rton: RtonWorkspace,
    rsb: RsbWorkspace,
    rsb_patch: rsb_patch_workspace::Workspace,
    pak: ArchiveWorkspace,
    dzip: ArchiveWorkspace,
    wem: WemWorkspace,
    bnk: BnkWorkspace,
    newton: NewtonWorkspace,
    particle: ParticleWorkspace,
    reanim: ReanimWorkspace,
    smf: SmfWorkspace,
    compiled: compiled_workspace::Workspace,
    pam: PamWorkspace,
}

impl Shell {
    pub(crate) fn open(self, route: AppRoute) {
        if route != AppRoute::Wem {
            self.wem.pause();
        }
        if route != AppRoute::Newton {
            self.newton.export_menu.set(false);
        }
        if route != AppRoute::Pam {
            self.pam.stop();
            #[cfg(target_arch = "wasm32")]
            if self.route.get_untracked() == AppRoute::Pam {
                self.pam.park_stage();
            }
        }
        self.route.set(route);
        if window().width.0 <= 1200.0 || TOOLS.iter().any(|tool| tool.route == route) {
            self.sidebar.set(Some(false));
        }
    }

    fn destination_busy(self, kind: ToolKind) -> bool {
        match kind {
            ToolKind::Rsb => self.rsb.handoff_blocked(),
            ToolKind::RsbPatch => self.rsb_patch.handoff_blocked(),
            ToolKind::Smf => self.smf.handoff_blocked(),
            ToolKind::CryptData => self.crypt.handoff_blocked(),
            ToolKind::Wem => self.wem.io.busy.get(),
            ToolKind::Bnk => self.bnk.io.busy.get() || self.bnk.discard.with(Option::is_some),
            ToolKind::Newton => {
                self.newton.io.busy.get() || self.newton.discard.with(Option::is_some)
            }
            ToolKind::Particle => {
                self.particle.io.busy.get() || self.particle.discard.with(Option::is_some)
            }
            ToolKind::Reanim => {
                self.reanim.io.busy.get() || self.reanim.discard.with(Option::is_some)
            }
            ToolKind::Pak => self.pak.handoff_blocked(),
            ToolKind::Dzip => self.dzip.handoff_blocked(),
            ToolKind::Rton => self.rton.busy.get(),
            ToolKind::Pam => self.pam.is_busy(),
            ToolKind::CompiledText => self.compiled.io.busy.get(),
        }
    }

    fn open_extracted(self, kind: ToolKind, files: Vec<ToolFile>) {
        batch(|| match kind {
            ToolKind::Rsb => {
                self.open(AppRoute::Rsb);
                self.rsb.open_extracted(files);
            }
            ToolKind::RsbPatch => {
                self.open(AppRoute::RsbPatch);
                self.rsb_patch.open_extracted(files);
            }
            ToolKind::Smf => {
                self.open(AppRoute::Smf);
                self.smf.open_extracted(files);
            }
            ToolKind::CryptData => {
                self.open(AppRoute::CryptData);
                self.crypt.open_extracted(files);
            }
            ToolKind::Wem => {
                self.open(AppRoute::Wem);
                self.wem.open_extracted(files);
            }
            ToolKind::Bnk => {
                self.open(AppRoute::Bnk);
                self.bnk.open_extracted(files);
            }
            ToolKind::Newton => {
                self.open(AppRoute::Newton);
                self.newton.open_extracted(files);
            }
            ToolKind::Particle => {
                self.open(AppRoute::Particle);
                self.particle.open_extracted(files);
            }
            ToolKind::Reanim => {
                self.open(AppRoute::Reanim);
                self.reanim.open_extracted(files);
            }
            ToolKind::Pak => {
                self.open(AppRoute::Pak);
                self.pak.open_extracted(files);
            }
            ToolKind::Dzip => {
                self.open(AppRoute::Dzip);
                self.dzip.open_extracted(files);
            }
            ToolKind::Rton => {
                self.open(AppRoute::Rton);
                self.rton
                    .open_extracted(files, i18n::RtonI18n::new(self.locale.get_untracked()));
            }
            ToolKind::Pam => {
                self.open(AppRoute::Pam);
                self.pam.open_extracted(files);
            }
            ToolKind::CompiledText => {
                self.open(AppRoute::CompiledText);
                self.compiled.open_extracted(files);
            }
        });
    }
}

pub(crate) fn available(route: AppRoute) -> bool {
    matches!(
        route,
        AppRoute::Home
            | AppRoute::Libraries
            | AppRoute::About
            | AppRoute::CryptData
            | AppRoute::Rton
            | AppRoute::Rsb
            | AppRoute::RsbPatch
            | AppRoute::Pak
            | AppRoute::Dzip
            | AppRoute::Wem
            | AppRoute::Bnk
            | AppRoute::Newton
            | AppRoute::Particle
            | AppRoute::Reanim
            | AppRoute::Pam
            | AppRoute::Smf
            | AppRoute::CompiledText
    )
}

pub(crate) fn shell() -> impl IntoElement {
    #[cfg(not(target_arch = "wasm32"))]
    preferences::window();
    let language = i18n::initialize();
    let appearance = preferences::appearance();
    crate::tool_drawer::provide_handle_position();
    let open_in_tool = OpenInTool::new();
    let shell = Shell {
        route: signal(AppRoute::Home),
        sidebar: signal(None),
        nav_focus: sidebar::Focus::new(),
        settings: Settings::new(),
        appearance: signal(appearance),
        locale: signal(language),
        crypt: CryptWorkspace::new(),
        rton: RtonWorkspace::new(),
        rsb: RsbWorkspace::new(open_in_tool),
        rsb_patch: rsb_patch_workspace::Workspace::new(),
        pak: ArchiveWorkspace::new(ArchiveKind::Pak, open_in_tool),
        dzip: ArchiveWorkspace::new(ArchiveKind::Dzip, open_in_tool),
        wem: WemWorkspace::new(),
        bnk: BnkWorkspace::new(open_in_tool),
        newton: NewtonWorkspace::new(),
        particle: ParticleWorkspace::new(),
        reanim: ReanimWorkspace::new(),
        smf: SmfWorkspace::new(),
        compiled: compiled_workspace::Workspace::new(),
        pam: PamWorkspace::new(),
    };
    let theme_ready = appearance_motion::ready(shell.appearance);
    if appearance != Appearance::System {
        // A host appearance change can invalidate reactive component props.
        // Wait for the first commit instead of re-entering Rust UI startup
        // while the control tree is still being mounted.
        after_answer(move || set_color_scheme(shell.appearance.get_untracked()));
    }
    effect(move || {
        if let Some(kind) = open_in_tool.next()
            && !shell.destination_busy(kind)
        {
            after_answer(move || {
                if untracked(|| open_in_tool.next() == Some(kind) && !shell.destination_busy(kind))
                    && let Some(request) = open_in_tool.take()
                {
                    shell.open_extracted(request.kind, request.files);
                }
            });
        }
    });
    #[cfg(target_arch = "wasm32")]
    let viewport = {
        let size = signal(window());
        let scheduled = stored(false);
        // The Web host reports viewport changes from ResizeObserver. Remounting
        // the workspace's inputs inside that callback interrupts WebKit's
        // delivery of their own ResizeObserver notifications.
        effect(move || {
            if window() != size.get_untracked() && !scheduled.replace(true) {
                drop(request_animation_frame(move |_| {
                    scheduled.replace(false);
                    // Publish both axes from the same frame; never combine a
                    // new height with the previous width's workspace layout.
                    size.set(window());
                }));
            }
        });
        move || size.get()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let viewport = window;
    let width = computed(move || viewport().width.0);
    let height = computed(move || viewport().height.0);
    let compact = computed(move || width.get() <= 1200.0);
    let narrow = computed(move || width.get() <= 720.0);
    let preview_narrow = computed(move || width.get() <= 640.0);
    let previous_compact = signal(compact.get_untracked());
    effect(move || {
        let compact = compact.get();
        if previous_compact.get_untracked() != compact {
            previous_compact.set(compact);
            // Like the legacy media-query listener, an actual breakpoint
            // crossing resets the visibility, not a resize within one mode.
            shell.sidebar.set(None);
        }
    });
    let open = computed(move || shell.sidebar.get().unwrap_or(!compact.get()));
    let docked = computed(move || open.get() && !compact.get());
    let previous_docked = stored(docked.get_untracked());
    effect(move || {
        let docked = docked.get();
        if previous_docked.replace(docked) != docked && !reduce_motion() {
            shell.nav_focus.animate_content_inset();
        }
    });
    let content_width = computed(move || {
        if narrow.get() {
            width.get()
        } else {
            width.get() - if docked.get() { 292.0 } else { 24.0 }
        }
    });
    let rton_active = computed(move || shell.route.get() == AppRoute::Rton);
    let rton_shortcuts = computed(move || {
        rton_active.get() && !shell.settings.visible.get() && !(open.get() && compact.get())
    });
    let compiled_active = computed(move || shell.route.get() == AppRoute::CompiledText);
    let particle_active = computed(move || shell.route.get() == AppRoute::Particle);
    let reanim_active = computed(move || shell.route.get() == AppRoute::Reanim);
    let root = appearance_motion::colors(
        view()
            .test_id("toolkit-shell")
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .bg(|| rgb(Palette::current().background)),
        appearance_motion::BACKGROUND_MS,
        theme_ready,
    );
    root.p(px(12.0))
        .gap(px(12.0))
        .child(shell_backdrop(theme_ready))
        .child(topbar(shell, open, compact, narrow, theme_ready))
        .child(sidebar::backdrop(shell, open, compact, narrow))
        // Keep the sidebar before workspaces in the desktop's reading and Tab
        // order, but above them in the compact overlay's visual order.
        .child(sidebar::panel(shell, open, compact, width, theme_ready))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .z_index(0)
                .mx(move || px(if narrow.get() { -12.0 } else { 0.0 }))
                .child(
                    view()
                        .w(move || {
                            px(if docked.get() {
                                sidebar::DOCKED_WIDTH + 12.0
                            } else {
                                0.0
                            })
                        })
                        .flex_shrink_0(),
                )
                .child(
                    view()
                        .element_ref(&shell.nav_focus.content)
                        .test_id("toolkit-content")
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .accessibility_elements_hidden(move || open.get() && compact.get())
                        // Changing the route or shell layout never reconstructs a
                        // mounted RTON Editor, which owns the user's undo history.
                        .child(rton_page(
                            shell.rton,
                            rton_active,
                            rton_shortcuts,
                            content_width,
                            shell.locale,
                        ))
                        .child(compiled_page::page(
                            shell.compiled,
                            compiled_active,
                            content_width,
                        ))
                        .child(particle_page::page(
                            shell.particle,
                            particle_active,
                            content_width,
                        ))
                        .child(reanim_page::page(
                            shell.reanim,
                            reanim_active,
                            content_width,
                        ))
                        .child(dynamic(move || {
                            let palette = Palette::current();
                            let i18n = I18n::new(shell.locale.get());
                            let content_width = content_width.get();
                            match shell.route.get() {
                                AppRoute::Home => {
                                    dashboard(shell, palette, &i18n, content_width, width.get())
                                        .into_element()
                                }
                                AppRoute::Libraries => {
                                    libraries(palette, i18n, content_width, width.get())
                                        .into_element()
                                }
                                AppRoute::About => {
                                    crate::about::page(palette, i18n, content_width).into_element()
                                }
                                AppRoute::CryptData => {
                                    crypt_page(shell.crypt, palette, content_width).into_element()
                                }
                                AppRoute::Rsb => {
                                    rsb_page(shell.rsb, palette, content_width).into_element()
                                }
                                AppRoute::RsbPatch => {
                                    rsb_patch_page::page(shell.rsb_patch, palette, content_width)
                                        .into_element()
                                }
                                AppRoute::Pak => {
                                    archive_page(shell.pak, palette, content_width).into_element()
                                }
                                AppRoute::Dzip => {
                                    archive_page(shell.dzip, palette, content_width).into_element()
                                }
                                AppRoute::Wem => {
                                    wem_page::page(shell.wem, palette, content_width).into_element()
                                }
                                AppRoute::Bnk => {
                                    bnk_page::page(shell.bnk, palette, content_width, height)
                                        .into_element()
                                }
                                AppRoute::Newton => {
                                    newton_page::page(shell.newton, palette, content_width)
                                        .into_element()
                                }
                                AppRoute::Smf => {
                                    smf_page::page(shell.smf, palette, content_width).into_element()
                                }
                                AppRoute::Pam => {
                                    pam_page(shell.pam, palette, content_width, shell.locale.get())
                                        .into_element()
                                }
                                _ => view().hidden().into_element(),
                            }
                        })),
                ),
        )
        // The RSB table remounts when its columns change. Keep the viewer and
        // its modal focus scope mounted across that responsive layout change.
        .child(dynamic(move || {
            if shell.route.get() != AppRoute::Rsb {
                return None;
            }
            let tab = shell.rsb.active.get()?;
            Some(preview_overlay(tab, Palette::current(), preview_narrow))
        }))
        .child(dynamic(move || {
            shell.settings.visible.get().then(|| {
                settings::panel(
                    shell.settings,
                    Palette::current(),
                    I18n::new(shell.locale.get()),
                    shell.locale,
                    shell.appearance,
                    narrow.get(),
                )
            })
        }))
}

fn shell_backdrop(theme_ready: Memo<bool>) -> View {
    let wash = |x, y, radius: f32, color: fn() -> u32| {
        // NSH's radial primitive reaches the farthest corner. In a square
        // its 1/√2 stop gives the fixed circular radius used by Dioxus.
        view()
            .absolute()
            .left(percentage(x))
            .top(percentage(y))
            .translate_x(px(-radius))
            .translate_y(px(-radius))
            .w(px(2.0 * radius))
            .h(px(2.0 * radius))
            .bg_radial()
            .gradient_from(move || rgba(color()))
            .gradient_to(move || rgba(color() & 0xffff_ff00))
            .gradient_to_position(percentage(std::f32::consts::FRAC_1_SQRT_2))
    };
    let tertiary = |dark| if dark { 0x2c3f4f } else { 0xebf6ff };
    let circle = |diameter| {
        view()
            .absolute()
            .size(px(diameter))
            .rounded_full()
            .blur(px(4.0))
    };
    view()
        .test_id("toolkit-backdrop")
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::None)
        // Background layers are ordered back to front.
        .child(wash(0.96, 1.08, 608.0, || {
            if dark() { 0x2c3f4f12 } else { 0xebf6ff14 }
        }))
        .child(wash(0.16, -0.06, 544.0, || {
            if dark() { 0x33ccbb17 } else { 0x33ccbb1a }
        }))
        .child(
            circle(272.0)
                .top(px(752.0))
                .left(percentage(0.10))
                .bg(rgba(0x33ccbb17)),
        )
        .child(appearance_motion::colors(
            circle(400.0)
                .top(px(240.0))
                .right(px(-128.0))
                .bg(move || rgba((tertiary(dark()) << 8) | 0x12)),
            appearance_motion::BACKGROUND_MS,
            theme_ready,
        ))
}

fn topbar_height(narrow: bool) -> f32 {
    if narrow { 58.0 } else { 64.0 }
}

/// The shared drawer extends to the viewport's left margin. Only a
/// sidebar docked beside the workspaces displaces that margin.
pub(crate) fn drawer_workspace_origin(viewport_width: f32, content_width: f32) -> [f32; 2] {
    [
        (viewport_width - content_width - 24.0).max(0.0),
        24.0 + topbar_height(viewport_width <= 720.0),
    ]
}

fn topbar(
    shell: Shell,
    open: Memo<bool>,
    compact: Memo<bool>,
    narrow: Memo<bool>,
    theme_ready: Memo<bool>,
) -> View {
    let focus = shell.nav_focus;
    let keys = sidebar::overlay_keys();
    let i18n = move || I18n::new(shell.locale.get());
    let surface = island(untracked(Palette::current))
        .bg(|| rgba((Palette::current().card << 8) | 0xc2))
        .border_color(|| rgb(Palette::current().border));
    appearance_motion::colors(surface, appearance_motion::CHROME_MS, theme_ready)
        .test_id("toolkit-topbar")
        .rounded(move || px(if narrow.get() { 20.0 } else { 28.0 }))
        .capture_keys(move || {
            if open.get() && compact.get() && !shell.settings.visible.get() {
                keys.clone()
            } else {
                KeyCapture::None
            }
        })
        .on_key_down(move |event: &KeyEvent| focus.key(shell, None, event))
        .h(move || px(topbar_height(narrow.get())))
        .flex_shrink_0()
        .px(px(13.0))
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .flex_row()
                .min_w(px(0.0))
                .items_center()
                .gap(px(10.0))
                .child(
                    button("", move || {
                        focus.toggle(shell, open.get_untracked(), compact.get_untracked());
                    })
                    .label(move || SharedString::from(i18n().t("topbar-toggle-navigation")))
                    .test_id("toolkit-nav-toggle")
                    .element_ref(&focus.trigger)
                    .focusable(true)
                    .accessibility_controls(Some(focus.sidebar))
                    .accessibility_state(move || AccessibilityState {
                        expanded: Some(open.get()),
                        ..Default::default()
                    })
                    .w(px(40.0))
                    .h(px(40.0))
                    .rounded(px(16.0))
                    .hover(|s| s.bg(|| rgb(Palette::current().control)))
                    .child(
                        view()
                            .w(px(17.0))
                            .gap(px(3.0))
                            .children([17.0, 12.0, 17.0].map(|width| {
                                view()
                                    .w(px(width))
                                    .h(px(1.5))
                                    .rounded_full()
                                    .bg(|| rgb(Palette::current().muted))
                            })),
                    ),
                )
                .child(
                    button("", move || shell.open(AppRoute::Home))
                        .label(move || SharedString::from(i18n().t("app-name")))
                        .test_id("toolkit-home")
                        // On narrow screens the legacy breadcrumb lives one
                        // more appbar gap past the hidden brand.
                        .ml(move || px(if narrow.get() { 10.0 } else { 0.0 }))
                        .child(appearance_motion::colors(
                            text(move || {
                                let i18n = i18n();
                                SharedString::from(if narrow.get() {
                                    route_label(shell.route.get(), &i18n)
                                } else {
                                    i18n.t("app-name")
                                })
                            })
                            .text_size(move || px(if narrow.get() { 12.0 } else { 13.0 }))
                            .line_height(move || px(if narrow.get() { 16.2 } else { 17.55 }))
                            .letter_spacing(move || px(if narrow.get() { 0.0 } else { -0.325 }))
                            .style_with(move |style| {
                                style.font_weight(FontWeight(if narrow.get() { 600 } else { 700 }))
                            })
                            .text_color(|| rgb(Palette::current().ink))
                            .min_w(px(0.0))
                            .number_of_lines(1),
                            appearance_motion::CHROME_MS,
                            theme_ready,
                        )),
                )
                .child(when(
                    move || !narrow.get(),
                    move || {
                        appearance_motion::colors(
                            view()
                                .h(px(24.0))
                                .w(px(1.0))
                                .mx(px(3.0))
                                .bg(|| rgb(Palette::current().border)),
                            appearance_motion::CHROME_MS,
                            theme_ready,
                        )
                    },
                ))
                .child(when(
                    move || !narrow.get(),
                    move || {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .min_w(px(0.0))
                            .child(appearance_motion::colors(
                                label("Toolkit", 12.0, 400, 0)
                                    .text_color(|| rgb(Palette::current().muted)),
                                appearance_motion::CHROME_MS,
                                theme_ready,
                            ))
                            .child(appearance_motion::colors(
                                label("/", 12.0, 400, 0)
                                    .text_color(|| rgb(Palette::current().faint)),
                                appearance_motion::CHROME_MS,
                                theme_ready,
                            ))
                            .child(appearance_motion::colors(
                                text(move || {
                                    SharedString::from(route_label(shell.route.get(), &i18n()))
                                })
                                .text_size(px(12.0))
                                .line_height(px(16.2))
                                .font_weight(FontWeight(600))
                                .text_color(|| rgb(Palette::current().ink))
                                .min_w(px(0.0))
                                .number_of_lines(1),
                                appearance_motion::CHROME_MS,
                                theme_ready,
                            ))
                    },
                )),
        )
        .child(
            button("", move || shell.settings.toggle())
                .label(move || SharedString::from(i18n().t("topbar-open-settings")))
                .test_id("toolkit-settings-open")
                .element_ref(&shell.settings.trigger)
                .focusable(true)
                .accessibility_state(move || AccessibilityState {
                    expanded: Some(shell.settings.visible.get()),
                    ..Default::default()
                })
                .w(move || px(if narrow.get() { 40.0 } else { 42.0 }))
                .h(px(36.0))
                .rounded_full()
                .bg(move || {
                    if shell.settings.visible.get() {
                        rgb(Palette::current().accent_soft)
                    } else {
                        rgba(0)
                    }
                })
                .hover(|s| s.bg(|| rgb(Palette::current().accent_soft)))
                .child(dynamic(move || {
                    let palette = Palette::current();
                    icon(
                        settings::GEAR,
                        if shell.settings.visible.get() {
                            settings::selected_tab_ink(palette)
                        } else {
                            palette.muted
                        },
                        19.0,
                    )
                })),
        )
}

fn route_label(route: AppRoute, i18n: &I18n) -> String {
    match route {
        AppRoute::Home => i18n.t("nav-home"),
        AppRoute::Libraries => i18n.t("nav-libraries"),
        AppRoute::About => i18n.t("nav-about"),
        _ => TOOLS
            .iter()
            .find(|tool| tool.route == route)
            .map_or_else(String::new, |tool| tool.label.to_owned()),
    }
}
