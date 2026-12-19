//! The customisable colours and metrics of [`Chat`](super::Chat).
//!
//! The web exposes its look through custom properties (`components/chat/README.md` "Variables
//! CSS"): `--mk-chat-radius`, `--mk-chat-bubble-radius`, `--mk-chat-user-bg`, `--mk-chat-user-fg`,
//! `--mk-chat-assistant-bg` and `--mk-chat-assistant-fg`. [`ChatColors`] and [`ChatMetrics`] are
//! the same idea in Rust: every value has a web-exact default (see the per-field docs) and can be
//! replaced one field at a time.
//!
//! [`ChatColors`] remembers which fields the caller set on purpose (the chainable setters), so
//! [`Chat::set_theme`](super::Chat::set_theme) only re-derives the rest from the new theme. Build
//! a palette with [`ChatColors::themed`] (the web look for a [`Theme`]) and override what you
//! need:
//!
//! ```ignore
//! let colors = ChatColors::themed(&theme)
//!     .user_bg(rgb(0x1D4ED8))
//!     .user_fg(rgb(0xFFFFFF));
//! let chat = cx.new(|cx| Chat::new("assistant", theme, cx).colors(colors));
//! ```

use gpui::Rgba;
use mk_theme::Theme;

use super::motion::{
    CHAT_ACTION_BG_ALPHA, CHAT_ACTION_ICON, CHAT_ACTION_SIZE, CHAT_ASSISTANT_BG_ALPHA,
    CHAT_BUBBLE_FONT, CHAT_BUBBLE_LINE_HEIGHT, CHAT_BUBBLE_MAX_W, CHAT_BUBBLE_PAD_X,
    CHAT_BUBBLE_PAD_Y, CHAT_BUBBLE_RADIUS, CHAT_COMPOSER_FONT, CHAT_COMPOSER_MIN_HEIGHT, CHAT_FADE,
    CHAT_MESSAGES_GAP, CHAT_MESSAGES_PAD_X, CHAT_RADIUS, CHAT_RECORDING_BG_ALPHA,
    CHAT_SYSTEM_INK_ALPHA, CHAT_USER_BG_ALPHA,
};

/// Applies `alpha` to `color` the way `color-mix(in srgb, color 62%, transparent)` does for a
/// fully opaque source: the straight-alpha channel is scaled.
pub(crate) fn tint(color: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: (color.a * alpha).clamp(0.0, 1.0),
        ..color
    }
}

// Explicit-field bits. One per public colour so `set_theme` can leave the caller's overrides
// alone.
const USER_BG: u32 = 1 << 0;
const USER_FG: u32 = 1 << 1;
const ASSISTANT_BG: u32 = 1 << 2;
const ASSISTANT_FG: u32 = 1 << 3;
const SYSTEM_FG: u32 = 1 << 4;
const COMPOSER_TEXT: u32 = 1 << 5;
const PLACEHOLDER: u32 = 1 << 6;
const ACTION_BG: u32 = 1 << 7;
const ACTION_FG: u32 = 1 << 8;
const ACTION_HOVER_BG: u32 = 1 << 9;
const RECORDING_BG: u32 = 1 << 10;
const FOCUS_RING: u32 = 1 << 11;
const THINKING_GLOW: u32 = 1 << 12;
const CONFIRM_BG: u32 = 1 << 13;
const CONFIRM_FG: u32 = 1 << 14;
const FADE: u32 = 1 << 15;

