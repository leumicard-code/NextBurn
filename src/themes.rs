// ============================================================================
// themes.rs — 8 Studio Color Themes + Crisp Bold Typography for NextBurn V2
// ============================================================================

use adw::ColorScheme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemeScheme {
    Auto,
    Dark,
    Light,
}

#[derive(Clone, Copy)]
pub struct StudioTheme {
    pub name: &'static str,
    pub scheme: ThemeScheme,
    pub use_custom_palette: bool,
    pub bg: &'static str,
    pub card: &'static str,
    pub header: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub accent: &'static str,
    pub accent_fg: &'static str,
    pub border: &'static str,
}

pub const ALL_THEMES: &[StudioTheme] = &[
    StudioTheme {
        name: "Adwaita Auto",
        scheme: ThemeScheme::Auto,
        use_custom_palette: false,
        bg: "@window_bg_color",
        card: "@card_bg_color",
        header: "@headerbar_bg_color",
        text: "@window_fg_color",
        muted: "alpha(@window_fg_color, 0.72)",
        accent: "@accent_bg_color",
        accent_fg: "@accent_fg_color",
        border: "alpha(@window_fg_color, 0.14)",
    },
    StudioTheme {
        name: "Adwaita Dark",
        scheme: ThemeScheme::Dark,
        use_custom_palette: false,
        bg: "@window_bg_color",
        card: "@card_bg_color",
        header: "@headerbar_bg_color",
        text: "@window_fg_color",
        muted: "alpha(@window_fg_color, 0.72)",
        accent: "@accent_bg_color",
        accent_fg: "@accent_fg_color",
        border: "alpha(@window_fg_color, 0.14)",
    },
    StudioTheme {
        name: "Adwaita Light",
        scheme: ThemeScheme::Light,
        use_custom_palette: false,
        bg: "@window_bg_color",
        card: "@card_bg_color",
        header: "@headerbar_bg_color",
        text: "@window_fg_color",
        muted: "alpha(@window_fg_color, 0.72)",
        accent: "@accent_bg_color",
        accent_fg: "@accent_fg_color",
        border: "alpha(@window_fg_color, 0.14)",
    },
    StudioTheme {
        name: "Catppuccin Mocha",
        scheme: ThemeScheme::Dark,
        use_custom_palette: true,
        bg: "#1e1e2e",
        card: "#282839",
        header: "#181825",
        text: "#cdd6f4",
        muted: "#a6adc8",
        accent: "#89b4fa",
        accent_fg: "#11111b",
        border: "#36384d",
    },
    StudioTheme {
        name: "Nord",
        scheme: ThemeScheme::Dark,
        use_custom_palette: true,
        bg: "#2e3440",
        card: "#3b4252",
        header: "#242933",
        text: "#eceff4",
        muted: "#b8c2d1",
        accent: "#88c0d0",
        accent_fg: "#1e222a",
        border: "#4c566a",
    },
    StudioTheme {
        name: "Tokyo Night",
        scheme: ThemeScheme::Dark,
        use_custom_palette: true,
        bg: "#1a1b26",
        card: "#24283b",
        header: "#13141c",
        text: "#c0caf5",
        muted: "#9aa5ce",
        accent: "#7aa2f7",
        accent_fg: "#15161e",
        border: "#323854",
    },
    StudioTheme {
        name: "Rose Pine",
        scheme: ThemeScheme::Dark,
        use_custom_palette: true,
        bg: "#191724",
        card: "#211f30",
        header: "#14121d",
        text: "#e0def4",
        muted: "#a9a3c2",
        accent: "#ebbcba",
        accent_fg: "#191724",
        border: "#34304a",
    },
    StudioTheme {
        name: "Sepia Warm",
        scheme: ThemeScheme::Light,
        use_custom_palette: true,
        bg: "#f4ecd8",
        card: "#fbf6ea",
        header: "#e3d6ba",
        text: "#3a2e1f",
        muted: "#6d5c45",
        accent: "#a45c2a",
        accent_fg: "#ffffff",
        border: "#d5c5a3",
    },
];

