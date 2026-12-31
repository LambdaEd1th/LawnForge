//! One scene in logical pixels shared by AppKit and Web. The transparent
//! margin of the bundled sprite is cropped before drawing the folder flap.
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::prelude::*;
use std::{fmt::Write, sync::OnceLock};

use crate::ui::{Palette, mix};

const WIDTH: f32 = 360.0;
const HEIGHT: f32 = 284.0;

fn backdrop(p: Palette) -> String {
    let ink = mix(p.accent, 0x10211f, 65);
    let shade = mix(p.accent, 0x103c37, 28);
    let arc = mix(
        p.accent,
        if p.dark { 0x36363a } else { 0xffffff },
        if p.dark { 56 } else { 58 },
    );
    let mut dots = String::new();
    for x in (18..361).step_by(18) {
        for y in (0..286).step_by(18) {
            write!(dots, r#"<circle cx="{x}" cy="{y}" r="1.25"/>"#).unwrap();
        }
    }
    let mut sparks = String::new();
    for (x, y, s) in [
        (43, 115, 10),
        (82, 46, 6),
        (307, 230, 10),
        (278, 50, 8),
        (141, 16, 5),
    ] {
        write!(sparks,r#"<path transform="translate({x} {y}) scale({s})" d="M0-1Q.12-.13 1 0 Q.12.13 0 1 Q-.12.13-1 0Q-.12-.13 0-1"/>"#).unwrap();
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="360" height="284" viewBox="0 0 360 284">
    <g fill="#{ink:06x}" opacity=".28">{dots}</g>
    <path fill="#{arc:06x}" d="M132 37c47-30 130-7 149 27s48 47 43 100-50 76-95 80c-43 4-118 31-141-11s-3-77-6-106 6-62 50-90Z"/>
    <g transform="rotate(-14 188 146)" fill="none" stroke="#{ink:06x}" opacity=".32" stroke-width="1.6"><ellipse cx="188" cy="146" rx="165" ry="91"/></g>
    <g fill="#ffc243">{sparks}</g>
    <ellipse cx="196" cy="250" rx="110" ry="11" fill="#{ink:06x}" opacity=".14"/>
    <g transform="rotate(-6 176 175)">
     <path fill="#{shade:06x}" d="M72 117Q72 103 86 103h53c8 0 13 12 22 12h104q12 0 12 13v99q0 14-15 14H89Q72 241 72 224z"/>
     <path fill="#ffffff" opacity=".95" d="M83 137q0-11 11-11h165q11 0 11 11v82H83Z"/>
    </g>
    <g transform="rotate(-18 108 97)">
      <rect x="67" y="67" width="80" height="102" rx="12" fill="#ffdb89"/>
      <path d="M88 93l-8 7 8 7m22-14 8 7-8 7m-8-19-6 24" fill="none" stroke="#a96213" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/>
      <path d="M81 125h43m-43 11h28" fill="none" stroke="#d99c36" stroke-width="5" stroke-linecap="round"/>
    </g>
    <g transform="rotate(17 269 89)">
      <rect x="240" y="72" width="68" height="90" rx="10" fill="#b5a0f8"/>
      <circle cx="274" cy="102" r="18" fill="#f5edff"/>
      <path d="M270 95l11 7-11 7z" fill="#6940b6"/>
    </g>
    <g stroke="#{ink:06x}" stroke-width="3" stroke-linecap="round"><path d="M50 70l-9-6m18-5-2-10m8 171-9 7m18 1-4 11M289 49l6-10m5 21 11-4"/></g>
    </svg>"##
    )
}

fn front(p: Palette) -> String {
    let fill = mix(p.accent, 0xffffff, 9);
    let shade = mix(p.accent, 0x11342b, 32);
    let ink = mix(p.accent, 0x0b211c, 76);
    let edge = mix(p.accent, 0xffffff, 58);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="360" height="284" viewBox="0 0 360 284">
    <g transform="rotate(-6 176 175)">
     <path fill="#{shade:06x}" d="M73 224q0 18 16 18h176q15 0 17-15l15-72q3-14-12-14H108q-15 0-18 13Z"/>
     <path fill="#{fill:06x}" d="M74 222q1 16 17 16h175q12 0 15-14l15-72q3-14-12-14H109q-16 0-19 14z"/>
     <path d="M91 154q3-14 18-14h173" stroke="#{edge:06x}" stroke-width="4" fill="none" stroke-linecap="round"/>
     <rect x="110" y="158" width="43" height="9" rx="4.5" fill="#{ink:06x}" opacity=".72"/>
     <path fill="#{ink:06x}" d="M183 212q0-30-27-29 1 21 20 23l-10-13 14 12q3-28 33-27 1 28-26 29l15-19-19 19ZM159 213h48q-3 9-13 9h-23q-9 0-12-9"/>
    </g>
    <g transform="rotate(12 282 180)"><rect x="255" y="149" width="60" height="60" rx="21" fill="#497ce5"/>
    <path stroke="white" stroke-width="4" fill="none" stroke-linecap="round" d="M269 176v6m8-12v18m8-24v30m8-21v12m8-9v6"/></g>
    </svg>"##
    )
}

pub(super) fn scene(p: Palette, width: Memo<f32>) -> View {
    let scale = computed(move || {
        (width.get() * if width.get() < 520.0 { 0.54 } else { 0.49 } / WIDTH).min(1.08)
    });
    folder(p, scale).absolute().right_0().bottom(move || {
        px(if width.get() < 520.0 {
            2.0
        } else {
            (288.0 - HEIGHT * scale.get()) / 2.0
        })
    })
}

fn folder(p: Palette, scale: Memo<f32>) -> View {
    let side = move || 490.0 * scale.get();
    static SUNFLOWER: OnceLock<String> = OnceLock::new();
    let src = SUNFLOWER.get_or_init(|| {
        let bytes = include_bytes!("../../assets/home/sunflower-pam.webp");
        format!("data:image/webp;base64,{}", STANDARD.encode(bytes))
    });
    let layer = |s: String| {
        svg(format!("data:image/svg+xml;base64,{}", STANDARD.encode(s)))
            .absolute()
            .inset_0()
            .w_full()
            .h_full()
    };
    view()
        .w(move || px(WIDTH * scale.get()))
        .h(move || px(HEIGHT * scale.get()))
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .child(layer(backdrop(p)))
        .child(
            view()
                .test_id("lawnforge-home-preview-stage")
                .absolute()
                .left(move || px(114.0 * scale.get()))
                .top(move || px(21.0 * scale.get()))
                .w(move || px(148.0 * scale.get()))
                .h(move || px(192.0 * scale.get()))
                .overflow_hidden()
                .child(
                    image(src.clone())
                        .test_id("lawnforge-home-sunflower")
                        .absolute()
                        .left(percentage(0.5))
                        .top(percentage(0.5))
                        .ml(move || px(-side() / 2.0))
                        .mt(move || px(-side() / 2.0))
                        .size(move || px(side()))
                        .object_fit(ResizeMode::Contain),
                ),
        )
        .child(layer(front(p)))
}
