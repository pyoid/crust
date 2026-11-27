//! One scrollbar for every scrolling area: a thin rounded thumb over the
//! right edge, sized to how much of the content is visible. gpui 0.2.2 draws
//! none for `overflow_y_scroll` divs.

use gpui::{AnyElement, App, IntoElement, ScrollHandle, Styled, div, px};

use super::ActiveTheme as _;

/// The thumb for the area that `handle` tracks, or `None` when everything fits.
/// Add it as a child of that scrolling element (made `relative()`): content
/// there moves with the scroll, so the thumb adds the offset back.
pub fn scrollbar(handle: &ScrollHandle, cx: &App) -> Option<AnyElement> {
    let viewport = handle.bounds().size.height;
    let overflow = handle.max_offset().height;
    if viewport <= px(0.) || overflow <= px(1.) {
        return None;
    }
    let content = viewport + overflow;
    let thumb = (viewport * (viewport / content)).max(px(32.));
    let scrolled = (-handle.offset().y).clamp(px(0.), overflow);
    let top = (viewport - thumb) * (scrolled / overflow);
    let colors = &cx.theme().colors;
    Some(
        div()
            .absolute()
            .top(scrolled + top + px(2.))
            .right(px(2.))
            .w(px(6.))
            .h(thumb - px(4.))
            .rounded_full()
            .bg(colors.text.opacity(0.28))
            .into_any_element(),
    )
}
