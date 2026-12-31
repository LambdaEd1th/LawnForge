//! File-specific hints alongside the picker. Selecting a topic is safe even
//! while a workspace is busy. Only the adjacent file actions start an import.
use nsh_core::{LiveRegion, prelude::*};

use super::{Palette, ToolKind};
use crate::tool_registry::ToolDescriptor;
use crate::ui::{icon, label, studio};

const TIP: &str = "M9 18v-1a7 7 0 1 1 6 0v1H9zm1 4h4M9 9a3 3 0 0 1 3-3";

fn topics(kind: ToolKind) -> [&'static str; 2] {
    use ToolKind::*;
    match kind {
        Rsb => ["RSG", "PTX"],
        RsbPatch => ["RSBP", "RSG"],
        Pak => ["PAK", "XCTD"],
        Dzip => [".dz", ".001"],
        Smf => ["SMF", "MD5 Tag"],
        CompiledText => ["Seed", "SMF"],
        CryptData => [".cdat", "CRYPT_RES"],
        Rton => ["JSON", "Hex"],
        Pam => ["PAM + PNG", "APNG / WebP"],
        Particle => ["Particle", "Trail"],
        Reanim => ["REANIM", "XFL"],
        Wem => ["WEM", "WAV / Ogg / Opus"],
        Bnk => ["HIRC", "WEM"],
        Newton => ["NEWTON", "RSB"],
    }
}

pub(super) fn panel(p: Palette, tool: ToolDescriptor) -> View {
    let active = signal(0);
    let tips = [1, 2].map(|n| nsh_core::t!(&format!("studio-guide-{}-{n}", tool.slug)));
    let heading = nsh_core::t!("studio-guide");
    let tabs = studio::rail(p).test_id("workspace-guide-topics").children(
        topics(tool.kind).into_iter().enumerate().map(|(i, name)| {
            studio::secondary_segment(p, name, move || active.get() == i, move || active.set(i))
                .test_id(&format!("workspace-guide-{}", i + 1))
                .label(format!("{heading} · {name}"))
                .flex_1()
                .px(px(5.0))
        }),
    );
    let (ink, _) = crate::home::family_colors(tool.family, p);
    view()
        .w_full()
        .max_w(px(400.0))
        .px(|| {
            px(if window().width.0 <= 560.0 {
                12.0
            } else {
                20.0
            })
        })
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(icon(TIP, ink, 17.0))
                .child(label(heading, 13.0, 650, ink).test_id("workspace-guide-heading")),
        )
        .child(tabs)
        .child(
            text(move || SharedString::from(tips[active.get()].clone()))
                .px(px(3.0))
                .test_id("workspace-guide-text")
                .accessibility_live_region(|| LiveRegion::Polite)
                .min_h(px(60.0))
                .text_size(px(13.0))
                .line_height(px(20.0))
                .text_color(rgb(p.ink)),
        )
}
