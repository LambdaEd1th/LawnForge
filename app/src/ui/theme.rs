//! A seed affects actions, selection and illustration. Neutral surfaces and
//! the meaning of error, warning and file-format colors stay consistent.
use nsh_core::prelude::*;

use super::{Palette, mix};
use crate::preferences::{self, Preference};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Accent {
    #[default]
    Mint,
    Sky,
    Iris,
    Rose,
    Mango,
    Leaf,
}

impl Accent {
    pub(crate) const ALL: [Self; 6] = [
        Self::Mint,
        Self::Sky,
        Self::Iris,
        Self::Rose,
        Self::Mango,
        Self::Leaf,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Mint => "mint",
            Self::Sky => "sky",
            Self::Iris => "iris",
            Self::Rose => "rose",
            Self::Mango => "mango",
            Self::Leaf => "leaf",
        }
    }

    pub(crate) fn load() {
        let stored = preferences::read(Preference::Accent);
        let accent = Self::ALL
            .into_iter()
            .find(|s| Some(s.key()) == stored.as_deref());
        global::<Self>().set(accent.unwrap_or_default());
    }

    pub(crate) fn select(self) {
        preferences::save(Preference::Accent, self.key());
        global::<Self>().set(self);
    }

    pub(crate) fn fill(self) -> u32 {
        match self {
            Self::Mint => 0x33ccbb,
            Self::Sky => 0x66baff,
            Self::Iris => 0xb4a1ff,
            Self::Rose => 0xff92ae,
            Self::Mango => 0xffc153,
            Self::Leaf => 0x98d76b,
        }
    }

    // Text uses a stronger shade than the bright seed in light mode.
    fn tones(self, dark: bool) -> (u32, u32, u32) {
        let (on_light, on_dark, ink) = match self {
            Self::Mint => (0x007568, 0x6cf8e6, 0x005d54),
            Self::Sky => (0x12649b, 0x9ad1ff, 0x064d7b),
            Self::Iris => (0x6644b2, 0xd0bfff, 0x4d3388),
            Self::Rose => (0xa13a5e, 0xffb2c8, 0x86284b),
            Self::Mango => (0x895600, 0xffd58c, 0x684100),
            Self::Leaf => (0x38681c, 0xb3ec89, 0x28520f),
        };
        if dark {
            // The two brightest seeds need less tint under secondary row text.
            let tint = match self {
                Self::Mango | Self::Leaf => 19,
                _ => 22,
            };
            (
                on_dark,
                mix(0x1a1b1d, self.fill(), tint),
                mix(self.fill(), 0xffffff, 50),
            )
        } else {
            (on_light, mix(0xffffff, self.fill(), 15), ink)
        }
    }
}

impl Palette {
    pub(crate) fn current() -> Self {
        Self::for_accent(global::<Accent>().get(), dark())
    }

    pub(crate) fn for_accent(seed: Accent, dark: bool) -> Self {
        let (accent_text, accent_soft, on_soft) = seed.tones(dark);
        let tone = |light, night| if dark { night } else { light };
        Self {
            dark,
            background: tone(0xf4f5f6, 0x121314),
            card: tone(0xffffff, 0x151618),
            surface: tone(0xf8f9f9, 0x1a1b1d),
            control: tone(0xeff0f1, 0x1f2023),
            control_hover: tone(0xe9eaec, 0x27292b),
            ink: tone(0x17181a, 0xeceef0),
            muted: tone(0x5a5e64, 0xa5a8ad),
            faint: tone(0x646970, 0x93979e),
            border: tone(0xdddfe2, 0x303235),
            accent: seed.fill(),
            accent_text,
            accent_soft,
            on_soft,
            warning: tone(0x7e5700, 0xfbbf24),
            error: tone(0xba1a1a, 0xff897d),
        }
    }

    pub(crate) const ON_ACCENT: u32 = 0x10211f;

    pub(crate) fn tool_surface(self) -> u32 {
        if self.dark { self.surface } else { self.card }
    }

    pub(crate) fn strong_surface(self) -> u32 {
        if self.dark { self.control } else { self.card }
    }

    /// The seed is bright enough against dark surfaces. Light surfaces need
    /// the deeper tone of the same hue for a visible keyboard focus ring.
    pub(crate) fn focus(self) -> u32 {
        if self.dark {
            self.accent
        } else {
            self.accent_text
        }
    }

    pub(crate) fn status_surface(self) -> u32 {
        mix(self.tool_surface(), self.accent_text, 6)
    }

    /// Intermediate emphasis between the soft selection and the active hit.
    pub(crate) fn search_match(self) -> u32 {
        mix(self.tool_surface(), self.accent, 32)
    }

    /// Keep syntax ink legible. Hex can recolor its foreground, but the
    /// text editor draws syntax tokens above the selection background.
    pub(crate) fn text_selection(self) -> u32 {
        mix(self.card, self.accent, if self.dark { 21 } else { 26 })
    }

    pub(crate) fn marker(self) -> u32 {
        if self.dark {
            mix(self.surface, self.accent, 42)
        } else {
            self.accent
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: u32) -> f64 {
        let linear = |shift: u32| {
            let v = ((c >> shift) & 255) as f64 / 255.;
            if v < 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
    }

    #[test]
    fn readable_action_and_selection_text_in_every_scheme() {
        for seed in Accent::ALL {
            for dark in [false, true] {
                let p = Palette::for_accent(seed, dark);
                for (ink, fill) in [
                    (p.on_soft, p.accent_soft),
                    (Palette::ON_ACCENT, p.accent),
                    (p.accent_text, p.tool_surface()),
                    (p.ink, p.marker()),
                    (p.ink, p.search_match()),
                    (p.ink, p.text_selection()),
                    (p.faint, p.tool_surface()),
                    (p.faint, p.card),
                    (p.faint, p.control_hover),
                    (p.focus(), p.background),
                    (p.focus(), p.tool_surface()),
                    (p.muted, p.control),
                    (p.muted, p.control_hover),
                    (p.muted, p.tool_surface()),
                    (p.muted, p.accent_soft),
                    (p.muted, p.status_surface()),
                    (p.warning, p.status_surface()),
                    (p.error, p.status_surface()),
                    (p.background, p.error), // Destructive dialog action.
                    (p.background, p.ink),   // Inverse tooltip surface.
                ] {
                    let (a, b) = (luminance(ink), luminance(fill));
                    assert!(
                        (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                        "{seed:?} {ink:06x} on {fill:06x}"
                    );
                }
            }
        }
    }
}
