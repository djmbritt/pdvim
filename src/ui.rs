//! What the window is drawn with, over GPUI: colours and the plain shapes
//! of geometry, the type the window's text is set in, and a [`Frame`] that
//! rectangles, text and pictures are drawn into at given places, painted
//! over the pages as one layer.

use std::sync::{Arc, OnceLock};

use gpui::{
    AnyElement, BorderStyle, Bounds, Corners, Div, Edges, FontWeight, Hsla, IntoElement,
    ParentElement, RenderImage, Rgba, SharedString, Styled, TextRun, canvas, div, font, point, px,
    size,
};

/// A colour, in sRGB with straight alpha, each part from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const WHITE: Self = Self::from_rgb(1.0, 1.0, 1.0);

    pub const fn from_rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn from_rgb8(red: u8, green: u8, blue: u8) -> Self {
        Self::from_rgba8(red, green, blue, 1.0)
    }

    pub const fn from_rgba8(red: u8, green: u8, blue: u8, a: f32) -> Self {
        Self {
            r: byte(red),
            g: byte(green),
            b: byte(blue),
            a,
        }
    }

    /// The colour as GPUI takes it.
    pub fn gpui(self) -> Hsla {
        Rgba {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
        .into()
    }
}

/// A byte of a colour as a part from 0 to 1.
const fn byte(value: u8) -> f32 {
    // Exact: a byte fits in an f32's mantissa.
    #[expect(clippy::as_conversions, reason = "From is not const")]
    let value = value as f32;
    value / 255.0
}

/// A place in the window, in logical pixels from its top-left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// How far it is to another point.
    pub fn distance(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// A width and a height, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const ZERO: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// A rectangle: its top-left corner and its size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rectangle {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rectangle {
    pub const fn position(self) -> Point {
        Point::new(self.x, self.y)
    }

    pub const fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    fn bounds(self, origin: gpui::Point<gpui::Pixels>) -> Bounds<gpui::Pixels> {
        Bounds::new(
            at(origin, self.x, self.y),
            size(px(self.width), px(self.height)),
        )
    }
}

/// A page, or any picture, as GPUI draws it: its pixels in BGRA.
pub type Picture = Arc<RenderImage>;

/// A picture of pixels in RGBA, a row after another, `width` wide; a
/// white dot when there are too few pixels for that.
pub fn picture(width: u32, height: u32, mut rgba: Vec<u8>) -> Picture {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(width, height, rgba)
        .unwrap_or_else(|| image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])));
    Arc::new(RenderImage::new([image::Frame::new(buffer)]))
}

/// The family of the system's monospaced type, which the window's text is
/// set in.
pub fn mono_family() -> SharedString {
    static FAMILY: OnceLock<SharedString> = OnceLock::new();
    FAMILY
        .get_or_init(|| {
            use font_kit::family_name::FamilyName;
            use font_kit::properties::Properties;
            use font_kit::source::SystemSource;
            SystemSource::new()
                .select_best_match(&[FamilyName::Monospace], &Properties::new())
                .ok()
                .and_then(|handle| handle.load().ok())
                .map_or_else(|| "monospace".into(), |font| font.family_name().into())
        })
        .clone()
}

/// The weight of the type: bold or not.
const fn weight(bold: bool) -> FontWeight {
    if bold {
        FontWeight::BOLD
    } else {
        FontWeight::NORMAL
    }
}

/// Text in the monospaced type, at a size, bold or not.
pub fn mono(content: Div, size: f32, bold: bool) -> Div {
    content
        .font_family(mono_family())
        .text_size(px(size))
        .line_height(px(size * 1.25))
        .font_weight(weight(bold))
}

/// A line of text in the monospaced type, in a colour, kept on one line.
pub fn label(content: impl Into<String>, size: f32, colour: Color) -> Div {
    mono(div(), size, false)
        .text_color(colour.gpui())
        .whitespace_nowrap()
        .child(SharedString::from(content.into()))
}

/// The same in bold.
pub fn bold(content: impl Into<String>, size: f32, colour: Color) -> Div {
    mono(div(), size, true)
        .text_color(colour.gpui())
        .whitespace_nowrap()
        .child(SharedString::from(content.into()))
}

/// How text drawn in a [`Frame`] lines up with the point it is drawn at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// The point is the middle of its left edge.
    Left,
    /// The point is its centre.
    Center,
}

