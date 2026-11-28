//! The pieces the window's lists and panels are made of, in GPUI.

use gpui::{Div, InteractiveElement as _, MouseButton, ParentElement as _, Styled as _, div, px};

use super::{Message, pointer, window};
use crate::theme::Colours;
use crate::ui::Color;

/// Something that does this when clicked, with the pointer showing so.
pub(super) fn clickable(content: Div, click: pointer::Click) -> Div {
    content
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window::send(Message::Clicked(click), window, cx);
        })
}

/// Takes the room left in its row, and cuts off what is too long for it.
pub(super) fn filling(content: Div) -> Div {
    div()
        .flex_grow()
        .min_w(px(0.0))
        .overflow_hidden()
        .child(content)
}

/// Exactly so wide, cutting off what is too long for it.
pub(super) fn cut_to(width: f32, content: Div) -> Div {
    div()
        .w(px(width))
        .flex_none()
        .min_w(px(0.0))
        .overflow_hidden()
        .child(content)
}

/// A panel over the pages: the list's colour, framed, its corners rounded
/// by so much.
pub(super) fn panel(content: Div, chrome: Colours, radius: f32) -> Div {
    content
        .bg(chrome.list.gpui())
        .border_1()
        .border_color(chrome.list_border.gpui())
        .rounded(px(radius))
        .overflow_hidden()
}

/// A background of this colour, or none.
pub(super) fn shaded(content: Div, shade: Option<Color>) -> Div {
    match shade {
        Some(shade) => content.bg(shade.gpui()),
        None => content,
    }
}

/// A layer over the whole of its parent.
pub(super) fn layer() -> Div {
    div().absolute().inset_0()
}

/// A layer that holds a panel in the middle of its parent, a margin from
/// its edges.
pub(super) fn centred(panel: Div) -> Div {
    layer()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(panel)
}

/// A layer that holds a band along the bottom of its parent.
pub(super) fn along_bottom(band: Div) -> Div {
    layer()
        .flex()
        .flex_col()
        .justify_end()
        .overflow_hidden()
        .child(band.w_full())
}
