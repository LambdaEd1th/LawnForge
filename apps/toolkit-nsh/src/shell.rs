use nsh_core::prelude::*;
use toolkit_ui::{ToolFile, ToolKind};

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
use crate::{pam_page::pam_page, pam_workspace::PamWorkspace};

use crate::{
    archive_model::Kind as ArchiveKind,
    archive_page,
    archive_workspace::Workspace as ArchiveWorkspace,
    bnk_page,
    bnk_workspace::Workspace as BnkWorkspace,
    compiled_page, compiled_workspace,
    crypt_page::{CryptWorkspace, crypt_page},
    home::{dashboard, libraries},
    i18n::{self, I18n, LANGUAGES},
    navigation::AppRoute,
    newton_page,
    newton_workspace::Workspace as NewtonWorkspace,
    open_in_tool::OpenInTool,
    particle_page::{self, ParticleWorkspace},
    preferences::{self, Preference},
    reanim_page,
    reanim_workspace::ReanimWorkspace,
    rsb_page::rsb_page,
    rsb_patch_page, rsb_patch_workspace,
    rsb_workspace::RsbWorkspace,
    rton_page::rton_page,
    rton_workspace::RtonWorkspace,
    smf_page::{self, SmfWorkspace},
    tool_registry::TOOLS,
    ui::{Palette, button, card, icon, island, label},
    wem_page,
    wem_workspace::Workspace as WemWorkspace,
};

const MENU_ICON: &str = "M3 6h18M3 12h12M3 18h18";
const SETTINGS_ICON: &str = "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z M10 2h4l1 3 3 1 3-1 2 4-2 2v3l2 2-2 4-3-1-3 1-1 3h-4l-1-3-3-1-3 1-2-4 2-2v-3L1 9l2-4 3 1 3-1Z";

#[derive(Clone, Copy)]
pub(crate) struct Shell {
    route: Signal<AppRoute>,
    sidebar: Signal<Option<bool>>,
    settings: Signal<bool>,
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
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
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
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        if route != AppRoute::Pam {
            self.pam.stop();
        }
        self.route.set(route);
        if window().width.0 <= 1200.0 || TOOLS.iter().any(|tool| tool.route == route) {
            self.sidebar.set(Some(false));
        }
    }

    fn destination_busy(self, kind: ToolKind) -> bool {
        match kind {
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
            ToolKind::Pak => self.pak.io.busy.get() || self.pak.dialog.with(Option::is_some),
            ToolKind::Dzip => self.dzip.io.busy.get() || self.dzip.dialog.with(Option::is_some),
            ToolKind::Rton => self.rton.busy.get(),
            #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
            ToolKind::Pam => self.pam.busy.get(),
            ToolKind::CompiledText => self.compiled.io.busy.get(),
            _ => false,
        }
    }

    fn open_extracted(self, kind: ToolKind, files: Vec<ToolFile>) {
        batch(|| match kind {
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
            #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
            ToolKind::Pam => {
                self.open(AppRoute::Pam);
                self.pam.open_extracted(files);
            }
            ToolKind::CompiledText => {
                self.open(AppRoute::CompiledText);
                self.compiled.open_extracted(files);
            }
            _ => {}
        });
    }
}

pub(crate) fn available(route: AppRoute) -> bool {
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    if route == AppRoute::Pam {
        return true;
    }
    matches!(
        route,
        AppRoute::Home
            | AppRoute::Libraries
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
            | AppRoute::Smf
            | AppRoute::CompiledText
    )
}

