//! The Ctrl+/ overlay: every shortcut, grouped by area, styled like the palette.
//! Keys are written the macOS way; `KeyHint` translates them elsewhere.

use gpui::{AnyElement, Context, KeyDownEvent, Window, anchored, deferred, div, point, px};

use super::{HubView, NextTab, PreviousTab};
use crate::ui::prelude::*;

/// (area, keys, what they do). " / " separates alternative keys.
pub(super) const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("General", "⌘K", "Search anything"),
    ("General", "⌘,", "Settings"),
    ("General", "⌘/", "Keyboard shortcuts"),
    ("General", "⌘O", "Add a workspace folder"),
    ("General", "⌘E", "Open the project in your editor"),
    ("General", "⌘⇧F", "Search messages in every session"),
    ("General", "⌘⇧R", "Reload open sessions"),
    ("Sessions", "⌘N / ⌘⇧O", "New session"),
    ("Sessions", "⌘W", "Close session"),
    ("Sessions", "⌘1…9", "Go to a tab"),
    ("Sessions", "⌘⇧[ / ⌘⇧]", "Previous or next tab"),
    ("Panels", "⌘B", "Show or hide the sidebar"),
    ("Panels", "⌘R", "Show or hide the right panel"),
    ("Panels", "⌘⇧E", "Expand or collapse step details"),
    ("Panels", "⌘J", "Show or hide the terminal"),
    ("Panels", "⌃⇧`", "New terminal"),
    ("Panels", "⌘⇧A", "Add the terminal selection to the message"),
    ("Chat", "↩", "Send, or queue while pi works"),
    ("Chat", "⌘↩", "Steer the run now"),
    ("Chat", "⇧↩", "New line"),
    ("Chat", "Esc", "Stop the run, or dismiss a question"),
    ("Chat", "⇧Tab", "Next permission mode"),
    ("Chat", "⌘⇧M", "Pick a model"),
    ("Chat", "⌘F", "Find in chat"),
    ("Chat", "⌘S", "Stash the draft"),
    ("Chat", "⌘⇧T", "Session tree"),
    ("Chat", "⌘⇧C", "Compact context"),
    ("Chat", "↑", "Previous prompt"),
];

impl HubView {
    /// Takes the focus while open, so Esc reaches it before the chat's Esc.
    pub(super) fn toggle_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcuts_open = !self.shortcuts_open;
        if self.shortcuts_open {
            window.focus(&self.shortcuts_focus);
            self.focus_active_chat = false;
        } else {
            self.focus_active_chat = true;
        }
        cx.notify();
    }

    fn on_shortcuts_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            self.toggle_shortcuts(window, cx);
            cx.stop_propagation();
        }
    }

    /// Ctrl+Shift+[ and ]: the open session tabs, wrapping around.
    pub(super) fn cycle_tab(&mut self, forward: bool, cx: &mut Context<Self>) {
        let tabs = self.tab_chats();
        if tabs.is_empty() {
            return;
        }
        let current = tabs
            .iter()
            .position(|(_, view)| Some(view) == self.active_chat.as_ref());
        let next = match current {
            Some(index) if forward => (index + 1) % tabs.len(),
            Some(index) => (index + tabs.len() - 1) % tabs.len(),
            None => 0,
        };
        self.activate(tabs[next].1.clone(), cx);
    }

    pub(super) fn previous_tab(&mut self, _: &PreviousTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(false, cx);
    }

    pub(super) fn next_tab(&mut self, _: &NextTab, _: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(true, cx);
    }

    pub(super) fn render_shortcuts(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shortcuts_open {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let mut list: Vec<AnyElement> = Vec::new();
        let mut last_area = "";
        for (area, keys, what) in SHORTCUTS {
            if *area != last_area {
                list.push(
                    div()
                        .px(px(10.))
                        .pt(px(if last_area.is_empty() { 4. } else { 12. }))
                        .pb(px(4.))
                        .child(Label::new(*area).size(LabelSize::Small).color(Color::Muted))
                        .into_any_element(),
                );
                last_area = *area;
            }
            list.push(
                h_flex()
                    .h(px(30.))
                    .px(px(10.))
                    .gap(px(10.))
                    .child(div().flex_1().min_w(px(0.)).child(Label::new(*what)))
                    .children(keys.split(" / ").map(KeyHint::new))
                    .into_any_element(),
            );
        }
        let viewport = window.viewport_size();
        let width = px(super::palette::PALETTE_WIDTH).min(viewport.width - px(32.));
        let left = (viewport.width - width) / 2.;
        Some(
            deferred(
                anchored().position(point(left, px(6.))).child(
                    v_flex()
                        .id("shortcuts")
                        .track_focus(&self.shortcuts_focus)
                        .on_key_down(cx.listener(Self::on_shortcuts_key))
                        .w(width)
                        .max_h(viewport.height * 0.8)
                        .rounded(px(12.))
                        .bg(crate::ui::overlay_background(&colors))
                        .shadow_lg()
                        .occlude()
                        .on_mouse_down_out(cx.listener(|this, _, window, cx| this.toggle_shortcuts(window, cx)))
                        .child(
                            h_flex()
                                .h(px(48.))
                                .px(px(14.))
                                .gap(px(10.))
                                .border_b_1()
                                .border_color(colors.border_variant)
                                .child(Icon::new(IconName::Keyboard).size(IconSize::Medium).color(Color::Muted))
                                .child(div().flex_1().child(Label::new("Keyboard shortcuts")))
                                .child(KeyHint::new("Esc")),
                        )
                        .child(
                            div()
                                .id("shortcuts-scroll")
                                .relative()
                                .flex_1()
                                .min_h(px(0.))
                                .overflow_y_scroll()
                                .track_scroll(&self.shortcuts_scroll)
                                .child(div().p(px(6.)).children(list))
                                .children(crate::ui::scrollbar(&self.shortcuts_scroll, cx)),
                        ),
                ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}
