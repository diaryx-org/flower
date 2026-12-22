//! A piece drawn by Blitz's own renderer, straight from what Typst set.
//!
//! As an SVG, a piece is written out, read back, turned to outlines and
//! made a bitmap of again at each keystroke, on another thread, and lands a
//! frame or two after the pages it is of. A [`Drawn`] is the same piece as
//! the renderer's own commands (twig-export's `drawing`): it is on the
//! screen in the frame that shows its pages, and its text is glyphs, drawn
//! from the renderer's atlas as the rest of the window's text is.
//!
//! A piece with something in it a drawing does not say (a picture, a
//! gradient, an emoji) is still its SVG; so is every piece in a browser,
//! and one set in another process (`typeset.rs`).

use std::sync::{Arc, Mutex};

use anyrender::recording::RenderCommand;
use anyrender::{Glyph, PaintScene, RenderContext, Scene};
use dioxus_native::{CustomWidgetAttr, Widget};
use kurbo::{Affine, BezPath, Vec2};
use peniko::{Blob, Color, Fill, FontData};
use twig_export::drawing::{Cap, Drawing, Face, Item, Join, Rgba, Segment, Stroke};

/// A piece as what to draw, in points from its top left. Cheap to clone;
/// two are equal when they are the one.
#[derive(Clone, Debug)]
pub struct Drawn {
    scene: Arc<Scene>,
    /// How wide the piece is, in points.
    width: f64,
}

impl PartialEq for Drawn {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.scene, &other.scene)
    }
}

impl Drawn {
    pub(crate) fn new(drawing: Drawing, width: f64) -> Self {
        Drawn {
            scene: Arc::new(scene(drawing)),
            width,
        }
    }

    /// What it draws, `scale` pixels a point.
    pub(crate) fn at(&self, scale: f64) -> Scene {
        let scale = Affine::scale(scale);
        let mut scene = (*self.scene).clone();
        for c in &mut scene.commands {
            match c {
                RenderCommand::PushClipLayer(c) => c.transform = scale * c.transform,
                RenderCommand::Fill(c) => c.transform = scale * c.transform,
                RenderCommand::Stroke(c) => c.transform = scale * c.transform,
                RenderCommand::GlyphRun(c) => c.transform = scale * c.transform,
                // `scene` makes no others.
                _ => {}
            }
        }
        scene
    }

    /// It as an `object`'s `data`, for one node: Blitz takes the widget out
    /// of it as the node is made or changed.
    pub(crate) fn attr(&self) -> CustomWidgetAttr {
        CustomWidgetAttr::new(self.clone())
    }
}

impl Widget for Drawn {
    fn paint(
        &mut self,
        _: &mut dyn RenderContext,
        _: &blitz_dom::node::ComputedStyles,
        width: u32,
        _: u32,
        _: f64,
    ) -> Scene {
        // By its width both ways: Blitz rounds a box to whole pixels, its
        // height by where it falls on the screen, and glyphs scaled to that
        // would be another size at each step of a scroll.
        self.at(f64::from(width) / self.width)
    }
}

fn scene(drawing: Drawing) -> Scene {
    let mut out = Scene::new();
    for item in drawing.items {
        match item {
            Item::Glyphs {
                face,
                size,
                fill,
                glyphs,
                transform,
            } => out.draw_glyphs(
                &font(&face),
                size as f32,
                false,
                &face.coords(),
                Vec2::ZERO,
                Fill::NonZero,
                color(fill),
                1.0,
                Affine::new(transform),
                None,
                glyphs.iter().map(|g| Glyph {
                    id: g.id.into(),
                    x: g.x as f32,
                    y: g.y as f32,
                }),
                Default::default(),
            ),
            Item::Path {
                path,
                fill,
                stroke,
                transform,
            } => {
                let (path, at) = (bez(&path), Affine::new(transform));
                if let Some(f) = fill {
                    let rule = if f.even_odd {
                        Fill::EvenOdd
                    } else {
                        Fill::NonZero
                    };
                    out.fill(rule, at, color(f.color), None, &path, Default::default());
                }
                if let Some(s) = stroke {
                    let c = color(s.color);
                    out.stroke(&pen(s), at, c, None, &path, Default::default());
                }
            }
            Item::Clip { path, transform } => {
                out.push_clip_layer(Fill::NonZero, Affine::new(transform), &bez(&path));
            }
            Item::Unclip => out.pop_layer(),
        }
    }
    out
}

/// `face`'s font as the renderer knows it: the same one each time, since
/// it keeps the glyphs it has drawn by the font they are of.
fn font(face: &Face) -> FontData {
    static FONTS: Mutex<Vec<FontData>> = Mutex::new(Vec::new());
    let bytes: &[u8] = face.as_ref();
    let mut fonts = FONTS.lock().unwrap_or_else(|e| e.into_inner());
    // By where its bytes are: a font kept here is never let go, so no other
    // can come to be there.
    if let Some(f) = fonts
        .iter()
        .find(|f| f.index == face.index() && std::ptr::eq(f.data.data(), bytes))
    {
        return f.clone();
    }
    let f = FontData::new(Blob::new(Arc::new(face.clone())), face.index());
    fonts.push(f.clone());
    f
}

fn color([r, g, b, a]: Rgba) -> Color {
    Color::new([r, g, b, a])
}

fn bez(path: &[Segment]) -> BezPath {
    let at = |[x, y]: [f64; 2]| kurbo::Point::new(x, y);
    let mut out = BezPath::new();
    for s in path {
        match *s {
            Segment::Move(p) => out.move_to(at(p)),
            Segment::Line(p) => out.line_to(at(p)),
            Segment::Cubic(a, b, p) => out.curve_to(at(a), at(b), at(p)),
            Segment::Close => out.close_path(),
        }
    }
    out
}

fn pen(s: Stroke) -> kurbo::Stroke {
    let pen = kurbo::Stroke::new(s.width)
        .with_caps(match s.cap {
            Cap::Butt => kurbo::Cap::Butt,
            Cap::Round => kurbo::Cap::Round,
            Cap::Square => kurbo::Cap::Square,
        })
        .with_join(match s.join {
            Join::Miter => kurbo::Join::Miter,
            Join::Round => kurbo::Join::Round,
            Join::Bevel => kurbo::Join::Bevel,
        })
        .with_miter_limit(s.miter_limit);
    match s.dash {
        Some((lengths, start)) => pen.with_dashes(start, lengths),
        None => pen,
    }
}
