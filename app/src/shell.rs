use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::{
    element::{LinkedSignal, StyleRefinement, linked_signal},
    prelude::*,
};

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
    ui::{Palette, appearance_motion, button, icon_with_stroke, island, label},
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
    sidebar: LinkedSignal<bool>,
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
            self.sidebar.set(false);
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
    let shell = Shell {
        route: signal(AppRoute::Home),
        // User toggles survive resizes within one layout. Crossing the
        // breakpoint restores that layout's default in the same update.
        sidebar: linked_signal(move || !compact.get()),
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
    let open = computed(move || shell.sidebar.get());
    let docked = computed(move || open.get() && !compact.get());
    let previous_docked = stored(docked.get_untracked());
    effect(move || {
        let docked = docked.get();
        if previous_docked.replace(docked) != docked && !reduce_motion() {
            shell.nav_focus.animate_content_inset();
        }
    });
    let content_width = computed(move || {
        // The Dioxus content viewport is edge-to-edge whenever the sidebar
        // overlays it. Only the floating top bar keeps its 12px margin.
        if compact.get() {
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
    let smf_active = computed(move || shell.route.get() == AppRoute::Smf);
    let wem_active = computed(move || shell.route.get() == AppRoute::Wem);
    let particle_active = computed(move || shell.route.get() == AppRoute::Particle);
    let reanim_active = computed(move || shell.route.get() == AppRoute::Reanim);
    let root = appearance_motion::colors(
        view()
            .test_id("lawnforge-shell")
            // Match the original shell's grayscale text, including macOS,
            // without changing font weights or native text measurements.
            .font_smoothing(nsh_core::FontSmoothing::Antialiased)
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .bg(|| rgb(Palette::current().background)),
        appearance_motion::BACKGROUND_MS,
        theme_ready,
    );
    root.p(px(12.0))
        // The original mobile viewport ends 7px above the window. Keep
        // content, overlays and the draggable handle on this same rail.
        .pb(move || px(if narrow.get() { 7.0 } else { 12.0 }))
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
                .mx(move || px(if compact.get() { -12.0 } else { 0.0 }))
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
                        .test_id("lawnforge-content")
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .accessibility_elements_hidden(move || open.get() && compact.get())
                        .child(when(
                            move || {
                                !matches!(
                                    shell.route.get(),
                                    AppRoute::Home | AppRoute::Libraries | AppRoute::About
                                )
                            },
                            move || tool_backdrop(shell.route, compact, narrow, theme_ready),
                        ))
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
                            width,
                            height,
                        ))
                        .child(smf_page::page(shell.smf, smf_active, width, height))
                        .child(wem_page::page(
                            shell.wem,
                            wem_active,
                            width,
                            height,
                            content_width,
                        ))
                        .child(particle_page::page(
                            shell.particle,
                            particle_active,
                            content_width,
                            width,
                            height,
                        ))
                        .child(reanim_page::page(
                            shell.reanim,
                            reanim_active,
                            content_width,
                            width,
                            height,
                        ))
                        .child(dynamic(move || {
                            let palette = Palette::current();
                            let i18n = I18n::new(shell.locale.get());
                            // A docked desktop and a tablet can have the same
                            // content width but different viewport breakpoints.
                            let viewport_width = width.get();
                            let content_width = content_width.get();
                            match shell.route.get() {
                                AppRoute::Home => {
                                    dashboard(shell, palette, &i18n, content_width, viewport_width)
                                        .into_element()
                                }
                                AppRoute::Libraries => {
                                    libraries(palette, i18n, content_width, viewport_width)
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
                                AppRoute::RsbPatch => rsb_patch_page::page(
                                    shell.rsb_patch,
                                    palette,
                                    content_width,
                                    viewport_width,
                                )
                                .into_element(),
                                AppRoute::Pak => {
                                    archive_page(shell.pak, palette, content_width).into_element()
                                }
                                AppRoute::Dzip => {
                                    archive_page(shell.dzip, palette, content_width).into_element()
                                }
                                AppRoute::Bnk => bnk_page::page(
                                    shell.bnk,
                                    palette,
                                    content_width,
                                    viewport_width,
                                    height,
                                )
                                .into_element(),
                                AppRoute::Newton => {
                                    newton_page::page(shell.newton, palette, content_width)
                                        .into_element()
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

fn tertiary_wash() -> Rgba {
    rgba(if dark() { 0x2c3f4f12 } else { 0xebf6ff12 })
}

// The original .ui-tool-page owns these two lights, independently of the
// shell background. Clip just the decoration, never a drawer or its handle.
fn tool_backdrop(
    route: Signal<AppRoute>,
    compact: Memo<bool>,
    narrow: Memo<bool>,
    theme_ready: Memo<bool>,
) -> View {
    let glow = |diameter| {
        view()
            .absolute()
            .size(px(diameter))
            .rounded_full()
            .blur(px(70.0))
    };
    view()
        .test_id("lawnforge-tool-backdrop")
        .absolute()
        .inset_0()
        .left(move || {
            let drawer = matches!(
                route.get(),
                AppRoute::Rsb
                    | AppRoute::RsbPatch
                    | AppRoute::Pak
                    | AppRoute::Dzip
                    | AppRoute::Rton
                    | AppRoute::Pam
                    | AppRoute::Bnk
                    | AppRoute::Newton
            );
            px(if drawer && !compact.get() { -12.0 } else { 0.0 })
        })
        .rounded(move || px(if narrow.get() { 22.0 } else { 28.0 }))
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .accessible(false)
        .child(
            glow(260.0)
                .left(percentage(0.12))
                .top(px(-100.0))
                .bg(rgba(0x33ccbb17)),
        )
        .child(appearance_motion::colors(
            glow(320.0)
                .right(percentage(0.04))
                .bottom(px(-130.0))
                .bg(tertiary_wash),
            appearance_motion::BACKGROUND_MS,
            theme_ready,
        ))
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
    let circle = |diameter| {
        view()
            .absolute()
            .size(px(diameter))
            .rounded_full()
            .blur(px(4.0))
    };
    view()
        .test_id("lawnforge-backdrop")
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
                .bg(tertiary_wash),
            appearance_motion::BACKGROUND_MS,
            theme_ready,
        ))
}

fn topbar_height(narrow: bool) -> f32 {
    if narrow { 58.0 } else { 64.0 }
}

pub(crate) fn topbar_bottom(viewport_width: f32) -> f32 {
    12.0 + topbar_height(viewport_width <= 720.0)
}

pub(crate) fn topbar_radius(narrow: bool) -> f32 {
    if narrow { 20.0 } else { 28.0 }
}

/// The shared drawer extends to the viewport's left margin. Only a
/// sidebar docked beside the workspaces displaces that margin.
pub(crate) fn drawer_workspace_origin(viewport_width: f32, content_width: f32) -> [f32; 2] {
    [
        (viewport_width - content_width - 24.0).max(0.0),
        topbar_bottom(viewport_width) + 12.0,
    ]
}

// Both header actions were IconButtons in the reference; leave the perimeter
// clear for pointer interaction and show the accent only for visible focus.
fn topbar_focus(style: StyleRefinement) -> StyleRefinement {
    style
        .outline(px(2.0))
        .outline_color(|| rgb(Palette::current().accent))
        .outline_offset(px(2.0))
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
    appearance_motion::colors(island(), appearance_motion::CHROME_MS, theme_ready)
        .test_id("lawnforge-topbar")
        .rounded(move || px(topbar_radius(narrow.get())))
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
                    .test_id("lawnforge-nav-toggle")
                    .group_named("nav-toggle")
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
                    .focus_visible(topbar_focus)
                    .transition_colors()
                    .duration(160.0)
                    .ease_bezier(0.25, 0.1, 0.25, 1.0)
                    .style_when(reduce_motion, |s| s.transition_none())
                    .hover(|s| s.bg(|| rgb(Palette::current().control_hover)))
                    .active(|s| {
                        s.opacity(1.0)
                            .bg(|| rgb(if dark() { 0x303235 } else { 0xe2e4e6 }))
                    })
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
                                    .group_hover_named("nav-toggle", |s| {
                                        s.bg(|| rgb(Palette::current().ink))
                                    })
                            })),
                    ),
                )
                .child(
                    button("", move || shell.open(AppRoute::Home))
                        .label(move || SharedString::from(i18n().t("app-name")))
                        .test_id("lawnforge-home")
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
                                text(move || {
                                    let section = match shell.route.get() {
                                        AppRoute::Home => "nav-overview",
                                        AppRoute::Libraries | AppRoute::About => "nav-developer",
                                        _ => "nav-workspaces",
                                    };
                                    SharedString::from(i18n().t(section))
                                })
                                .text_size(px(12.0))
                                .font_weight(FontWeight(400))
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
                .test_id("lawnforge-settings-open")
                .group_named("settings-trigger")
                .element_ref(&shell.settings.trigger)
                .focusable(true)
                .accessibility_state(move || AccessibilityState {
                    expanded: Some(shell.settings.visible.get()),
                    ..Default::default()
                })
                .w(px(42.0))
                .h(px(36.0))
                .rounded_full()
                .focus_visible(topbar_focus)
                .bg(move || {
                    if shell.settings.visible.get() {
                        rgb(Palette::current().accent_soft)
                    } else {
                        rgba(0)
                    }
                })
                .transition_colors()
                .duration(160.0)
                .ease_bezier(0.25, 0.1, 0.25, 1.0)
                .style_when(reduce_motion, |s| s.transition_none())
                .active(|s| s.opacity(1.0))
                .hover(|s| s.bg(|| rgb(Palette::current().accent_soft)))
                .child(dynamic(move || {
                    let palette = Palette::current();
                    let selected = settings::selected_tab_ink(palette);
                    let gear = |color| icon_with_stroke(settings::GEAR, color, 19.0, 2.0);
                    view()
                        .relative()
                        .size(px(19.0))
                        .accessibility_elements_hidden(true)
                        .pointer_events(PointerEvents::None)
                        .child(
                            gear(palette.muted)
                                .opacity(move || {
                                    if shell.settings.visible.get() {
                                        0.0_f32
                                    } else {
                                        1.0
                                    }
                                })
                                .group_hover_named("settings-trigger", |s| s.opacity(0.0)),
                        )
                        .child(
                            gear(selected)
                                .absolute()
                                .inset_0()
                                .opacity(move || {
                                    if shell.settings.visible.get() {
                                        1.0_f32
                                    } else {
                                        0.0
                                    }
                                })
                                .group_hover_named("settings-trigger", |s| s.opacity(1.0)),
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
