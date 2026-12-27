// ============================================================================
// theme.rs — 6 Studio Themes & libadwaita CSS Engine for QuickShot Studio V2.0
// ============================================================================

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    FrostLight,
    DarkElegance,
    CatppuccinMocha,
    WarmSepia,
    TokyoNight,
    Nord,
}

pub const ALL_THEMES: [ThemeMode; 6] = [
    ThemeMode::FrostLight,
    ThemeMode::DarkElegance,
    ThemeMode::CatppuccinMocha,
    ThemeMode::WarmSepia,
    ThemeMode::TokyoNight,
    ThemeMode::Nord,
];

#[derive(Clone, Copy, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    pub fn rgba_css(self, alpha: f32) -> String {
        format!("rgba({}, {}, {}, {:.2})", self.0, self.1, self.2, alpha)
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    pub name: &'static str,
    pub panel_bg: Rgb,
    pub card_bg: Rgb,
    pub header_bg: Rgb,
    pub canvas_bg: Rgb,
    pub border: Rgb,
    pub accent: Rgb,
    pub accent_fg: Rgb,
    pub danger: Rgb,
    pub success: Rgb,
    pub text_main: Rgb,
    pub text_muted: Rgb,
}

impl Theme {
    pub fn get(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::FrostLight => Self {
                mode,
                name: "Frost Light",
                panel_bg: Rgb(238, 242, 247),
                card_bg: Rgb(255, 255, 255),
                header_bg: Rgb(228, 234, 242),
                canvas_bg: Rgb(224, 230, 238),
                border: Rgb(203, 213, 225),
                accent: Rgb(37, 99, 235),
                accent_fg: Rgb(255, 255, 255),
                danger: Rgb(220, 38, 38),
                success: Rgb(16, 185, 129),
                text_main: Rgb(15, 23, 42),
                text_muted: Rgb(100, 116, 139),
            },
            ThemeMode::DarkElegance => Self {
                mode,
                name: "Dark Elegance",
                panel_bg: Rgb(18, 24, 38),
                card_bg: Rgb(26, 35, 52),
                header_bg: Rgb(22, 30, 46),
                canvas_bg: Rgb(13, 17, 27),
                border: Rgb(48, 63, 90),
                accent: Rgb(56, 189, 248),
                accent_fg: Rgb(12, 18, 30),
                danger: Rgb(248, 113, 113),
                success: Rgb(52, 211, 153),
                text_main: Rgb(241, 245, 249),
                text_muted: Rgb(148, 163, 184),
            },
            ThemeMode::CatppuccinMocha => Self {
                mode,
                name: "Catppuccin Mocha",
                panel_bg: Rgb(30, 30, 46),
                card_bg: Rgb(49, 50, 68),
                header_bg: Rgb(24, 24, 37),
                canvas_bg: Rgb(17, 17, 27),
                border: Rgb(69, 71, 90),
                accent: Rgb(137, 180, 250),
                accent_fg: Rgb(17, 17, 27),
                danger: Rgb(243, 139, 168),
                success: Rgb(166, 227, 161),
                text_main: Rgb(205, 214, 244),
                text_muted: Rgb(166, 173, 200),
            },
            ThemeMode::WarmSepia => Self {
                mode,
                name: "Warm Sepia",
                panel_bg: Rgb(244, 236, 216),
                card_bg: Rgb(251, 246, 233),
                header_bg: Rgb(234, 224, 200),
                canvas_bg: Rgb(228, 217, 191),
                border: Rgb(204, 190, 160),
                accent: Rgb(164, 92, 42),
                accent_fg: Rgb(255, 250, 240),
                danger: Rgb(185, 56, 44),
                success: Rgb(56, 132, 74),
                text_main: Rgb(58, 42, 28),
                text_muted: Rgb(122, 102, 82),
            },
            ThemeMode::TokyoNight => Self {
                mode,
                name: "Tokyo Night",
                panel_bg: Rgb(26, 27, 38),
                card_bg: Rgb(36, 40, 59),
                header_bg: Rgb(22, 22, 30),
                canvas_bg: Rgb(16, 17, 24),
                border: Rgb(65, 72, 104),
                accent: Rgb(122, 162, 247),
                accent_fg: Rgb(22, 22, 30),
                danger: Rgb(247, 118, 142),
                success: Rgb(158, 206, 106),
                text_main: Rgb(192, 202, 245),
                text_muted: Rgb(154, 165, 206),
            },
            ThemeMode::Nord => Self {
                mode,
                name: "Nord",
                panel_bg: Rgb(46, 52, 64),
                card_bg: Rgb(59, 66, 82),
                header_bg: Rgb(41, 46, 57),
                canvas_bg: Rgb(36, 41, 51),
                border: Rgb(76, 86, 106),
                accent: Rgb(136, 192, 208),
                accent_fg: Rgb(46, 52, 64),
                danger: Rgb(191, 97, 106),
                success: Rgb(163, 190, 140),
                text_main: Rgb(236, 239, 244),
                text_muted: Rgb(184, 195, 212),
            },
        }
    }

    pub fn is_dark(&self) -> bool {
        !matches!(self.mode, ThemeMode::FrostLight | ThemeMode::WarmSepia)
    }

    pub fn apply_adwaita(&self) {
        let scheme = if self.is_dark() {
            adw::ColorScheme::ForceDark
        } else {
            adw::ColorScheme::ForceLight
        };
        adw::StyleManager::default().set_color_scheme(scheme);
    }

    pub fn to_gtk_css(&self) -> String {
        let panel_bg = self.panel_bg.hex();
        let card_bg = self.card_bg.hex();
        let header_bg = self.header_bg.hex();
        let border = self.border.hex();
        let border_subtle = self.border.rgba_css(0.75);
        let accent = self.accent.hex();
        let accent_soft = self.accent.rgba_css(0.82);
        let accent_glow = self.accent.rgba_css(0.18);
        let accent_border = self.accent.rgba_css(0.58);
        let accent_fg = self.accent_fg.hex();
        let danger = self.danger.hex();
        let success_glow = self.success.rgba_css(0.16);
        let success_border = self.success.rgba_css(0.55);
        let text_main = self.text_main.hex();
        let text_muted = self.text_muted.hex();

        format!(
            r#"
            window, .studio-window {{
                background-color: {panel_bg};
                color: {text_main};
                font-family: "Figtree", "Inter", "Noto Sans", "Segoe UI", sans-serif;
                font-size: 13px;
            }}

            toolbarview > .top-bar,
            headerbar.studio-header {{
                background-color: {header_bg};
                background-image: none;
                color: {text_main};
                border-bottom: 1px solid {border};
                box-shadow: none;
                min-height: 44px;
                padding: 2px 6px;
            }}

            headerbar.studio-header .title {{
                color: {text_main};
                font-weight: 800;
                font-size: 14px;
            }}

            headerbar.studio-header .subtitle {{
                color: {accent};
                font-weight: 700;
                font-size: 11px;
            }}

            headerbar.studio-header button.header-tool-btn,
            headerbar.studio-header menubutton.header-menu-btn > button {{
                background-color: transparent;
                background-image: none;
                color: {text_main};
                border: 1px solid transparent;
                border-radius: 8px;
                padding: 3px 8px;
                min-height: 30px;
                min-width: 30px;
                font-weight: 600;
            }}

            headerbar.studio-header button.header-tool-btn:hover,
            headerbar.studio-header menubutton.header-menu-btn > button:hover,
            headerbar.studio-header menubutton.header-menu-btn > button:checked {{
                background-color: {accent_glow};
                border-color: {accent_border};
            }}

            .sidebar-panel {{
                background-color: {header_bg};
                border-left: 1px solid {border};
            }}

            .capture-card {{
                background-color: {card_bg};
                border: 1px solid {border_subtle};
                border-radius: 12px;
                padding: 12px;
            }}

            .section-title {{
                color: {accent};
                font-size: 11.5px;
                font-weight: 800;
                letter-spacing: 0.4px;
            }}

            .field-label {{
                color: {text_main};
                font-size: 12.5px;
                font-weight: 600;
            }}

            .hint-label {{
                color: {text_muted};
                font-size: 11.5px;
            }}

            button.capture-cta {{
                background-color: {accent};
                background-image: none;
                color: {accent_fg};
                border: 1px solid {accent};
                border-radius: 10px;
                padding: 9px 14px;
                font-weight: 800;
                font-size: 13.5px;
            }}

            button.capture-cta:hover {{
                background-color: {accent_soft};
            }}

            button.capture-cancel {{
                background-color: {danger};
                background-image: none;
                color: #FFFFFF;
                border: 1px solid {danger};
                border-radius: 10px;
                padding: 9px 14px;
                font-weight: 800;
                font-size: 13.5px;
            }}

            button.action-btn {{
                background-color: {card_bg};
                background-image: none;
                color: {text_main};
                border: 1px solid {border};
                border-radius: 9px;
                padding: 7px 12px;
                font-weight: 700;
                font-size: 12.5px;
            }}

            button.action-btn:hover {{
                background-color: {accent_glow};
                border-color: {accent_border};
            }}

            splitbutton.save-split > button {{
                background-color: {accent};
                background-image: none;
                color: {accent_fg};
                border-color: {accent};
                font-weight: 700;
                font-size: 12.5px;
                padding: 6px 12px;
            }}

            splitbutton.save-split > button:hover {{
                background-color: {accent_soft};
            }}

            .annot-bar {{
                background-color: {card_bg};
                border-top: 1px solid {border};
                padding: 6px 10px;
            }}

            togglebutton.tool-btn,
            button.tool-btn {{
                background-color: transparent;
                background-image: none;
                color: {text_main};
                border: 1px solid transparent;
                border-radius: 8px;
                padding: 5px 8px;
                min-height: 30px;
                min-width: 30px;
                font-weight: 600;
                font-size: 12px;
            }}

            togglebutton.tool-btn:hover,
            button.tool-btn:hover {{
                background-color: {accent_glow};
                border-color: {border_subtle};
            }}

            togglebutton.tool-btn:checked {{
                background-color: {accent_glow};
                border-color: {accent};
                color: {accent};
            }}

            button.color-swatch {{
                border-radius: 99px;
                min-width: 20px;
                min-height: 20px;
                padding: 0;
                border: 2px solid {border};
            }}

            button.color-swatch-active {{
                border-radius: 99px;
                min-width: 20px;
                min-height: 20px;
                padding: 0;
                border: 2.5px solid {text_main};
            }}

            .save-banner {{
                background-color: {success_glow};
                border-bottom: 1px solid {success_border};
                padding: 7px 12px;
                color: {text_main};
            }}

            .save-banner-title {{
                font-weight: 700;
                font-size: 12.5px;
            }}

            .status-pill {{
                background-color: {accent_glow};
                border: 1px solid {accent_border};
                border-radius: 99px;
                padding: 2px 9px;
                color: {accent};
                font-size: 11px;
                font-weight: 700;
            }}

            progressbar > trough > progress {{
                background-color: {accent};
            }}

            popover.menu contents {{
                background-color: {card_bg};
                color: {text_main};
                border: 1px solid {border};
                border-radius: 10px;
                padding: 4px;
            }}

            popover.menu modelbutton {{
                padding: 6px 12px;
                border-radius: 6px;
                color: {text_main};
            }}

            popover.menu modelbutton:hover {{
                background-color: {accent};
                color: {accent_fg};
            }}

            toast {{
                background-color: {card_bg};
                color: {text_main};
                border: 1px solid {accent};
                border-radius: 99px;
            }}
            "#
        )
    }
}