impl StudioTheme {
    pub fn by_index(idx: usize) -> &'static Self {
        &ALL_THEMES[idx % ALL_THEMES.len()]
    }

    pub fn apply_adwaita(&self) {
        let mgr = adw::StyleManager::default();
        mgr.set_color_scheme(match self.scheme {
            ThemeScheme::Auto => ColorScheme::Default,
            ThemeScheme::Dark => ColorScheme::ForceDark,
            ThemeScheme::Light => ColorScheme::ForceLight,
        });
    }

    pub fn to_gtk_css(&self) -> String {
        let palette_rules = if self.use_custom_palette {
            format!(
                r#"
                window.nextburn-win,
                dialog.nextburn-dialog {{
                    background-color: {bg};
                    color: {text};
                }}
                headerbar.nextburn-header {{
                    background-color: {header};
                    color: {text};
                    border-bottom: 1px solid {border};
                }}
                list.boxed-list {{
                    background-color: {card};
                    border: 1px solid {border};
                    border-radius: 14px;
                }}
                list.boxed-list > row {{
                    background-color: {card};
                    color: {text};
                    border-color: {border};
                }}
                list.boxed-list > row:hover {{
                    background-color: alpha({text}, 0.05);
                }}
                .about-dev-card {{
                    background-color: {card};
                    border: 1px solid {border};
                    border-radius: 14px;
                    padding: 16px;
                }}
                progressbar > trough {{
                    background-color: {border};
                    min-height: 10px;
                    border-radius: 99px;
                }}
                progressbar > trough > progress {{
                    background-color: {accent};
                    min-height: 10px;
                    border-radius: 99px;
                }}
                button.burn-primary-btn {{
                    background-color: {accent};
                    color: {accent_fg};
                }}
                button.burn-primary-btn:disabled {{
                    opacity: 0.45;
                }}
                .telemetry-pill,
                .status-badge {{
                    background-color: {card};
                    color: {text};
                    border: 1px solid {border};
                }}
                "#,
                bg = self.bg,
                card = self.card,
                header = self.header,
                text = self.text,
                accent = self.accent,
                accent_fg = self.accent_fg,
                border = self.border,
            )
        } else {
            r#"
            .about-dev-card {
                background-color: @card_bg_color;
                border: 1px solid alpha(@window_fg_color, 0.14);
                border-radius: 14px;
                padding: 16px;
            }
            progressbar > trough {
                min-height: 10px;
                border-radius: 99px;
            }
            progressbar > trough > progress {
                min-height: 10px;
                border-radius: 99px;
            }
            .telemetry-pill,
            .status-badge {
                background-color: @card_bg_color;
                border: 1px solid alpha(@window_fg_color, 0.14);
            }
            "#
            .to_string()
        };

        format!(
            r#"
            window.nextburn-win,
            dialog.nextburn-dialog {{
                font-family: "Adwaita Sans", "Heebo", "Inter", "IBM Plex Sans", "Noto Sans Hebrew", sans-serif;
                font-weight: 600;
                font-size: 14px;
            }}
            headerbar.nextburn-header .title {{
                font-weight: 800;
                font-size: 16px;
            }}
            headerbar.nextburn-header .subtitle {{
                font-weight: 600;
                font-size: 12px;
            }}
            preferencesgroup .heading {{
                font-weight: 800;
                font-size: 14.5px;
            }}
            row .title {{
                font-weight: 700;
                font-size: 14px;
            }}
            row .subtitle {{
                font-weight: 500;
                font-size: 12.5px;
            }}
            button {{
                font-weight: 700;
            }}
            button.burn-primary-btn {{
                font-weight: 800;
                font-size: 16px;
                min-height: 48px;
                padding: 10px 28px;
                border-radius: 99px;
            }}
            .telemetry-pill {{
                border-radius: 99px;
                padding: 5px 12px;
                font-size: 12.5px;
                font-weight: 700;
                font-feature-settings: "tnum";
            }}
            .status-badge {{
                border-radius: 99px;
                padding: 4px 10px;
                font-size: 12px;
                font-weight: 700;
            }}
            .phase-title {{
                font-weight: 800;
                font-size: 14px;
            }}
            .about-hero-title {{
                font-weight: 800;
                font-size: 22px;
            }}
            .about-dev-name {{
                font-weight: 800;
                font-size: 16px;
            }}
            .drop-active {{
                border: 2px dashed {accent};
                border-radius: 14px;
            }}

            {palette_rules}
            "#,
            accent = self.accent,
            palette_rules = palette_rules,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_generate_valid_non_empty_css() {
        assert_eq!(ALL_THEMES.len(), 8);
        for (i, t) in ALL_THEMES.iter().enumerate() {
            let css = StudioTheme::by_index(i).to_gtk_css();
            assert!(!css.is_empty(), "empty CSS for {}", t.name);
            assert!(css.contains("font-weight: 600"));
            assert!(css.contains("burn-primary-btn"));
        }
    }
}