pub(crate) fn shell() -> impl IntoElement {
    let language = i18n::initialize();
    let appearance = preferences::appearance();
    if appearance != Appearance::System {
        set_color_scheme(appearance);
    }
    let open_in_tool = OpenInTool::new();
    let shell = Shell {
        route: signal(AppRoute::Home),
        sidebar: signal(None),
        settings: signal(false),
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
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        pam: PamWorkspace::new(),
    };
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
    let viewport_width = {
        let width = signal(window().width.0);
        // The Web host reports viewport changes from ResizeObserver. Remounting
        // the workspace's inputs inside that callback interrupts WebKit's
        // delivery of their own ResizeObserver notifications.
        effect(move || {
            let next = window().width.0;
            if next != untracked(|| width.get()) {
                drop(request_animation_frame(move |_| width.set(next)));
            }
        });
        width
    };
    #[cfg(target_arch = "wasm32")]
    let width = move || viewport_width.get();
    #[cfg(not(target_arch = "wasm32"))]
    let width = || window().width.0;
    let compact = computed(move || width() <= 1200.0);
    let narrow = computed(move || width() <= 720.0);
    let open = computed(move || shell.sidebar.get().unwrap_or(!compact.get()));
    let content_width = computed(move || {
        if narrow.get() {
            width()
        } else {
            width()
                - if open.get() && !compact.get() {
                    292.0
                } else {
                    24.0
                }
        }
    });
    let rton_active = computed(move || shell.route.get() == AppRoute::Rton);
    let compiled_active = computed(move || shell.route.get() == AppRoute::CompiledText);
    let particle_active = computed(move || shell.route.get() == AppRoute::Particle);
    let reanim_active = computed(move || shell.route.get() == AppRoute::Reanim);
    view()
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .bg(move || rgb(Palette::current().background))
        .p(px(12.0))
        .gap(px(12.0))
        .child(
            view()
                .absolute()
                .top(px(-220.0))
                .left(px(-20.0))
                .w(px(820.0))
                .h(px(630.0))
                .bg_radial()
                .gradient_from(rgba(0x33ccbb17))
                .gradient_to(rgba(0x33ccbb00))
                .gradient_to_position(percentage(0.65)),
        )
        .child(
            view()
                .absolute()
                .bottom(px(-360.0))
                .right(px(-160.0))
                .w(px(900.0))
                .h(px(850.0))
                .bg_radial()
                .gradient_from(rgba(0x6dbeff13))
                .gradient_to(rgba(0x6dbeff00))
                .gradient_to_position(percentage(0.65)),
        )
        .child(dynamic(move || {
            topbar(
                shell,
                Palette::current(),
                &I18n::new(shell.locale.get()),
                open.get(),
                narrow.get(),
            )
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .gap(px(12.0))
                .mx(move || px(if narrow.get() { -12.0 } else { 0.0 }))
                .child(dynamic(move || {
                    (open.get() && !compact.get()).then(|| {
                        sidebar(
                            shell,
                            Palette::current(),
                            &I18n::new(shell.locale.get()),
                            256.0,
                        )
                    })
                }))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        // Changing the route or shell layout never reconstructs a
                        // mounted RTON Editor, which owns the user's undo history.
                        .child(rton_page(
                            shell.rton,
                            rton_active,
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
                                    dashboard(shell, palette, &i18n, content_width, narrow.get())
                                        .into_element()
                                }
                                AppRoute::Libraries => libraries(palette, &i18n).into_element(),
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
                                    archive_page::page(shell.pak, palette, content_width)
                                        .into_element()
                                }
                                AppRoute::Dzip => {
                                    archive_page::page(shell.dzip, palette, content_width)
                                        .into_element()
                                }
                                AppRoute::Wem => {
                                    wem_page::page(shell.wem, palette, content_width).into_element()
                                }
                                AppRoute::Bnk => {
                                    bnk_page::page(shell.bnk, palette, content_width).into_element()
                                }
                                AppRoute::Newton => {
                                    newton_page::page(shell.newton, palette, content_width)
                                        .into_element()
                                }
                                AppRoute::Smf => {
                                    smf_page::page(shell.smf, palette, content_width).into_element()
                                }
                                #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
                                AppRoute::Pam => {
                                    pam_page(shell.pam, palette, content_width, shell.locale.get())
                                        .into_element()
                                }
                                _ => view().hidden().into_element(),
                            }
                        })),
                ),
        )
        .child(dynamic(move || {
            (open.get() && compact.get()).then(|| {
                let i18n = I18n::new(shell.locale.get());
                view()
                    .absolute()
                    .inset_0()
                    .child(
                        view()
                            .absolute()
                            .inset_0()
                            .bg(rgba(0x00000045))
                            .role(AccessibilityRole::Button)
                            .label(i18n.t("sidebar-close-navigation"))
                            .on_press(move || shell.sidebar.set(Some(false))),
                    )
                    .child(
                        sidebar(shell, Palette::current(), &i18n, 280.0)
                            .absolute()
                            .top(px(88.0))
                            .bottom(px(12.0))
                            .left(px(12.0)),
                    )
            })
        }))
        .child(dynamic(move || {
            shell
                .settings
                .get()
                .then(|| settings_panel(shell, Palette::current(), &I18n::new(shell.locale.get())))
        }))
}

