//! Small component library modeled on Zed's `ui` crate: semantic theme
//! tokens, `RenderOnce` builders and consistent interaction states.
//!
//! Components expose their full builder API (all sizes, styles, states) even
//! where the screens do not use every option yet.
#![allow(dead_code)]

mod animation;
mod button;
mod icon;
mod label;
mod list_item;
mod scrollbar;
pub mod pi_gui_theme;
mod theme;
pub mod user_theme;

pub use animation::{AnimationTicker, phase as animation_phase};
pub use button::{Button, ButtonSize, ButtonStyle, IconButton, TintColor};
pub use icon::{Assets, Icon, IconName, IconSize, Spinner};
pub use label::{Label, LabelSize, LoadingLabel};
pub use list_item::{Indicator, KeyHint, ListItem, Tooltip};
pub use scrollbar::scrollbar;
pub use theme::{ActiveTheme, Color, SyntaxColors, Theme, ThemeColors};

use gpui::{Div, div, prelude::*};

/// One line ending in "…" when it does not fit. Use instead of gpui's `truncate()`:
/// that one keeps its first, unbounded measurement and clips mid-letter, while a
/// one-line clamp measures again at the final width.
pub trait OneLine: Styled + Sized {
    fn one_line(self) -> Self {
        self.whitespace_normal().line_clamp(1).text_ellipsis()
    }
}

impl<T: Styled> OneLine for T {}

/// Horizontal stack with centered items, like Zed's `h_flex`.
pub fn h_flex() -> Div {
    div().flex().flex_row().items_center()
}

/// Vertical stack, like Zed's `v_flex`.
pub fn v_flex() -> Div {
    div().flex().flex_col()
}

pub mod prelude {
    pub use super::{
        ActiveTheme as _, Button, ButtonSize, ButtonStyle, Color, Icon, IconButton, IconName,
        IconSize, Indicator, KeyHint, Label, LabelSize, ListItem, LoadingLabel, OneLine as _, Spinner, TintColor,
        Tooltip, h_flex, v_flex,
    };
    pub use gpui::prelude::*;
}

/// A panel's empty state: an icon on a soft tile and one muted line, centred.
pub fn empty_state(icon: IconName, message: impl Into<gpui::SharedString>, colors: &ThemeColors) -> Div {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(gpui::px(12.))
        .px(gpui::px(24.))
        .child(
            div()
                .size(gpui::px(40.))
                .rounded(gpui::px(12.))
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.text.opacity(0.06))
                .child(Icon::new(icon).size(IconSize::Medium).color(Color::Muted)),
        )
        .child(div().text_center().child(Label::new(message).size(LabelSize::Small).color(Color::Muted)))
}

/// Menus, popovers, the palette and dialogs float on this: a step lighter
/// than raised surfaces in dark themes (plus a shadow), and no outline.
pub fn overlay_background(colors: &ThemeColors) -> gpui::Hsla {
    let raised = colors.elevated_surface_background;
    if raised.l < 0.5 {
        let mut lighter = raised;
        lighter.l = (lighter.l + 0.035).min(1.);
        lighter
    } else {
        raised
    }
}
