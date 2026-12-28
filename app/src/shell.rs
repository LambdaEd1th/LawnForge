use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::{
    element::{LinkedSignal, linked_signal},
    prelude::*,
};

use crate::{
    bnk_page,
    bnk_workspace::Workspace as BnkWorkspace,
    compiled_page, compiled_workspace,
    crypt_page::{CryptWorkspace, crypt_page},
    home::{Dashboard, dashboard, libraries},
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
    ui::{
        Palette, appearance_motion,
        dialog::{FILES_SHORTCUT, OPEN_SHORTCUT},
        theme::Accent,
    },
    wem_page,
    wem_workspace::Workspace as WemWorkspace,
    workspaces::archives::{
        Kind as ArchiveKind, Workspace as ArchiveWorkspace, page as archive_page,
    },
    workspaces::pam::{PamWorkspace, pam_page},
    workspaces::rsb::{RsbWorkspace, preview_overlay, rsb_page},
    workspaces::rton::{RtonWorkspace, rton_page},
};

pub(crate) mod desk;
mod search;
mod shortcuts;
mod sidebar;
mod topbar;

#[derive(Clone, Copy)]
pub(crate) struct Shell {
    route: Signal<AppRoute>,
    sidebar: LinkedSignal<bool>,
    nav_focus: sidebar::Focus,
    settings: Settings,
    search: topbar::Popup,
    shortcuts: topbar::Popup,
    pub(crate) dashboard: Dashboard,
    pub(crate) desk: desk::Desk,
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
    fn overlay_open(self) -> bool {
        self.settings.visible.get()
            || self.search.visible.get()
            || self.shortcuts.visible.get()
            || self.desk.sheet.get().is_some()
    }