fn topbar(shell: Shell, palette: Palette, i18n: &I18n, open: bool, narrow: bool) -> View {
    let route = shell.route.get();
    island(palette)
        .test_id("toolkit-topbar")
        .h(px(if narrow { 58.0 } else { 64.0 }))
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
                    button(i18n.t("topbar-toggle-navigation"), move || {
                        shell.sidebar.set(Some(!open));
                    })
                    .test_id("toolkit-nav-toggle")
                    .w(px(40.0))
                    .h(px(40.0))
                    .rounded(px(16.0))
                    .hover(|s| s.bg(rgb(palette.control)))
                    .child(icon(MENU_ICON, palette.muted, 18.0)),
                )
                .child(
                    button(i18n.t("app-name"), move || shell.open(AppRoute::Home))
                        .test_id("toolkit-home")
                        .child(label(i18n.t("app-name"), 13.0, 700, palette.ink)),
                )
                .child((!narrow).then(|| view().h(px(24.0)).w(px(1.0)).bg(rgb(palette.border))))
                .child((!narrow).then(|| label("Toolkit  /", 12.0, 500, palette.muted)))
                .child((!narrow).then(|| label(route_label(route, i18n), 12.0, 650, palette.ink))),
        )
        .child(
            button(i18n.t("topbar-open-settings"), move || {
                shell.settings.set(true)
            })
            .test_id("toolkit-settings-open")
            .w(px(40.0))
            .h(px(40.0))
            .rounded(px(16.0))
            .hover(|s| s.bg(rgb(palette.control)))
            .child(icon(SETTINGS_ICON, palette.muted, 17.0)),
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

fn sidebar(shell: Shell, palette: Palette, i18n: &I18n, width: f32) -> View {
    let group = |key| {
        label(i18n.t(key), 10.0, 700, palette.faint)
            .ml(px(12.0))
            .mt(px(5.0))
            .mb(px(8.0))
    };
    island(palette)
        .test_id("toolkit-sidebar")
        .w(px(width))
        .flex_shrink_0()
        .min_h(px(0.0))
        .p(px(10.0))
        .child(
            scroll()
                .flex_1()
                .gap(px(4.0))
                .child(group("nav-overview"))
                .child(nav_item(
                    shell,
                    palette,
                    AppRoute::Home,
                    "⌂",
                    i18n.t("nav-home"),
                    false,
                ))
                .child(group("nav-workspaces").mt(px(15.0)))
                .children(TOOLS.iter().map(|tool| {
                    nav_item(
                        shell,
                        palette,
                        tool.route,
                        tool.nav_glyph,
                        tool.label.to_owned(),
                        tool.experimental,
                    )
                }))
                .child(group("nav-developer").mt(px(15.0)))
                .child(nav_item(
                    shell,
                    palette,
                    AppRoute::Libraries,
                    "◇",
                    i18n.t("nav-libraries"),
                    false,
                ))
                .child(nav_item(
                    shell,
                    palette,
                    AppRoute::About,
                    "ⓘ",
                    i18n.t("nav-about"),
                    false,
                )),
        )
}

fn nav_item(
    shell: Shell,
    palette: Palette,
    route: AppRoute,
    glyph: &'static str,
    title: String,
    experimental: bool,
) -> View {
    let active = shell.route.get() == route;
    let color = if active {
        palette.accent_text
    } else {
        palette.muted
    };
    button(title.clone(), move || shell.open(route))
        .disabled(!available(route))
        .justify_start()
        .gap(px(16.0))
        .h(px(42.0))
        .rounded(px(12.0))
        .px(px(12.0))
        .bg(if active {
            rgb(palette.accent_soft)
        } else {
            rgba(0)
        })
        .hover(|s| s.bg(rgb(palette.control_hover)))
        .child(label(glyph, 12.0, 750, color).w(px(18.0)).text_center())
        .child(label(title, 12.0, 650, color).flex_1())
        .child(experimental.then(|| label("EXP", 8.0, 850, palette.warning)))
}

fn settings_panel(shell: Shell, palette: Palette, i18n: &I18n) -> View {
    view()
        .absolute()
        .inset_0()
        .justify_center()
        .items_center()
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(rgba(0x00000060))
                .on_press(move || shell.settings.set(false)),
        )
        .child(
            card(palette, 28.0)
                .test_id("toolkit-settings")
                .w(px((window().width.0 - 24.0).min(480.0)))
                .p(px(22.0))
                .gap(px(14.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(label(i18n.t("settings-title"), 20.0, 750, palette.ink))
                        .child(
                            button(i18n.t("settings-close"), move || shell.settings.set(false))
                                .test_id("toolkit-settings-close")
                                .w(px(32.0))
                                .h(px(32.0))
                                .child(label("×", 21.0, 600, palette.muted)),
                        ),
                )
                .child(label(i18n.t("settings-language"), 12.0, 650, palette.muted))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(LANGUAGES.map(|(code, name)| {
                            choice(
                                palette,
                                name.to_owned(),
                                shell.locale.get() == code,
                                move || {
                                    preferences::save(Preference::Locale, code);
                                    i18n::set(code);
                                    shell.locale.set(code);
                                },
                            )
                        })),
                )
                .child(label(
                    i18n.t("settings-appearance"),
                    12.0,
                    650,
                    palette.muted,
                ))
                .child(
                    view().flex_row().flex_wrap().gap(px(8.0)).children(
                        [
                            (Appearance::System, "appearance-system"),
                            (Appearance::Light, "appearance-light"),
                            (Appearance::Dark, "appearance-dark"),
                        ]
                        .map(|(appearance, key)| {
                            choice(
                                palette,
                                i18n.t(key),
                                shell.appearance.get() == appearance,
                                move || {
                                    shell.appearance.set(appearance);
                                    set_color_scheme(appearance);
                                    preferences::save_appearance(appearance);
                                },
                            )
                        }),
                    ),
                ),
        )
}

fn choice(palette: Palette, title: String, chosen: bool, action: impl Fn() + 'static) -> View {
    button(title.clone(), action)
        .px(px(12.0))
        .h(px(32.0))
        .rounded(px(8.0))
        .bg(rgb(if chosen {
            palette.accent_soft
        } else {
            palette.control
        }))
        .child(label(title, 12.0, 650, palette.ink))
}