/// A line of text to draw in a [`Frame`].
#[derive(Debug, Clone)]
pub struct Text {
    pub content: String,
    pub position: Point,
    pub color: Color,
    pub size: f32,
    pub bold: bool,
    pub align: Align,
}

/// One thing drawn in a [`Frame`].
enum Drawn {
    Fill(Rectangle, Color),
    Stroke(Rectangle, f32, Color),
    Picture(Rectangle, Picture),
    Text(Text),
}

/// Shapes, text and pictures drawn at places of their own over an area,
/// the last drawn on top, and painted in that order: what an iced canvas
/// drew.
pub struct Frame {
    drawn: Vec<Drawn>,
    size: Size,
}

impl Frame {
    /// An empty frame over an area of this size.
    pub const fn new(size: Size) -> Self {
        Self {
            drawn: Vec::new(),
            size,
        }
    }

    /// The height of the area.
    pub const fn height(&self) -> f32 {
        self.size.height
    }

    /// Fills a rectangle with a colour.
    pub fn fill_rectangle(&mut self, at: Point, size: Size, colour: Color) {
        if size.width <= 0.0 || size.height <= 0.0 || colour.a <= 0.0 {
            return;
        }
        self.drawn.push(Drawn::Fill(area(at, size), colour));
    }

    /// Draws a line round the inside of a rectangle.
    pub fn stroke_rectangle(&mut self, at: Point, size: Size, width: f32, colour: Color) {
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        self.drawn
            .push(Drawn::Stroke(area(at, size), width, colour));
    }

    /// Draws a picture to fill a rectangle, pixel for pixel when it is
    /// the size of the rectangle on screen.
    pub fn draw_image(&mut self, area: Rectangle, picture: &Picture) {
        if area.width <= 0.0 || area.height <= 0.0 {
            return;
        }
        self.drawn.push(Drawn::Picture(area, Arc::clone(picture)));
    }

    /// Draws a line of text.
    pub fn fill_text(&mut self, text: Text) {
        self.drawn.push(Drawn::Text(text));
    }

    /// What was drawn, as a layer over the whole of its parent, painted in
    /// the order it was drawn.
    pub fn into_layer(self) -> AnyElement {
        let drawn = self.drawn;
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let origin = bounds.origin;
                for item in drawn {
                    match item {
                        Drawn::Fill(area, colour) => {
                            window.paint_quad(gpui::fill(area.bounds(origin), colour.gpui()));
                        }
                        Drawn::Stroke(area, width, colour) => window.paint_quad(gpui::quad(
                            area.bounds(origin),
                            Corners::default(),
                            gpui::transparent_black(),
                            Edges::all(px(width)),
                            colour.gpui(),
                            BorderStyle::Solid,
                        )),
                        Drawn::Picture(area, picture) => {
                            // A picture GPUI cannot place is left out.
                            let _: gpui::Result<()> = window.paint_image(
                                area.bounds(origin),
                                Corners::default(),
                                picture,
                                0,
                                false,
                            );
                        }
                        Drawn::Text(text) => {
                            let runs = [TextRun {
                                len: text.content.len(),
                                font: gpui::Font {
                                    weight: weight(text.bold),
                                    ..font(mono_family())
                                },
                                color: text.color.gpui(),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }];
                            let line = window.text_system().shape_line(
                                text.content.into(),
                                px(text.size),
                                &runs,
                                None,
                            );
                            let height = text.size * 1.25;
                            let left = match text.align {
                                Align::Left => text.position.x,
                                Align::Center => text.position.x - f32::from(line.width) / 2.0,
                            };
                            let place = at(origin, left, text.position.y - height / 2.0);
                            let _: gpui::Result<()> = line.paint(place, px(height), window, cx);
                        }
                    }
                }
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }
}

/// A point so far across and down from an origin.
fn at(origin: gpui::Point<gpui::Pixels>, across: f32, down: f32) -> gpui::Point<gpui::Pixels> {
    point(
        px(f32::from(origin.x) + across),
        px(f32::from(origin.y) + down),
    )
}

/// A rectangle at a point, of a size.
const fn area(at: Point, size: Size) -> Rectangle {
    Rectangle {
        x: at.x,
        y: at.y,
        width: size.width,
        height: size.height,
    }
}
