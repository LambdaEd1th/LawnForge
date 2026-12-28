//! Small vector scenes for opening files. The colorful paper elements use
//! the selected seed. Their shadows and strokes have dedicated tones so that
//! a light accent remains legible on a dark canvas.
use base64::{Engine, engine::general_purpose::STANDARD};

use super::{AppRoute, Palette};
use crate::ui::{icons, mix};

pub(super) fn source(p: Palette, route: AppRoute) -> String {
    use AppRoute::*;
    let a = p.accent;
    let deep = mix(Palette::ON_ACCENT, a, 24);
    let paper = mix(0xffffff, a, 8);
    let mid = mix(a, 0xffffff, 46);
    let contrast = match route {
        Rsb | Pak | Dzip | RsbPatch => 0xffca61,
        Pam | Particle | Reanim => 0xfa94b0,
        Wem | Bnk => 0xffad67,
        _ => 0x9fb6ff,
    };
    let image = match route {
        RsbPatch => format!(
            r##"
          <g transform="rotate(-10 80 78)">
            <rect x="49" y="30" width="78" height="95" rx="12" fill="#{deep:06x}"/>
            <path d="M62 48H101M62 60H91M62 72H96" stroke="#{paper:06x}" stroke-width="5" stroke-linecap="round"/>
            <path d="M65 99h21" stroke="#{contrast:06x}" stroke-width="6" stroke-linecap="round"/>
          </g>
          <g transform="rotate(8 149 76)">
            <rect x="108" y="36" width="78" height="95" rx="12" fill="#{a:06x}"/>
            <path d="M141 54H173M151 66H173M151 78H165" stroke="#{deep:06x}" stroke-width="5" stroke-linecap="round"/>
            <path d="M150 106h20m-10-10v20" stroke="#{deep:06x}" stroke-width="6" stroke-linecap="round"/>
          </g>
          <circle cx="113" cy="82" r="30" fill="#{contrast:06x}"/>
          <path d="M98 82h29m-11-11 11 11-11 11" fill="none" stroke="#{deep:06x}" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/>
        "##
        ),
        Pak => format!(
            r##"
          <g transform="rotate(-7 119 81)">
            <path d="M94 51V37Q94 27 104 27H133Q143 27 143 37V51" stroke="#{deep:06x}" stroke-width="9" fill="none"/>
            <rect x="52" y="45" width="137" height="84" rx="17" fill="#{deep:06x}"/>
            <rect x="52" y="39" width="137" height="83" rx="17" fill="#{a:06x}"/>
            <path d="M52 65H189" stroke="#{deep:06x}" stroke-width="9"/>
            <path d="M57 65H184" stroke="#{paper:06x}" stroke-width="4" stroke-dasharray="5 5"/>
            <rect x="133" y="59" width="18" height="13" rx="4" fill="#{contrast:06x}"/>
            <path d="M142 70L153 92Q155 97 149 98H135Q129 97 131 92Z" fill="#{contrast:06x}"/>
            <circle cx="142" cy="90" r="3" fill="#{deep:06x}"/>
            <rect x="68" y="83" width="41" height="24" rx="6" fill="#{paper:06x}"/>
            <path d="M78 92h20M78 99h11" stroke="#{deep:06x}" stroke-width="3.5" stroke-linecap="round"/>
          </g>
        "##
        ),
        Dzip => format!(
            r##"
          <g transform="rotate(-6 117 80)">
            <rect x="51" y="94" width="134" height="36" rx="12" fill="#{deep:06x}"/>
            <rect x="60" y="59" width="134" height="36" rx="12" fill="#{mid:06x}"/>
            <rect x="48" y="24" width="134" height="36" rx="12" fill="#{a:06x}"/>
            <path d="M66 42h50M78 77h50" stroke="#{deep:06x}" stroke-width="8" stroke-linecap="round"/>
            <path d="M69 112h50" stroke="#{paper:06x}" stroke-width="8" stroke-linecap="round"/>
            <path d="M156 42h7M163 77h7M156 112h7" stroke="#{paper:06x}" stroke-width="10" stroke-linecap="round"/>
          </g>
          <circle cx="167" cy="111" r="25" fill="#{contrast:06x}"/>
          <path d="M167 99V123M156 112L167 123 178 112" stroke="#{deep:06x}" fill="none" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>
        "##
        ),
        Smf => format!(
            r##"
          <path d="M60 49L119 21 181 48 181 108 121 139 60 111Z" fill="#{a:06x}"/>
          <path d="M60 49L119 21 181 48 121 79Z" fill="#{mid:06x}"/>
          <path d="M121 79L181 48V108L121 139Z" fill="#{deep:06x}"/>
          <path d="M83 38L143 68V94L159 86V60L99 31Z" fill="#{contrast:06x}"/>
          <path d="M64 71L121 98 177 69M64 91L121 118 177 88" stroke="#{paper:06x}" opacity=".55" fill="none" stroke-width="4"/>
          <circle cx="75" cy="103" r="27" fill="#{deep:06x}"/>
          <path d="M62 89v12h12M62 101l13-13M88 117v-12H76M88 105l-13 13" fill="none" stroke="#{paper:06x}" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/>
        "##
        ),
        CompiledText => format!(
            r##"
          <g transform="rotate(-5 112 79)">
            <rect x="50" y="30" width="140" height="97" rx="14" fill="#{deep:06x}"/>
            <path d="M50 44q0-14 14-14h112q14 0 14 14v10H50Z" fill="#{a:06x}"/>
            <path d="M65 42h0m11 0h0m11 0h0" stroke="#{deep:06x}" stroke-width="6" stroke-linecap="round"/>
            <path d="M69 71h52M83 85h62M83 99h27" stroke="#{paper:06x}" stroke-width="6" stroke-linecap="round"/>
            <path d="M138 71h25M69 99h2" stroke="#{contrast:06x}" stroke-width="6" stroke-linecap="round"/>
          </g>
          <g transform="rotate(8 158 109)">
            <rect x="125" y="87" width="72" height="47" rx="14" fill="#{a:06x}"/>
            <path d="M148 101l-10 10 10 10M174 101l10 10-10 10M164 99l-6 23" stroke="#{deep:06x}" fill="none" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>
          </g>
        "##
        ),
        CryptData => format!(
            r##"
          <g transform="rotate(9 115 80)">
            <path d="M81 80V55a34 34 0 0 1 68 0V80" stroke="#{deep:06x}" stroke-width="16" fill="none"/>
            <rect x="56" y="58" width="118" height="73" rx="18" fill="#{a:06x}"/>
            <circle cx="115" cy="88" r="11" fill="#{deep:06x}"/>
            <rect x="110" y="92" width="10" height="20" rx="4" fill="#{deep:06x}"/>
            <path d="M76 70h20" stroke="#{paper:06x}" stroke-width="6" stroke-linecap="round"/>
          </g>
          <g transform="rotate(-31 166 97)">
            <path d="M117 97h58M130 100v11m12-11v7" stroke="#{contrast:06x}" stroke-width="11" stroke-linecap="round"/>
            <circle cx="181" cy="97" r="18" fill="none" stroke="#{contrast:06x}" stroke-width="11"/>
          </g>
        "##
        ),
        Newton => format!(
            r##"
          <path d="M77 53V99Q77 111 89 111H157M77 53H157" fill="none" stroke="#{deep:06x}" stroke-width="9"/>
          <rect x="49" y="24" width="56" height="56" rx="16" transform="rotate(-9 77 52)" fill="#{deep:06x}"/>
          <rect x="133" y="29" width="57" height="48" rx="13" transform="rotate(7 161 53)" fill="#{a:06x}"/>
          <rect x="119" y="87" width="73" height="45" rx="13" transform="rotate(-4 155 109)" fill="#{contrast:06x}"/>
          <path d="M65 47H89M77 39V65M71 65H83" stroke="#{paper:06x}" fill="none" stroke-width="5" stroke-linecap="round"/>
          <path d="M149 53l9 9 16-18M134 104h42M134 116h21" stroke="#{deep:06x}" stroke-width="5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>
          <circle cx="77" cy="108" r="9" fill="#{a:06x}"/>
        "##
        ),
        Reanim => format!(
            r##"
          <rect x="47" y="42" width="146" height="83" rx="14" fill="#{deep:06x}"/>
          <path d="M63 65H177M63 85H177M63 105H177" stroke="#{mid:06x}" opacity=".6" stroke-width="6" stroke-linecap="round"/>
          <path d="M73 65h44M104 85h56M81 105h54" stroke="#{a:06x}" stroke-width="12" stroke-linecap="round"/>
          <path d="M75 57l8 8-8 8-8-8ZM160 77l8 8-8 8-8-8ZM92 97l8 8-8 8-8-8Z" fill="#{paper:06x}"/>
          <path d="M119 39V128" stroke="#{contrast:06x}" stroke-width="5" stroke-linecap="round"/>
          <path d="M104 28Q104 23 109 23H129Q134 23 134 28V39L119 51 104 39Z" fill="#{contrast:06x}"/>
        "##
        ),
        Particle => format!(
            r##"
          <path d="M49 125Q63 60 156 42M68 134Q89 82 144 74M94 132Q105 107 146 102" stroke="#{a:06x}" stroke-width="9" fill="none" stroke-linecap="round"/>
          <g transform="rotate(10 154 53)">
            <path d="M154 15Q157 48 194 54Q158 59 154 96Q148 59 114 54Q148 49 154 15Z" fill="#{deep:06x}"/>
            <path d="M154 35Q156 52 173 54Q156 56 154 73Q152 56 135 54Q152 52 154 35Z" fill="#{paper:06x}"/>
          </g>
          <circle cx="93" cy="42" r="14" fill="#{contrast:06x}"/>
          <circle cx="156" cy="107" r="12" fill="#{contrast:06x}"/>
          <circle cx="76" cy="82" r="8" fill="#{deep:06x}"/>
          <circle cx="187" cy="88" r="6" fill="#{a:06x}"/>
        "##
        ),
        Rsb => format!(
            r##"
          <path fill="#{deep:06x}" d="M61 52Q61 43 70 43H98L110 55H178Q186 55 186 65V121H61Z"/>
          <g transform="rotate(-10 112 79)">
            <rect x="78" y="38" width="90" height="70" rx="7" fill="#{paper:06x}"/>
            <path d="M90 50H130M90 60H145" stroke="#{mid:06x}" stroke-width="5" stroke-linecap="round"/>
          </g>
          <rect x="137" y="38" width="44" height="44" rx="12" transform="rotate(12 159 60)" fill="#{contrast:06x}"/>
          <path fill="#{a:06x}" d="M47 76Q45 67 55 67H185Q196 67 194 77L185 120Q183 129 173 129H68Q58 129 56 120Z"/>
          <path d="M57 122Q94 99 141 101T191 87L185 120Q183 129 173 129H68Q61 129 57 122Z" fill="#{deep:06x}" opacity=".12"/>
          <path d="{}" transform="translate(100 77) scale(1.67)" stroke="#{deep:06x}" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/>
        "##,
            icons::route(route)
        ),
        Pam => format!(
            r##"
          <g transform="rotate(-9 115 80)">
            <rect x="49" y="40" width="128" height="87" rx="14" fill="#{a:06x}"/>
            <rect x="58" y="49" width="110" height="69" rx="9" fill="#{paper:06x}"/>
            <circle cx="82" cy="70" r="11" fill="#ffca61"/>
            <path d="M58 100Q79 81 112 98T168 78V110Q168 118 160 118H67Q58 118 58 109Z" fill="#{mid:06x}"/>
          </g>
          <g transform="rotate(6 139 76)">
            <rect x="87" y="38" width="106" height="82" rx="13" fill="#{deep:06x}"/>
            <path d="M99 50H181M99 108H181" stroke="#{mid:06x}" stroke-width="5" stroke-dasharray="8 7"/>
            <path d="{}" transform="translate(117 56) scale(1.9)" stroke="#{paper:06x}" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round"/>
          </g>
          <circle cx="80" cy="113" r="22" fill="#{contrast:06x}"/>
          <path fill="#{deep:06x}" d="M74 102Q74 99 77 101L92 111Q95 113 92 115L77 125Q74 126 74 123Z"/>
        "##,
            icons::route(route)
        ),
        Wem | Bnk => format!(
            r##"
          <circle cx="143" cy="78" r="58" fill="#{deep:06x}"/>
          <g fill="none" stroke="#{paper:06x}" opacity=".25" stroke-width="2">
            <circle cx="143" cy="78" r="48"/><circle cx="143" cy="78" r="39"/><circle cx="143" cy="78" r="31"/>
          </g>
          <circle cx="143" cy="78" r="22" fill="#{contrast:06x}"/>
          <circle cx="143" cy="78" r="6" fill="#{deep:06x}"/>
          <g transform="rotate(-7 94 98)">
            <rect x="45" y="67" width="95" height="65" rx="15" fill="#{a:06x}"/>
            <path d="M60 95V105M71 85V115M82 77V123M93 91V109M104 82V118M115 88V112M126 96V104" stroke="#{deep:06x}" stroke-width="5" stroke-linecap="round"/>
          </g>
        "##
        ),
        Rton => format!(
            r##"
          <g transform="rotate(-12 110 84)">
            <rect x="65" y="35" width="84" height="94" rx="12" fill="#{deep:06x}"/>
            <path d="M77 54H127M77 66H105M77 78H132M77 90H121" stroke="#{mid:06x}" stroke-width="5" stroke-linecap="round"/>
          </g>
          <g transform="rotate(7 138 80)">
            <path fill="#{a:06x}" d="M101 40Q101 29 112 29H157L181 53V119Q181 130 170 130H112Q101 130 101 119Z"/>
            <path fill="#{paper:06x}" d="M157 29L181 53H167Q157 53 157 43Z"/>
            <path d="{}" transform="translate(117 61) scale(2)" stroke="#{deep:06x}" stroke-width="1.65" fill="none" stroke-linecap="round" stroke-linejoin="round"/>
          </g>
          <g transform="rotate(-11 74 112)">
            <rect x="42" y="98" width="64" height="28" rx="14" fill="#{contrast:06x}"/>
            <path d="M58 112h.1m15.9 0h.1m15.9 0h.1" stroke="#{deep:06x}" stroke-width="6" stroke-linecap="round"/>
          </g>
        "##,
            icons::route(route)
        ),
        Home | About | Libraries => unreachable!("not a document workspace"),
    };
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 160">
        <path fill="#{soft:06x}" d="M91 16Q109-2 126 17Q152 1 160 25Q190 21 187 46Q216 52 200 77Q222 99 193 111Q196 137 170 133Q159 155 137 141Q118 159 99 141Q74 153 66 130Q37 133 42 106Q14 95 33 72Q15 50 45 40Q46 16 72 27Q78 14 91 16Z"/>
        <ellipse cx="120" cy="135" rx="71" ry="7" fill="#{deep:06x}" opacity=".1"/>
        <path fill="#{contrast:06x}" d="M40 21Q41 34 54 35Q41 36 40 49Q39 36 26 35Q39 34 40 21ZM200 107Q202 120 214 122Q202 124 200 137Q198 124 186 122Q198 120 200 107Z"/>
        <circle cx="22" cy="95" r="4" fill="#{a:06x}"/>
        <circle cx="211" cy="61" r="3" fill="#{contrast:06x}"/>
        <path fill="#{a:06x}" d="M190 14Q191 24 202 25Q191 26 190 37Q189 26 178 25Q189 24 190 14Z"/>
        {image}</svg>"##,
        soft = p.accent_soft
    );
    format!("data:image/svg+xml;base64,{}", STANDARD.encode(markup))
}