    fn ready(self) -> bool {
        !untracked(|| self.overlay_open()) && !self.desk.io.busy.get_untracked()
    }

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
        self.dashboard.visit(route);
        self.route.set(route);
        if window().width.0 <= 1200.0 || route.tool().is_some() {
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
        batch(|| {
            self.open(kind.into());
            match kind {
                ToolKind::Rsb => self.rsb.open_extracted(files),
                ToolKind::RsbPatch => self.rsb_patch.open_extracted(files),
                ToolKind::Smf => self.smf.open_extracted(files),
                ToolKind::CryptData => self.crypt.open_extracted(files),
                ToolKind::Wem => self.wem.open_extracted(files),
                ToolKind::Bnk => self.bnk.open_extracted(files),
                ToolKind::Newton => self.newton.open_extracted(files),
                ToolKind::Particle => self.particle.open_extracted(files),
                ToolKind::Reanim => self.reanim.open_extracted(files),
                ToolKind::Pak => self.pak.open_extracted(files),
                ToolKind::Dzip => self.dzip.open_extracted(files),
                ToolKind::Rton => self
                    .rton
                    .open_extracted(files, i18n::RtonI18n::new(self.locale.get_untracked())),
                ToolKind::Pam => self.pam.open_extracted(files),
                ToolKind::CompiledText => self.compiled.open_extracted(files),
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
    Accent::load();
    let appearance = preferences::appearance();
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
        search: topbar::Popup::new(),
        shortcuts: topbar::Popup::new(),
        dashboard: Dashboard::new(),
        desk: desk::Desk::new(),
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
        pam: PamWorkspace::new(height),
    };
    search::bind_shortcut(shell);
    shortcuts::bind(shell);
    // A tool owns its own Cmd/Ctrl+O and its native picker filters.
    effect(move || {
        if matches!(
            shell.route.get(),
            AppRoute::Home | AppRoute::About | AppRoute::Libraries
        ) {
            on_key(OPEN_SHORTCUT, move |_| shell.browse());
        }
    });
    on_key(FILES_SHORTCUT, move |_| {
        shell.show_sheet(desk::Sheet::Documents)
    });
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
        // A compact rail overlays full-width content. A docked rail shares the row.
        if compact.get() {
            width.get()
        } else {
            width.get() - if docked.get() { 292.0 } else { 24.0 }
        }
    });
    let rton_active = computed(move || shell.route.get() == AppRoute::Rton);
    let rton_shortcuts = computed(move || {
        rton_active.get() && !shell.overlay_open() && !(open.get() && compact.get())
    });
    let compiled_active = computed(move || shell.route.get() == AppRoute::CompiledText);
    let smf_active = computed(move || shell.route.get() == AppRoute::Smf);
    let wem_active = computed(move || shell.route.get() == AppRoute::Wem);
    let particle_active = computed(move || shell.route.get() == AppRoute::Particle);
    let reanim_active = computed(move || shell.route.get() == AppRoute::Reanim);
    let root = appearance_motion::colors(
        view()
            .test_id("lawnforge-shell")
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
        .child(topbar::bar(shell, open, compact, narrow, theme_ready))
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
                            move || tool_backdrop(narrow),
                        ))
                        // Changing the route or shell layout never reconstructs a
                        // mounted RTON Editor, which owns the user's undo history.
                        .child(rton_page(
                            shell.rton,
                            rton_active,
                            rton_shortcuts,
                            content_width,
                            width,
                            height,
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
                        ))
                        .child(reanim_page::page(
                            shell.reanim,
                            reanim_active,
                            content_width,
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
                                    libraries(shell, palette, i18n, content_width, viewport_width)
                                        .into_element()
                                }
                                AppRoute::About => {
                                    crate::about::page(shell, palette, i18n, content_width)
                                        .into_element()
                                }
                                AppRoute::CryptData => {
                                    crypt_page(shell.crypt, palette, content_width).into_element()
                                }
                                AppRoute::Rsb => {
                                    rsb_page(shell.rsb, palette, content_width, height)
                                        .into_element()
                                }
                                AppRoute::RsbPatch => rsb_patch_page::page(
                                    shell.rsb_patch,
                                    palette,
                                    content_width,
                                    viewport_width,
                                    height,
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
                                AppRoute::Pam => pam_page(
                                    shell.pam,
                                    palette,
                                    content_width,
                                    height,
                                    shell.locale.get(),
                                )
                                .into_element(),
                                _ => view().hidden().into_element(),
                            }
                        })),
                ),
        )
        .child(dynamic(move || {
            shell.desk.sheet.get().map(|page| {
                desk::overlay(
                    shell,
                    page,
                    Palette::current(),
                    I18n::new(shell.locale.get()),
                )
            })
        }))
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
            shell
                .search
                .visible
                .get()
                .then(|| search::panel(shell, Palette::current(), I18n::new(shell.locale.get())))
        }))
        .child(dynamic(move || {
            shell.shortcuts.visible.get().then(|| {
                shortcuts::panel(
                    shell.shortcuts,
                    Palette::current(),
                    I18n::new(shell.locale.get()),
                )
            })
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

fn tool_backdrop(narrow: Memo<bool>) -> View {
    view()
        .test_id("lawnforge-tool-backdrop")
        .absolute()
        .inset_0()
        .rounded(move || px(if narrow.get() { 22.0 } else { 28.0 }))
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .accessible(false)
        .bg(|| rgb(Palette::current().background))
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

/// Position workspace sheets below the top bar and beside any pinned sidebar.
pub(crate) fn workspace_origin(viewport_width: f32, content_width: f32) -> [f32; 2] {
    [
        (viewport_width - content_width - 24.0).max(0.0),
        topbar_bottom(viewport_width) + 12.0,
    ]
}

fn route_label(route: AppRoute, i18n: &I18n) -> String {
    match route {
        AppRoute::Home => i18n.t("nav-home"),
        AppRoute::Libraries => i18n.t("nav-libraries"),
        AppRoute::About => i18n.t("nav-about"),
        _ => route
            .tool()
            .map_or_else(String::new, |tool| tool.label.to_owned()),
    }
}
