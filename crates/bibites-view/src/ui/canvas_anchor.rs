//! Where a hand-drawn panel goes in the canvas the window really has (SPEC-039).
//!
//! The panels are written in the reference px of the 1920 x 1080 capture. The canvas is `window / UIScaler.totalScale`, which is that size only in a 16:9
//! window at UI scale 1 (`Utility/UIScaler.cs`: `scaleFactor = min(h / 1080, w / 1920) * UIScale`). A panel keeps its capture coordinates and says which
//! point of the canvas it hangs from (the prefab's `RectTransform` anchor): this moves it by that share of what the canvas has more (or less) than the
//! capture. At the capture's canvas the move is exactly zero, so nothing changes there.

use bibites_core::math::Vec2;

use super::UiFrame;
use super::ui_layout::CAPTURE_CANVAS;

/// A panel's place in the window: the scale to draw at and the move its anchor makes, in capture (reference) px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasAnchor {
    /// Screen pixels per canvas unit the panel is drawn at.
    pub s: f32,
    /// The canvas the panel sees, in canvas units (`window / s`).
    pub canvas: Vec2,
    /// What an anchored point moves by, in canvas units.
    pub shift: Vec2,
}

impl CanvasAnchor {
    /// The panel anchored at `(ax, ay)` of the canvas (0 = left / top, 0.5 = middle, 1 = right / bottom), drawn at the UI's own scale.
    #[must_use]
    pub fn new(width: f32, height: f32, ax: f32, ay: f32) -> Self {
        Self::with_scale(width, height, UiFrame::scaler(width, height), ax, ay)
    }

    /// As [`Self::new`], but the scale never makes the capture's 1920 x 1080 wider than the window: a panel that has no room for itself (UI scale above 1)
    /// shrinks to the window instead of leaving it. Equal to `new` whenever the capture fits.
    #[must_use]
    pub fn fitted(width: f32, height: f32, ax: f32, ay: f32) -> Self {
        let scale = UiFrame::scaler(width, height)
            .min(width / CAPTURE_CANVAS[0])
            .min(height / CAPTURE_CANVAS[1]);
        Self::with_scale(width, height, scale, ax, ay)
    }

    fn with_scale(width: f32, height: f32, s: f32, ax: f32, ay: f32) -> Self {
        let canvas = Vec2::new(width / s, height / s);
        Self {
            s,
            canvas,
            shift: Vec2::new(
                (canvas.x - CAPTURE_CANVAS[0]) * ax,
                (canvas.y - CAPTURE_CANVAS[1]) * ay,
            ),
        }
    }

    /// The window pixel of the capture's point `(x, y)`.
    #[must_use]
    pub fn at(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new((x + self.shift.x) * self.s, (y + self.shift.y) * self.s)
    }

    /// The window size of a `w` x `h` capture size.
    #[must_use]
    pub fn size(&self, w: f32, h: f32) -> Vec2 {
        Vec2::new(w * self.s, h * self.s)
    }

    /// `rect` (`[x, y, w, h]` in capture px) moved by the anchor, still in capture px.
    #[must_use]
    pub fn moved(&self, rect: [f32; 4]) -> [f32; 4] {
        [
            rect[0] + self.shift.x,
            rect[1] + self.shift.y,
            rect[2],
            rect[3],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::set_ui_scale_settings;

    #[test]
    fn at_the_capture_canvas_every_anchor_stays_put() {
        set_ui_scale_settings(true, 1.0, 1.0);
        for (ax, ay) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (0.5, 0.0)] {
            for place in [
                CanvasAnchor::new(1920.0, 1080.0, ax, ay),
                CanvasAnchor::fitted(1920.0, 1080.0, ax, ay),
            ] {
                assert_eq!(place.s, 1.0);
                assert_eq!(place.shift, Vec2::ZERO);
                assert_eq!(place.at(12.5, 700.0), Vec2::new(12.5, 700.0));
            }
        }
    }

    #[test]
    fn an_anchor_takes_its_share_of_what_the_canvas_has_more() {
        set_ui_scale_settings(true, 1.0, 1.0);
        // 2560 x 1080: 640 more across.
        let place = CanvasAnchor::new(2560.0, 1080.0, 0.5, 1.0);
        assert_eq!(place.shift, Vec2::new(320.0, 0.0));
        // 1920 x 1200: 120 more down, so the bottom edge moves the whole 120.
        let place = CanvasAnchor::new(1920.0, 1200.0, 0.0, 1.0);
        assert_eq!(place.shift, Vec2::new(0.0, 120.0));
        assert_eq!(place.at(0.0, 1080.0).y, 1200.0);
    }

    #[test]
    fn fitted_shrinks_to_the_window_when_the_ui_scale_leaves_no_room() {
        set_ui_scale_settings(true, 1.0, 1.33);
        let own = CanvasAnchor::new(1920.0, 1080.0, 0.5, 0.0);
        assert!(
            own.canvas.x < CAPTURE_CANVAS[0],
            "the plain scale overflows"
        );
        let fitted = CanvasAnchor::fitted(1920.0, 1080.0, 0.5, 0.0);
        assert!((fitted.s - 1.0).abs() < 1e-6 && fitted.shift == Vec2::ZERO);
        set_ui_scale_settings(true, 1.0, 1.0);
    }
}
