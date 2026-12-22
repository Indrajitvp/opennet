//! Semantic colour roles and the theme catalogue. Features reference roles
//! (via `Tone` or CSS vars), never raw hex values; every hex value lives here.

use super::fonts::Font;

/// One complete set of colour roles for a mode. Values are CSS colour strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// App background behind all content.
    pub bg: &'static str,
    /// Card / sheet / tab-bar surface.
    pub surface: &'static str,
    /// Raised or pressed surface (hover, selected row, input fill).
    pub surface_alt: &'static str,
    /// Brand accent for active tab, primary buttons, highlights.
    pub primary: &'static str,
    /// Foreground on top of `primary` (computed for contrast, not guessed).
    pub on_primary: &'static str,
    /// Text-safe version of the accent: primary-coloured text uses this, while
    /// fills, borders, focus rings and icons keep `primary`.
    pub emphasis: &'static str,
    /// Main text.
    pub text: &'static str,
    /// Secondary text (subtitles, labels).
    pub text_secondary: &'static str,
    /// Muted text (hints, disabled, timestamps).
    pub text_muted: &'static str,
    /// Hairline borders and dividers.
    pub border: &'static str,
    /// Status colours.
    pub success: &'static str,
    pub warning: &'static str,
    pub danger: &'static str,
    pub info: &'static str,
    /// Translucent scrim behind sheets/dialogs.
    pub scrim: &'static str,
}

impl Palette {
    /// Sage light, kept for people who chose it before the catalogue.
    const fn sage_light() -> Self {
        Self {
            bg: "#E3EED4",
            surface: "#F8FBF2",
            surface_alt: "#D3E1CC",
            primary: "#375534",
            on_primary: "#F8FBF2",
            emphasis: "#375534",
            text: "#0F2A1D",
            text_secondary: "#375534",
            text_muted: "#4A6650",
            border: "#AEC3B0",
            success: "#146C35",
            warning: "#875000",
            danger: "#B42323",
            info: "#1F4FC0",
            scrim: "rgba(15, 42, 29, 0.45)",
        }
    }

    /// Sage dark.
    const fn sage_dark() -> Self {
        Self {
            bg: "#051F20",
            surface: "#0B2B26",
            surface_alt: "#163832",
            primary: "#8EB69B",
            on_primary: "#051F20",
            emphasis: "#8EB69B",
            text: "#DAF1DE",
            text_secondary: "#A9CBB3",
            text_muted: "#86A892",
            border: "#235347",
            success: "#4ADE9B",
            warning: "#FCD34D",
            danger: "#FF8A8A",
            info: "#7DB4FF",
            scrim: "rgba(2, 12, 12, 0.62)",
        }
    }

    /// Blue light (handoff palette table, blue-light column).
    const fn blue_light() -> Self {
        Self {
            bg: "#F3F8FD",
            surface: "#FFFFFF",
            surface_alt: "#E4EEF8",
            primary: "#355982",
            on_primary: "#FFFFFF",
            emphasis: "#355982",
            text: "#223A5E",
            text_secondary: "#355982",
            text_muted: "#506887",
            border: "#D0E1F2",
            success: "#146C35",
            warning: "#875000",
            danger: "#B42323",
            info: "#1F4FC0",
            scrim: "rgba(34, 58, 94, 0.45)",
        }
    }

    /// Blue dark (handoff palette table, blue-dark column).
    const fn blue_dark() -> Self {
        Self {
            bg: "#06141B",
            surface: "#11212D",
            surface_alt: "#253745",
            primary: "#CCD0CF",
            on_primary: "#06141B",
            emphasis: "#CCD0CF",
            text: "#E8ECEB",
            text_secondary: "#B6C1C3",
            text_muted: "#9BA8AB",
            border: "#253745",
            success: "#4ADE9B",
            warning: "#FCD34D",
            danger: "#FF8A8A",
            info: "#7DB4FF",
            scrim: "rgba(2, 8, 12, 0.62)",
        }
    }
}

/// Whether a theme is for the light or the dark OS mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

/// Gallery grouping. Dark themes use the first four; every light theme is
/// `Light`; `Legacy` entries are hidden from the gallery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Signature,
    Bold,
    Calm,
    Neutral,
    Light,
    Legacy,
}

