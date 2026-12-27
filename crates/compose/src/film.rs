//! A small moving picture behind what is painted. Everything in it is painted once; the compositor moves it, so it costs the
//! program nothing while it plays. Sizes are physical pixels.
use crate::glass::{fade, span, ui_color};
use crate::{Bitmap, Gfx, Layer};
use smooth_shapes::color::Color;
use smooth_shapes::Rect;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    X,
    Y,
    Opacity,
    Turn,
}
/// One picture and how it moves: along each way so many seconds for a round through these values, each at a time from 0 to 1.
pub struct Still {
    pub pic: Rc<Bitmap>,
    pub at: (f32, f32),
    pub opacity: f32,
    pub ways: Vec<(Way, f32, Vec<(f32, f32)>)>,
}
pub struct Film {
    pub visual: ContainerVisual,
    layers: Vec<Layer>,
}

impl Film {
    /// The first picture is the ground and lies still. The others melt away in the lowest part of the height, `melt`.
    pub fn new(gfx: &Rc<Gfx>, r: Rect, melt: f32, stills: &[Still], moves: bool, time: Duration) -> Result<Film> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
        visual.SetClip(&c.CreateInsetClip()?)?;
        let mask = c.CreateLinearGradientBrush()?;
        mask.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        mask.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        for (at, a) in [(0.0, 1.0), (1.0 - melt, 1.0), (1.0 - melt * 0.75, 0.84), (1.0 - melt * 0.5, 0.5), (1.0 - melt * 0.25, 0.16), (1.0, 0.0)] {
            mask.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(Color::WHITE.alpha(a)))?)?;
        }
        let mut layers = vec![];
        for (n, s) in stills.iter().enumerate() {
            let (w, h) = (s.pic.w as f32, s.pic.h as f32);
            let l = gfx.layer()?;
            l.paint(w, h, 1.0, |p| p.image_fit(&s.pic, p.area(), 1.0))?;
            // What turns has to be a thing of its own; the rest is a window onto a picture that moves behind it.
            let turns = s.ways.iter().any(|w| w.0 == Way::Turn);
            let own = turns || n == 0;
            let sprite = if own {
                l.visual.SetOffset(Vector3 { X: s.at.0, Y: s.at.1, Z: 0.0 })?;
                l.visual.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
                l.visual.clone()
            } else {
                let v = c.CreateSpriteVisual()?;
                v.SetSize(Vector2 { X: r.w, Y: r.h })?;
                l.brush().SetOffset(Vector2 { X: s.at.0, Y: s.at.1 })?;
                let b = c.CreateMaskBrush()?;
                b.SetSource(l.brush())?;
                b.SetMask(&mask)?;
                v.SetBrush(&b)?;
                v
            };
            sprite.SetOpacity(s.opacity)?;
            if moves {
                for (way, secs, keys) in &s.ways {
                    let a = c.CreateScalarKeyFrameAnimation()?;
                    let linear = c.CreateLinearEasingFunction()?;
                    for (t, v) in keys {
                        a.InsertKeyFrameWithEasingFunction(*t, *v, &linear)?;
                    }
                    a.SetDuration(span(Duration::from_secs_f32(*secs)))?;
                    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                    match way {
                        Way::X if !own => l.brush().StartAnimation(h!("Offset.X"), &a)?,
                        Way::Y if !own => l.brush().StartAnimation(h!("Offset.Y"), &a)?,
                        Way::X => sprite.StartAnimation(h!("Offset.X"), &a)?,
                        Way::Y => sprite.StartAnimation(h!("Offset.Y"), &a)?,
                        Way::Opacity => sprite.StartAnimation(h!("Opacity"), &a)?,
                        Way::Turn => sprite.StartAnimation(h!("RotationAngleInDegrees"), &a)?,
                    }
                }
            }
            visual.Children()?.InsertAtTop(&sprite)?;
            layers.push(l);
        }
        fade(&visual, Some(0.0), 1.0, time, Duration::ZERO)?;
        Ok(Film { visual, layers })
    }
    /// The graphics device was replaced since it was painted.
    pub fn stale(&self) -> bool {
        self.layers.iter().any(Layer::stale)
    }
}