/// Every colour the chat paints. [`ChatColors::themed`] is the web default for a [`Theme`].
///
/// | field | web source | default |
/// |---|---|---|
/// | `user_bg` | `--mk-chat-user-bg`, `chat.css:6` | `on-background` at 62 % |
/// | `user_fg` | `--mk-chat-user-fg`, `chat.css:7` | `background` |
/// | `assistant_bg` | `--mk-chat-assistant-bg`, `chat.css:8` | `background` at 58 % |
/// | `assistant_fg` | `--mk-chat-assistant-fg`, `chat.css:9` | `on-surface` (`Theme::colors.text`) |
/// | `system_fg` | `chat.css:81` | `on-background` at 62 % |
/// | `composer_text` | `color: inherit`, `chat.css:155` | `Theme::colors.text` |
/// | `placeholder` | `chat.css:163-166` | `on-background` at 50 % |
/// | `action_bg` | `chat.css:182` | `background` at 40 % |
/// | `action_fg` | `color: inherit`, `chat.css:183` | `Theme::colors.text` |
/// | `action_hover_bg` | (the web has no `:hover`; small lift) | `background` at 55 % |
/// | `recording_bg` | `chat.css:200` | `error` at 50 % |
/// | `focus_ring` | `chat.css:194-197` | [`Theme::focus_ring`] |
/// | `thinking_glow` | `chat.css:111` | `background` |
/// | `confirm_bg` | `chat.css:226` | the assistant bubble fill |
/// | `confirm_fg` | inherited root ink | `Theme::colors.text` |
/// | `fade` | the painted stand-in for `mask-image`, `chat.css:38` | `background` |
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatColors {
    /// User bubble fill (`--mk-chat-user-bg`, `chat.css:6`).
    pub user_bg: Rgba,
    /// Ink on the user bubble (`--mk-chat-user-fg`, `chat.css:7`).
    pub user_fg: Rgba,
    /// Assistant bubble fill (`--mk-chat-assistant-bg`, `chat.css:8`).
    pub assistant_bg: Rgba,
    /// Ink on the assistant bubble (`--mk-chat-assistant-fg`, `chat.css:9`).
    pub assistant_fg: Rgba,
    /// Centered system notice ink (`chat.css:81`).
    pub system_fg: Rgba,
    /// Composer text (`color: inherit`, `chat.css:155`).
    pub composer_text: Rgba,
    /// Composer placeholder (`chat.css:163-166`).
    pub placeholder: Rgba,
    /// Round action-button fill (`chat.css:182`).
    pub action_bg: Rgba,
    /// Action icon colour (`color: inherit`, `chat.css:183`).
    pub action_fg: Rgba,
    /// Action-button hover fill (the web declares none; this is the kit's subtle lift).
    pub action_hover_bg: Rgba,
    /// Recording microphone fill (`chat.css:200`).
    pub recording_bg: Rgba,
    /// Keyboard focus ring (`chat.css:194-197`).
    pub focus_ring: Rgba,
    /// Peak of the "Pensando…" sheen (`chat.css:111`).
    pub thinking_glow: Rgba,
    /// Confirmation bar fill (`chat.css:226`).
    pub confirm_bg: Rgba,
    /// Confirmation bar ink (inherited root colour).
    pub confirm_fg: Rgba,
    /// Painted bottom fade (the GPUI stand-in for the web `mask-image`, `chat.css:38`).
    pub fade: Rgba,
    explicit: u32,
}

impl ChatColors {
    /// The web palette for `theme` (`chat.css:4-9`, `chat.css:81,155,163,182,200`).
    pub fn themed(theme: &Theme) -> Self {
        let c = theme.colors;
        let assistant_bg = tint(c.bg, CHAT_ASSISTANT_BG_ALPHA);
        Self {
            user_bg: tint(c.text, CHAT_USER_BG_ALPHA),
            user_fg: c.bg,
            assistant_bg,
            assistant_fg: c.text,
            system_fg: tint(c.text, CHAT_SYSTEM_INK_ALPHA),
            composer_text: c.text,
            placeholder: tint(c.text, 0.5),
            action_bg: tint(c.bg, CHAT_ACTION_BG_ALPHA),
            action_fg: c.text,
            action_hover_bg: tint(c.bg, 0.55),
            recording_bg: tint(c.error, CHAT_RECORDING_BG_ALPHA),
            focus_ring: theme.focus_ring(),
            thinking_glow: c.bg,
            confirm_bg: assistant_bg,
            confirm_fg: c.text,
            fade: c.bg,
            explicit: 0,
        }
    }

    /// Re-derives every field the caller did **not** set explicitly from `themed`.
    pub(crate) fn merge_defaults(&self, themed: &ChatColors) -> ChatColors {
        let mut out = *self;
        macro_rules! keep {
            ($field:ident, $bit:expr) => {
                if self.explicit & $bit == 0 {
                    out.$field = themed.$field;
                }
            };
        }
        keep!(user_bg, USER_BG);
        keep!(user_fg, USER_FG);
        keep!(assistant_bg, ASSISTANT_BG);
        keep!(assistant_fg, ASSISTANT_FG);
        keep!(system_fg, SYSTEM_FG);
        keep!(composer_text, COMPOSER_TEXT);
        keep!(placeholder, PLACEHOLDER);
        keep!(action_bg, ACTION_BG);
        keep!(action_fg, ACTION_FG);
        keep!(action_hover_bg, ACTION_HOVER_BG);
        keep!(recording_bg, RECORDING_BG);
        keep!(focus_ring, FOCUS_RING);
        keep!(thinking_glow, THINKING_GLOW);
        keep!(confirm_bg, CONFIRM_BG);
        keep!(confirm_fg, CONFIRM_FG);
        keep!(fade, FADE);
        out.explicit = self.explicit;
        out
    }