impl Category {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Signature => "Signature",
            Self::Bold => "Bold",
            Self::Calm => "Calm",
            Self::Neutral => "Neutral",
            Self::Light => "Light",
            Self::Legacy => "Legacy",
        }
    }
}

/// A named theme: one palette for one scheme plus its recommended typeface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeEntry {
    /// Stable saved id, also the value of `data-light` / `data-dark`.
    pub id: &'static str,
    pub name: &'static str,
    pub scheme: Scheme,
    pub category: Category,
    /// The theme's own typeface (never `Font::Auto`).
    pub font: Font,
    palette: Palette,
}

impl ThemeEntry {
    pub const fn palette(&self) -> Palette {
        self.palette
    }

    /// The id without its `-light` / `-dark` suffix: the two schemes of one
    /// named theme (Carbon Coral) share it.
    pub fn base_id(&self) -> &'static str {
        self.id
            .strip_suffix("-light")
            .or_else(|| self.id.strip_suffix("-dark"))
            .unwrap_or(self.id)
    }
}

/// Fresh installs: Carbon Coral in both modes.
pub const DEFAULT_LIGHT: &str = "carbon-coral-light";
pub const DEFAULT_DARK: &str = "carbon-coral-dark";

/// Sage and Blue, from before the catalogue. They keep working for anyone who
/// chose them, are hidden from the gallery, and are not contrast-audited.
pub const LEGACY: &[ThemeEntry] = &[
    legacy("sage-light", "Sage", Scheme::Light, Palette::sage_light()),
    legacy("sage-dark", "Sage", Scheme::Dark, Palette::sage_dark()),
    legacy("blue-light", "Blue", Scheme::Light, Palette::blue_light()),
    legacy("blue-dark", "Blue", Scheme::Dark, Palette::blue_dark()),
];

const fn legacy(
    id: &'static str,
    name: &'static str,
    scheme: Scheme,
    palette: Palette,
) -> ThemeEntry {
    ThemeEntry {
        id,
        name,
        scheme,
        category: Category::Legacy,
        font: Font::Urbanist,
        palette,
    }
}

/// Looks a theme up by saved id, legacy entries included.
pub fn find(id: &str) -> Option<&'static ThemeEntry> {
    CATALOG.iter().chain(LEGACY).find(|entry| entry.id == id)
}

/// Every theme that has CSS: the catalogue, then the legacy entries.
pub fn all() -> impl Iterator<Item = &'static ThemeEntry> {
    CATALOG.iter().chain(LEGACY)
}

/// The entry for `id`, or Carbon Coral of the wanted scheme when `id` is
/// unknown or belongs to the other scheme.
pub fn resolve(id: &str, scheme: Scheme) -> &'static ThemeEntry {
    find(id)
        .filter(|entry| entry.scheme == scheme)
        .or_else(|| {
            let fallback = match scheme {
                Scheme::Light => DEFAULT_LIGHT,
                Scheme::Dark => DEFAULT_DARK,
            };
            find(fallback)
        })
        .expect("default themes are in the catalogue")
}

