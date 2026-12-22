//! Offline typefaces. Auto follows the active palette, including OS mode changes.

use std::fmt::Write as _;

use base64::{engine::general_purpose::STANDARD, Engine as _};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Font {
    #[default]
    Auto,
    InterPlex,
    BarlowDm,
    DmSans,
    Urbanist,
    Manrope,
    Geist,
    SpaceGrotesk,
    Serif,
    Inter,
}

impl Font {
    pub const ALL: [Self; 10] = [
        Self::Auto,
        Self::InterPlex,
        Self::BarlowDm,
        Self::DmSans,
        Self::Urbanist,
        Self::Manrope,
        Self::Geist,
        Self::SpaceGrotesk,
        Self::Serif,
        Self::Inter,
    ];

    /// Stable preference key and data-font value.
    pub const fn attr(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::InterPlex => "inter-plex",
            Self::BarlowDm => "barlow-dm",
            Self::DmSans => "dm-sans",
            Self::Urbanist => "urbanist",
            Self::Manrope => "manrope",
            Self::Geist => "geist",
            Self::SpaceGrotesk => "space-grotesk",
            Self::Serif => "instrument-serif",
            Self::Inter => "inter",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Theme default",
            Self::InterPlex => "Inter + Plex",
            Self::BarlowDm => "Barlow + DM Sans",
            Self::DmSans => "DM Sans",
            Self::Urbanist => "Urbanist",
            Self::Manrope => "Manrope",
            Self::Geist => "Geist",
            Self::SpaceGrotesk => "Space Grotesk",
            Self::Serif => "Instrument Serif",
            Self::Inter => "Inter",
        }
    }

    /// Set every role on each scope so a preview cannot inherit display
    /// type from an enclosing theme. Decorative faces stay out of body copy.
    pub const fn vars(self) -> &'static str {
        match self {
            Self::Auto => "",
            Self::InterPlex => "--theme-font:Inter;--theme-heading:Inter;--theme-label:'IBM Plex Mono';",
            Self::BarlowDm => "--theme-font:'DM Sans';--theme-heading:'Barlow Condensed';--theme-label:'DM Sans';",
            Self::DmSans => "--theme-font:'DM Sans';--theme-heading:'DM Sans';--theme-label:'DM Sans';",
            Self::Urbanist => "--theme-font:Urbanist;--theme-heading:Urbanist;--theme-label:Urbanist;",
            Self::Manrope => "--theme-font:Manrope;--theme-heading:Manrope;--theme-label:Manrope;",
            Self::Geist => "--theme-font:Geist;--theme-heading:Geist;--theme-label:Geist;",
            Self::SpaceGrotesk => "--theme-font:'Space Grotesk';--theme-heading:'Space Grotesk';--theme-label:'Space Grotesk';",
            Self::Serif => "--theme-font:'DM Sans';--theme-heading:'Instrument Serif';--theme-label:'DM Sans';",
            Self::Inter => "--theme-font:Inter;--theme-heading:Inter;--theme-label:Inter;",
        }
    }
}

/// Each bundled face has its own OFL.txt alongside it in assets/fonts.
/// Fontsource Latin subsets use system fallback for other scripts.
pub(crate) fn append_css(css: &mut String) {
    let urbanist = include_bytes!("../../../assets/fonts/Urbanist.ttf");
    let _ = write!(
        css,
        "@font-face{{font-family:'Urbanist';font-weight:100 900;font-display:swap;src:url(data:font/ttf;base64,{}) format('truetype')}}",
        STANDARD.encode(urbanist)
    );
    for (family, weight, bytes) in FACES {
        let _ = write!(
            css,
            "@font-face{{font-family:'{family}';font-weight:{weight};font-display:swap;src:url(data:font/woff2;base64,{}) format('woff2')}}",
            STANDARD.encode(bytes)
        );
    }
    for font in Font::ALL {
        if font != Font::Auto {
            let id = font.attr();
            let _ = write!(
                css,
                ".ui-theme[data-font='{id}'],.ui-theme-preview[data-font='{id}']{{{}}}",
                font.vars()
            );
        }
    }
    css.push_str(
        ".ui-theme,.ui-theme-preview{font-family:var(--theme-font,Urbanist),system-ui,sans-serif}\
         .ui-text--title,.ui-text--heading,.ui-topbar__title,.ui-sheet__title,.ui-dialog__title{font-family:var(--theme-heading,Urbanist),system-ui,sans-serif;font-synthesis:none}\
         .ui-text--label,.ui-stat__label,.ui-topbar__subtitle,.ui-bar__caption,time{font-family:var(--theme-label,Urbanist),system-ui,sans-serif;font-synthesis:none}",
    );
}

const FACES: &[(&str, &str, &[u8])] = &[
    (
        "Inter",
        "100 900",
        include_bytes!("../../../assets/fonts/inter/inter-latin-wght-normal.woff2"),
    ),
    (
        "IBM Plex Mono",
        "500",
        include_bytes!("../../../assets/fonts/ibm-plex-mono/ibm-plex-mono-latin-500-normal.woff2"),
    ),
    (
        "Barlow Condensed",
        "800",
        include_bytes!(
            "../../../assets/fonts/barlow-condensed/barlow-condensed-latin-800-normal.woff2"
        ),
    ),
    (
        "DM Sans",
        "100 1000",
        include_bytes!("../../../assets/fonts/dm-sans/dm-sans-latin-wght-normal.woff2"),
    ),
    (
        "Manrope",
        "200 800",
        include_bytes!("../../../assets/fonts/manrope/manrope-latin-wght-normal.woff2"),
    ),
    (
        "Geist",
        "100 900",
        include_bytes!("../../../assets/fonts/geist/geist-latin-wght-normal.woff2"),
    ),
    (
        "Space Grotesk",
        "300 700",
        include_bytes!("../../../assets/fonts/space-grotesk/space-grotesk-latin-wght-normal.woff2"),
    ),
    (
        "Instrument Serif",
        "400",
        include_bytes!(
            "../../../assets/fonts/instrument-serif/instrument-serif-latin-400-normal.woff2"
        ),
    ),
];
