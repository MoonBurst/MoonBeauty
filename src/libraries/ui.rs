//! Small view helpers shared by the bar and the overlays.

use iced::widget::{image, svg};
use iced::{ContentFit, Element, Length};
use iced_layershell::reexport::Anchor;

/// An icon widget from a file path: `.svg` files draw as vectors, every other
/// extension draws as a bitmap. The caller sets the size and the fit.
pub fn path_icon<'a, M: 'a>(path: &str, size: f32, fit: ContentFit) -> Element<'a, M> {
    let side = Length::Fixed(size);
    if path.ends_with(".svg") {
        svg(svg::Handle::from_path(path))
            .width(side)
            .height(side)
            .into()
    } else {
        image(image::Handle::from_path(path))
            .width(side)
            .height(side)
            .content_fit(fit)
            .into()
    }
}

/// Map a stored corner name (`"top-right"` and so on) to layer-shell anchors.
pub fn corner_anchor(corner: &str) -> Anchor {
    let top = corner.contains("top");
    let right = corner.contains("right");
    match (top, right) {
        (true, true) => Anchor::Top | Anchor::Right,
        (true, false) => Anchor::Top | Anchor::Left,
        (false, true) => Anchor::Bottom | Anchor::Right,
        (false, false) => Anchor::Bottom | Anchor::Left,
    }
}