    /// Whether `field` was fixed by the caller (not derived from the theme).
    pub fn is_explicit(&self, field: ChatColorField) -> bool {
        self.explicit & field.bit() != 0
    }

    /// User bubble fill. See [`ChatColors`].
    pub fn user_bg(mut self, color: Rgba) -> Self {
        self.user_bg = color;
        self.explicit |= USER_BG;
        self
    }

    /// Ink on the user bubble. See [`ChatColors`].
    pub fn user_fg(mut self, color: Rgba) -> Self {
        self.user_fg = color;
        self.explicit |= USER_FG;
        self
    }

    /// Assistant bubble fill. See [`ChatColors`].
    pub fn assistant_bg(mut self, color: Rgba) -> Self {
        self.assistant_bg = color;
        self.explicit |= ASSISTANT_BG;
        self
    }

    /// Ink on the assistant bubble. See [`ChatColors`].
    pub fn assistant_fg(mut self, color: Rgba) -> Self {
        self.assistant_fg = color;
        self.explicit |= ASSISTANT_FG;
        self
    }

    /// Centered system notice ink. See [`ChatColors`].
    pub fn system_fg(mut self, color: Rgba) -> Self {
        self.system_fg = color;
        self.explicit |= SYSTEM_FG;
        self
    }

    /// Composer text. See [`ChatColors`].
    pub fn composer_text(mut self, color: Rgba) -> Self {
        self.composer_text = color;
        self.explicit |= COMPOSER_TEXT;
        self
    }

    /// Composer placeholder. See [`ChatColors`].
    pub fn placeholder(mut self, color: Rgba) -> Self {
        self.placeholder = color;
        self.explicit |= PLACEHOLDER;
        self
    }

    /// Round action-button fill. See [`ChatColors`].
    pub fn action_bg(mut self, color: Rgba) -> Self {
        self.action_bg = color;
        self.explicit |= ACTION_BG;
        self
    }

    /// Action icon colour. See [`ChatColors`].
    pub fn action_fg(mut self, color: Rgba) -> Self {
        self.action_fg = color;
        self.explicit |= ACTION_FG;
        self
    }

    /// Action-button hover fill. See [`ChatColors`].
    pub fn action_hover_bg(mut self, color: Rgba) -> Self {
        self.action_hover_bg = color;
        self.explicit |= ACTION_HOVER_BG;
        self
    }

    /// Recording microphone fill. See [`ChatColors`].
    pub fn recording_bg(mut self, color: Rgba) -> Self {
        self.recording_bg = color;
        self.explicit |= RECORDING_BG;
        self
    }

    /// Keyboard focus ring. See [`ChatColors`].
    pub fn focus_ring(mut self, color: Rgba) -> Self {
        self.focus_ring = color;
        self.explicit |= FOCUS_RING;
        self
    }

    /// Peak of the "Pensando…" sheen. See [`ChatColors`].
    pub fn thinking_glow(mut self, color: Rgba) -> Self {
        self.thinking_glow = color;
        self.explicit |= THINKING_GLOW;
        self
    }

    /// Confirmation bar fill. See [`ChatColors`].
    pub fn confirm_bg(mut self, color: Rgba) -> Self {
        self.confirm_bg = color;
        self.explicit |= CONFIRM_BG;
        self
    }

    /// Confirmation bar ink. See [`ChatColors`].
    pub fn confirm_fg(mut self, color: Rgba) -> Self {
        self.confirm_fg = color;
        self.explicit |= CONFIRM_FG;
        self
    }

    /// Painted bottom fade. See [`ChatColors`].
    pub fn fade(mut self, color: Rgba) -> Self {
        self.fade = color;
        self.explicit |= FADE;
        self
    }
}

/// One overridable colour of [`ChatColors`] (for [`ChatColors::is_explicit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatColorField {
    UserBg,
    UserFg,
    AssistantBg,
    AssistantFg,
    SystemFg,
    ComposerText,
    Placeholder,
    ActionBg,
    ActionFg,
    ActionHoverBg,
    RecordingBg,
    FocusRing,
    ThinkingGlow,
    ConfirmBg,
    ConfirmFg,
    Fade,
}

