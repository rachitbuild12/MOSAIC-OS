use mosaic_abi::Color;

/// MOSAIC OS Graphite / Navy / Restrained Teal Palette.
pub const DESKTOP_BG: Color = Color { r: 21, g: 27, b: 38 };
pub const DESKTOP_ACCENT_BAND: Color = Color { r: 26, g: 35, b: 50 };

pub const TASKBAR_BG: Color = Color { r: 24, g: 31, b: 43 };
pub const SURFACE_DARK: Color = Color { r: 30, g: 37, b: 51 };
pub const SURFACE_PANEL: Color = Color { r: 38, g: 47, b: 64 };
pub const SURFACE_ELEVATED: Color = Color { r: 47, g: 58, b: 79 };

pub const BORDER_SUBTLE: Color = Color { r: 58, g: 71, b: 94 };
pub const BORDER_FOCUSED: Color = Color { r: 45, g: 156, b: 156 };

pub const ACCENT_TEAL: Color = Color { r: 45, g: 156, b: 156 };
pub const ACCENT_TEAL_SOFT: Color = Color { r: 30, g: 107, b: 110 };

pub const TEXT_PRIMARY: Color = Color { r: 230, g: 236, b: 242 };
pub const TEXT_MUTED: Color = Color { r: 148, g: 163, b: 184 };
pub const TEXT_DISABLED: Color = Color { r: 95, g: 108, b: 128 };

pub const CONTROL_CLOSE: Color = Color { r: 185, g: 72, b: 72 };
pub const CONTROL_MINIMIZE: Color = Color { r: 64, g: 78, b: 102 };
pub const STATUS_OK: Color = Color { r: 72, g: 175, b: 120 };
pub const STATUS_WARN: Color = Color { r: 212, g: 154, b: 58 };
pub const SELECTION_BG: Color = Color { r: 34, g: 92, b: 102 };

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub bg: Color,
    pub surface: Color,
    pub surface_elevated: Color,
    pub border: Color,
    pub border_focused: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_disabled: Color,
    pub selection: Color,
}

pub const MOSAIC_THEME: Theme = Theme {
    bg: SURFACE_DARK,
    surface: SURFACE_PANEL,
    surface_elevated: SURFACE_ELEVATED,
    border: BORDER_SUBTLE,
    border_focused: BORDER_FOCUSED,
    accent: ACCENT_TEAL,
    accent_soft: ACCENT_TEAL_SOFT,
    text: TEXT_PRIMARY,
    text_muted: TEXT_MUTED,
    text_disabled: TEXT_DISABLED,
    selection: SELECTION_BG,
};