/// The gallery catalogue: 15 dark themes (Signature, Bold, Calm, Neutral) then
/// 7 light ones. Hex values come from the colour library; Midas, Champagne,
/// Ignition and Graphite are the refined overlap pairs (see the distance test).
pub const CATALOG: &[ThemeEntry] = &[
    ThemeEntry {
        id: "carbon-coral-dark",
        name: "Carbon Coral",
        scheme: Scheme::Dark,
        category: Category::Signature,
        font: Font::InterPlex,
        palette: Palette {
            bg: "#000000",
            surface: "#141412",
            surface_alt: "#24231F",
            primary: "#E95D57",
            on_primary: "#000000",
            emphasis: "#ED7972",
            text: "#BCB7AC",
            text_secondary: "#B4B0A7",
            text_muted: "#A4A095",
            border: "#403E38",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "midas-dark",
        name: "Midas",
        scheme: Scheme::Dark,
        category: Category::Signature,
        font: Font::BarlowDm,
        palette: Palette {
            bg: "#1A130A",
            surface: "#281E10",
            surface_alt: "#372A15",
            primary: "#EBC574",
            on_primary: "#0B0B0B",
            emphasis: "#F1CA72",
            text: "#F5F5F5",
            text_secondary: "#BDBBB7",
            text_muted: "#A1A1A1",
            border: "#4A3C1D",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "afterparty-dark",
        name: "Afterparty",
        scheme: Scheme::Dark,
        category: Category::Signature,
        font: Font::SpaceGrotesk,
        palette: Palette {
            bg: "#000000",
            surface: "#131316",
            surface_alt: "#25242A",
            primary: "#25F4EE",
            on_primary: "#031D20",
            emphasis: "#62FAF4",
            text: "#FFFFFF",
            text_secondary: "#D6D5DB",
            text_muted: "#B4B2BE",
            border: "#36343C",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "voltage-dark",
        name: "Voltage",
        scheme: Scheme::Dark,
        category: Category::Bold,
        font: Font::DmSans,
        palette: Palette {
            bg: "#080808",
            surface: "#19191A",
            surface_alt: "#28282B",
            primary: "#FFFC00",
            on_primary: "#171601",
            emphasis: "#FFFC00",
            text: "#FFFFFF",
            text_secondary: "#DADADC",
            text_muted: "#B4B4B8",
            border: "#3F3F43",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "ignition-dark",
        name: "Ignition",
        scheme: Scheme::Dark,
        category: Category::Bold,
        font: Font::Urbanist,
        palette: Palette {
            bg: "#160E09",
            surface: "#261913",
            surface_alt: "#36251C",
            primary: "#FF5500",
            on_primary: "#1C0901",
            emphasis: "#FF9F70",
            text: "#FFF9F6",
            text_secondary: "#E4D5CB",
            text_muted: "#BDAFA5",
            border: "#5C4334",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "pulse-dark",
        name: "Pulse",
        scheme: Scheme::Dark,
        category: Category::Bold,
        font: Font::DmSans,
        palette: Palette {
            bg: "#090A09",
            surface: "#181A19",
            surface_alt: "#292C2B",
            primary: "#1ED760",
            on_primary: "#031A0D",
            emphasis: "#50E785",
            text: "#FFFFFF",
            text_secondary: "#D2D5D3",
            text_muted: "#A7AEAA",
            border: "#3B403E",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "amethyst-dark",
        name: "Amethyst",
        scheme: Scheme::Dark,
        category: Category::Bold,
        font: Font::Geist,
        palette: Palette {
            bg: "#0E0E10",
            surface: "#18181B",
            surface_alt: "#29282E",
            primary: "#9146FF",
            on_primary: "#000000",
            emphasis: "#CCA7FF",
            text: "#F4F2F8",
            text_secondary: "#D6D3DF",
            text_muted: "#ADA9B9",
            border: "#3D3B46",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "neon-kyoto-dark",
        name: "Neon Kyoto",
        scheme: Scheme::Dark,
        category: Category::Bold,
        font: Font::SpaceGrotesk,
        palette: Palette {
            bg: "#110B25",
            surface: "#21143A",
            surface_alt: "#32214A",
            primary: "#FF69B4",
            on_primary: "#2B0422",
            emphasis: "#FF99D0",
            text: "#FDF1FF",
            text_secondary: "#E3CCF6",
            text_muted: "#BFA9D7",
            border: "#51336A",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "abyss-dark",
        name: "Abyss",
        scheme: Scheme::Dark,
        category: Category::Calm,
        font: Font::Manrope,
        palette: Palette {
            bg: "#080F17",
            surface: "#12202E",
            surface_alt: "#203243",
            primary: "#00A8E1",
            on_primary: "#00141F",
            emphasis: "#63D3FF",
            text: "#F6FBFF",
            text_secondary: "#C2D7EB",
            text_muted: "#A2B9CC",
            border: "#34495F",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "malachite-dark",
        name: "Malachite",
        scheme: Scheme::Dark,
        category: Category::Calm,
        font: Font::Urbanist,
        palette: Palette {
            bg: "#061110",
            surface: "#0C211F",
            surface_alt: "#173532",
            primary: "#47E7AB",
            on_primary: "#05231B",
            emphasis: "#6BE9BD",
            text: "#F1FFF8",
            text_secondary: "#B7DBCD",
            text_muted: "#9ABFB3",
            border: "#245049",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "midnight-club-dark",
        name: "Midnight Club",
        scheme: Scheme::Dark,
        category: Category::Calm,
        font: Font::Geist,
        palette: Palette {
            bg: "#060E25",
            surface: "#101C3B",
            surface_alt: "#1B2D52",
            primary: "#FFBD63",
            on_primary: "#281900",
            emphasis: "#FFC880",
            text: "#F8F8FF",
            text_secondary: "#CCD8F4",
            text_muted: "#AAB8D9",
            border: "#2C4270",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "rose-pine-dark",
        name: "Rosé Pine",
        scheme: Scheme::Dark,
        category: Category::Calm,
        font: Font::Serif,
        palette: Palette {
            bg: "#191724",
            surface: "#1F1D2E",
            surface_alt: "#26233A",
            primary: "#EBBCBA",
            on_primary: "#2A1420",
            emphasis: "#EBBCBA",
            text: "#E0DEF4",
            text_secondary: "#CDC9E5",
            text_muted: "#AFAAC8",
            border: "#403D52",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "monochrome-dark",
        name: "Monochrome",
        scheme: Scheme::Dark,
        category: Category::Neutral,
        font: Font::Geist,
        palette: Palette {
            bg: "#000000",
            surface: "#111111",
            surface_alt: "#212121",
            primary: "#FAFAFA",
            on_primary: "#090909",
            emphasis: "#FFFFFF",
            text: "#EDEDED",
            text_secondary: "#CECECE",
            text_muted: "#A8A8A8",
            border: "#373737",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "graphite-dark",
        name: "Graphite",
        scheme: Scheme::Dark,
        category: Category::Neutral,
        font: Font::Inter,
        palette: Palette {
            bg: "#10151B",
            surface: "#1E252C",
            surface_alt: "#2C3641",
            primary: "#93C8E4",
            on_primary: "#0A1822",
            emphasis: "#FFA571",
            text: "#F7F9FB",
            text_secondary: "#CBD5DE",
            text_muted: "#ACBBC9",
            border: "#414F5E",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "champagne-dark",
        name: "Champagne",
        scheme: Scheme::Dark,
        category: Category::Neutral,
        font: Font::Serif,
        palette: Palette {
            bg: "#090B0E",
            surface: "#15181C",
            surface_alt: "#23272D",
            primary: "#EAE3D2",
            on_primary: "#14110A",
            emphasis: "#F1EBDB",
            text: "#FAF8F1",
            text_secondary: "#D9D5C8",
            text_muted: "#B9B29F",
            border: "#363A40",
            success: "#78EDB3",
            warning: "#FFD17C",
            danger: "#FFA5A8",
            info: "#99CDFF",
            scrim: "rgba(0,0,0,0.62)",
        },
    },
    ThemeEntry {
        id: "carbon-coral-light",
        name: "Carbon Coral",
        scheme: Scheme::Light,
        category: Category::Light,
        font: Font::InterPlex,
        palette: Palette {
            bg: "#BCB7AC",
            surface: "#CDC9BF",
            surface_alt: "#D9D5CA",
            primary: "#E95D57",
            on_primary: "#000000",
            emphasis: "#000000",
            text: "#000000",
            text_secondary: "#24231F",
            text_muted: "#403D37",
            border: "#918D83",
            success: "#004127",
            warning: "#552900",
            danger: "#6D0E18",
            info: "#0E3265",
            scrim: "rgba(11,16,29,0.38)",
        },
    },
    ThemeEntry {
        id: "rose-dawn-light",
        name: "Rosé Dawn",
        scheme: Scheme::Light,
        category: Category::Light,
        font: Font::Serif,
        palette: Palette {
            bg: "#FAF4ED",
            surface: "#FFFAF3",
            surface_alt: "#F2E9E1",
            primary: "#8D3256",
            on_primary: "#FFFFFF",
            emphasis: "#8C3554",
            text: "#40374F",
            text_secondary: "#5A5067",
            text_muted: "#6B6075",
            border: "#E4D5D0",
            success: "#135832",
            warning: "#714101",
            danger: "#9B1534",
            info: "#17488A",
            scrim: "rgba(11,16,29,0.38)",
        },
    },
    ThemeEntry {
        id: "delft-light",
        name: "Delft",
        scheme: Scheme::Light,
        category: Category::Light,
        font: Font::Manrope,
        palette: Palette {
            bg: "#EAF3FF",
            surface: "#FFFFFF",
            surface_alt: "#DCE8F8",
            primary: "#1B3686",
            on_primary: "#FFFFFF",
            emphasis: "#193978",
            text: "#13295B",
            text_secondary: "#394F7B",
            text_muted: "#526080",
            border: "#B5CCE9",
            success: "#135832",
            warning: "#714101",
            danger: "#9B1534",
            info: "#17488A",
            scrim: "rgba(11,16,29,0.38)",
        },
    },
    ThemeEntry {
        id: "swiss-light",
        name: "Swiss",
        scheme: Scheme::Light,
        category: Category::Light,
        font: Font::Inter,
        palette: Palette {
            bg: "#F5F5F3",
            surface: "#FFFFFF",
            surface_alt: "#E8E8E5",
            primary: "#D81D0B",
            on_primary: "#FFFFFF",
            emphasis: "#B41606",
            text: "#161616",
            text_secondary: "#424242",
            text_muted: "#595956",
            border: "#CCCCC7",
            success: "#135832",
            warning: "#714101",
            danger: "#9B1534",
            info: "#17488A",
            scrim: "rgba(11,16,29,0.38)",
        },
    },
    ThemeEntry {
        id: "monsoon-light",
        name: "Monsoon",
        scheme: Scheme::Light,
        category: Category::Light,
        font: Font::DmSans,
        palette: Palette {
            bg: "#DFEDF0",
            surface: "#F8FEFF",
            surface_alt: "#CEE2E6",
            primary: "#12566E",
            on_primary: "#FFFFFF",
            emphasis: "#114C60",
            text: "#162E35",
            text_secondary: "#345561",
            text_muted: "#48616D",
            border: "#B0CCD0",
            success: "#135832",
            warning: "#714101",
            danger: "#9B1534",
            info: "#17488A",
            scrim: "rgba(11,16,29,0.38)",
        },
    },
    ThemeEntry {
        id: "sorbet-light",
        name: "Sorbet",
        scheme: Scheme::Light,
        category: Category::Light,
        font: Font::Urbanist,
        palette: Palette {
            bg: "#FFF0DF",
            surface: "#FFFBF6",
            surface_alt: "#FFE1C2",
            primary: "#9D3416",
            on_primary: "#FFFFFF",
            emphasis: "#923010",
            text: "#48290F",
            text_secondary: "#674829",
            text_muted: "#785639",
            border: "#EAC49B",
            success: "#135832",
            warning: "#714101",
            danger: "#9B1534",
            info: "#17488A",
            scrim: "rgba(11,16,29,0.38)",
        },
    },
    ThemeEntry {
        id: "cortado-light",
        name: "Cortado",
        scheme: Scheme::Light,
        category: Category::Light,
        font: Font::Serif,
        palette: Palette {
            bg: "#F3E8DC",
            surface: "#FFFBF4",
            surface_alt: "#EAD9C6",
            primary: "#593D2A",
            on_primary: "#FFFFFF",
            emphasis: "#64391C",
            text: "#2E2019",
            text_secondary: "#593F30",
            text_muted: "#695345",
            border: "#D4B99D",
            success: "#135832",
            warning: "#714101",
            danger: "#9B1534",
            info: "#17488A",
            scrim: "rgba(11,16,29,0.38)",
        },
    },
];

/// Semantic tone used by Text, Badge, Banner, ProgressBar, StatTile, Toast.
/// Maps 1:1 to a palette role so features never pick colours themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Primary,
    Success,
    Warning,
    Danger,
    Info,
}

impl Tone {
    /// CSS variable reference for this tone's colour, e.g. `var(--c-success)`.
    /// Use it for fills, borders and icons.
    pub const fn var(self) -> &'static str {
        match self {
            Self::Neutral => "var(--c-text)",
            Self::Primary => "var(--c-primary)",
            Self::Success => "var(--c-success)",
            Self::Warning => "var(--c-warning)",
            Self::Danger => "var(--c-danger)",
            Self::Info => "var(--c-info)",
        }
    }

    /// Like [`Tone::var`], for text: `Primary` becomes the text-safe emphasis
    /// role, which is audited for contrast on every surface.
    pub const fn text_var(self) -> &'static str {
        match self {
            Self::Primary => "var(--c-emphasis)",
            other => other.var(),
        }
    }

    /// Class suffix used by primitives, e.g. `"success"` → `ui-badge--success`.
    pub const fn class(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Primary => "primary",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
            Self::Info => "info",
        }
    }
}