impl ChatColorField {
    const fn bit(self) -> u32 {
        match self {
            ChatColorField::UserBg => USER_BG,
            ChatColorField::UserFg => USER_FG,
            ChatColorField::AssistantBg => ASSISTANT_BG,
            ChatColorField::AssistantFg => ASSISTANT_FG,
            ChatColorField::SystemFg => SYSTEM_FG,
            ChatColorField::ComposerText => COMPOSER_TEXT,
            ChatColorField::Placeholder => PLACEHOLDER,
            ChatColorField::ActionBg => ACTION_BG,
            ChatColorField::ActionFg => ACTION_FG,
            ChatColorField::ActionHoverBg => ACTION_HOVER_BG,
            ChatColorField::RecordingBg => RECORDING_BG,
            ChatColorField::FocusRing => FOCUS_RING,
            ChatColorField::ThinkingGlow => THINKING_GLOW,
            ChatColorField::ConfirmBg => CONFIRM_BG,
            ChatColorField::ConfirmFg => CONFIRM_FG,
            ChatColorField::Fade => FADE,
        }
    }
}

/// Every size the chat paints. [`Default`] is the web measurement; all fields are px unless noted.
///
/// | field | web source | default |
/// |---|---|---|
/// | `radius` | `--mk-chat-radius`, `chat.css:4` | 40 (`--mk-radius-2xl`) |
/// | `bubble_radius` | `--mk-chat-bubble-radius`, `chat.css:5` | 32 (`--mk-radius-bubble`) |
/// | `bubble_pad_x` / `bubble_pad_y` | `padding: 16px 24px`, `chat.css:50` | 24 / 16 |
/// | `bubble_font_size` | `font-size: 16px`, `chat.css:53` | 16 |
/// | `bubble_line_height` | `line-height: 1.3`, `chat.css:55` | 20.8 |
/// | `bubble_max_width` | `max-width: 80%`, `chat.css:49` | 0.8 (fraction of the list) |
/// | `messages_gap` | `gap: 12px`, `chat.css:34` | 12 |
/// | `messages_pad` | `padding: 16px 16px 80px`, `chat.css:36` | 16 (sides and top) |
/// | `fade_height` | `--mk-chat-fade`, `chat.css:28` | 64 |
/// | `composer_min_height` | `min-height: 64px`, `chat.css:147` | 64 |
/// | `composer_font_size` | `font-size: 24px`, `chat.css:157` | 24 (line 1.3) |
/// | `action_size` | `width/height: 64px`, `chat.css:177-181` | 64 (radius = size / 2) |
/// | `action_icon_size` | `iconSvg(..., 22)`, `engine.ts:52,59` | 22 |
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatMetrics {
    /// Radius of the whole chat window.
    pub radius: f32,
    /// Radius of a message bubble.
    pub bubble_radius: f32,
    /// Horizontal bubble padding.
    pub bubble_pad_x: f32,
    /// Vertical bubble padding.
    pub bubble_pad_y: f32,
    /// Bubble text size.
    pub bubble_font_size: f32,
    /// Bubble line height.
    pub bubble_line_height: f32,
    /// Bubble max width as a fraction of the message list (`0.8` = 80 %).
    pub bubble_max_width: f32,
    /// Gap between messages.
    pub messages_gap: f32,
    /// Sides and top padding of the message list (the bottom stays at the web 80 px).
    pub messages_pad: f32,
    /// Height of the bottom fade.
    pub fade_height: f32,
    /// Resting composer height.
    pub composer_min_height: f32,
    /// Composer text size (line height is 1.3×).
    pub composer_font_size: f32,
    /// Round send/mic button size (radius = half).
    pub action_size: f32,
    /// Icon size inside the round buttons.
    pub action_icon_size: f32,
}

impl Default for ChatMetrics {
    fn default() -> Self {
        Self {
            radius: CHAT_RADIUS,
            bubble_radius: CHAT_BUBBLE_RADIUS,
            bubble_pad_x: CHAT_BUBBLE_PAD_X,
            bubble_pad_y: CHAT_BUBBLE_PAD_Y,
            bubble_font_size: CHAT_BUBBLE_FONT,
            bubble_line_height: CHAT_BUBBLE_LINE_HEIGHT,
            bubble_max_width: CHAT_BUBBLE_MAX_W,
            messages_gap: CHAT_MESSAGES_GAP,
            messages_pad: CHAT_MESSAGES_PAD_X,
            fade_height: CHAT_FADE,
            composer_min_height: CHAT_COMPOSER_MIN_HEIGHT,
            composer_font_size: CHAT_COMPOSER_FONT,
            action_size: CHAT_ACTION_SIZE,
            action_icon_size: CHAT_ACTION_ICON,
        }
    }
}

impl ChatMetrics {
    /// Composer line height (`line-height: 1.3`, `chat.css:158`).
    pub fn composer_line_height(&self) -> f32 {
        self.composer_font_size * 1.3
    }

    /// Action-button radius (`border-radius: 32px`, `chat.css:181`): half the button.
    pub fn action_radius(&self) -> f32 {
        self.action_size / 2.0
    }
}

#[cfg(test)]
mod tests {
    use mk_theme::{Theme, rgb};

    use super::*;

    #[test]
    fn themed_colors_match_the_web_in_dark_and_light() {
        let dark = Theme::dark();
        let c = ChatColors::themed(&dark);
        assert_eq!(c.user_bg, tint(dark.colors.text, 0.62));
        assert_eq!(c.user_fg, dark.colors.bg);
        assert_eq!(c.assistant_bg, tint(dark.colors.bg, 0.58));
        assert_eq!(c.assistant_fg, dark.colors.text);
        assert_eq!(c.system_fg, tint(dark.colors.text, 0.62));
        assert_eq!(c.composer_text, dark.colors.text);
        assert_eq!(c.placeholder, tint(dark.colors.text, 0.5));
        assert_eq!(c.action_bg, tint(dark.colors.bg, 0.40));
        assert_eq!(c.action_fg, dark.colors.text);
        assert_eq!(c.recording_bg, tint(dark.colors.error, 0.50));
        assert_eq!(c.focus_ring, rgb(0x00AAFF));
        assert_eq!(c.thinking_glow, dark.colors.bg);
        assert_eq!(c.confirm_bg, c.assistant_bg);
        assert_eq!(c.confirm_fg, dark.colors.text);
        assert_eq!(c.fade, dark.colors.bg);
        assert!((c.user_bg.a - 0.62).abs() < 1e-6);
        assert!((c.assistant_bg.a - 0.58).abs() < 1e-6);
        assert!((c.placeholder.a - 0.5).abs() < 1e-6);
        assert!((c.action_bg.a - 0.40).abs() < 1e-6);
        assert!((c.recording_bg.a - 0.50).abs() < 1e-6);

        let light = Theme::light();
        let l = ChatColors::themed(&light);
        assert_eq!(l.user_bg, tint(light.colors.text, 0.62));
        assert_eq!(l.assistant_bg, tint(light.colors.bg, 0.58));
        assert_eq!(l.assistant_fg, light.colors.text);
        assert_eq!(l.focus_ring, rgb(0x005EEB));
    }

    #[test]
    fn metrics_default_to_the_web_measurements() {
        let m = ChatMetrics::default();
        assert_eq!(m.radius, 40.0);
        assert_eq!(m.bubble_radius, 32.0);
        assert_eq!(m.bubble_pad_x, 24.0);
        assert_eq!(m.bubble_pad_y, 16.0);
        assert_eq!(m.bubble_font_size, 16.0);
        assert!((m.bubble_line_height - 20.8).abs() < 1e-4);
        assert_eq!(m.bubble_max_width, 0.8);
        assert_eq!(m.messages_gap, 12.0);
        assert_eq!(m.messages_pad, 16.0);
        assert_eq!(m.fade_height, 64.0);
        assert_eq!(m.composer_min_height, 64.0);
        assert_eq!(m.composer_font_size, 24.0);
        assert!((m.composer_line_height() - 31.2).abs() < 1e-4);
        assert_eq!(m.action_size, 64.0);
        assert_eq!(m.action_radius(), 32.0);
        assert_eq!(m.action_icon_size, 22.0);
    }

    #[test]
    fn setters_mark_fields_explicit() {
        let c = ChatColors::themed(&Theme::dark())
            .user_bg(rgb(0x112233))
            .focus_ring(rgb(0xFF0000));
        assert!(c.is_explicit(ChatColorField::UserBg));
        assert!(c.is_explicit(ChatColorField::FocusRing));
        assert!(!c.is_explicit(ChatColorField::AssistantBg));
    }

    #[test]
    fn only_explicit_fields_survive_a_theme_change() {
        let custom = rgb(0x112233);
        let colors = ChatColors::themed(&Theme::dark()).user_bg(custom);
        let light = Theme::light();
        let merged = colors.merge_defaults(&ChatColors::themed(&light));
        assert_eq!(merged.user_bg, custom);
        assert_eq!(merged.assistant_bg, tint(light.colors.bg, 0.58));
        assert_eq!(merged.focus_ring, rgb(0x005EEB));
    }
}
