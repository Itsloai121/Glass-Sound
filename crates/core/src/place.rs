//! Where the bubble and its window go on the page.

use crate::clamp;

/// The bubble's width and height.
pub const BUBBLE: f64 = 56.0;
/// Its distance from the edges of the page.
const GAP: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Where the user left the bubble: a side, and how far down (0 to 1), so it fits any screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub side: Side,
    pub y: f64,
}

impl Default for Spot {
    fn default() -> Self {
        Spot { side: Side::Right, y: 0.72 }
    }
}

impl Spot {
    /// The top left corner of the bubble.
    pub fn corner(self, view: View) -> (f64, f64) {
        let x = match self.side {
            Side::Right => view.w - BUBBLE - GAP,
            Side::Left => GAP,
        };
        (x, clamp(self.y * (view.h - BUBBLE), GAP, view.h - BUBBLE - GAP))
    }

    /// The spot for a bubble that was let go at `x`, `y`: it goes to the nearest side.
    pub fn nearest(x: f64, y: f64, view: View) -> Spot {
        let side = if x + BUBBLE / 2.0 > view.w / 2.0 { Side::Right } else { Side::Left };
        Spot { side, y: clamp(y / (view.h - BUBBLE).max(1.0), 0.0, 1.0) }
    }
}

/// Keeps a bubble that is being dragged on the page.
pub fn hold_inside(x: f64, y: f64, view: View) -> (f64, f64) {
    (clamp(x, 4.0, view.w - BUBBLE - 4.0), clamp(y, 4.0, view.h - BUBBLE - 4.0))
}

/// The window, and the point in it that it grows out of (the middle of the bubble).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub left: f64,
    pub top: f64,
    pub w: f64,
    pub h: f64,
    pub origin: (f64, f64),
}

/// Puts the window beside the bubble, or in the middle when the page is narrow.
pub fn window(view: View, side: Side, (bx, by): (f64, f64)) -> Window {
    let w = (view.w - 48.0).min(392.0);
    let h = (view.h - 56.0).min(660.0);
    let left = if view.w < w + BUBBLE + 80.0 {
        (view.w - w) / 2.0
    } else if side == Side::Right {
        bx - w - 20.0
    } else {
        bx + BUBBLE + 20.0
    };
    let left = clamp(left, 24.0, view.w - w - 24.0);
    let top = clamp(by + BUBBLE / 2.0 - h / 2.0, 28.0, view.h - h - 28.0);
    Window { left, top, w, h, origin: (bx + BUBBLE / 2.0 - left, by + BUBBLE / 2.0 - top) }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PC: View = View { w: 1400.0, h: 900.0 };

    #[test]
    fn the_bubble_sits_at_its_side_and_never_leaves_the_page() {
        assert_eq!(Spot { side: Side::Right, y: 0.5 }.corner(PC), (1328.0, 422.0));
        assert_eq!(Spot { side: Side::Left, y: 0.0 }.corner(PC), (16.0, 16.0));
        assert_eq!(Spot { side: Side::Left, y: 1.0 }.corner(PC), (16.0, 828.0));
    }

    #[test]
    fn letting_go_picks_the_nearest_side_and_comes_back_to_the_same_height() {
        let spot = Spot::nearest(200.0, 422.0, PC);
        assert_eq!(spot, Spot { side: Side::Left, y: 0.5 });
        assert_eq!(spot.corner(PC).1, 422.0);
        assert_eq!(Spot::nearest(1000.0, 5000.0, PC), Spot { side: Side::Right, y: 1.0 });
        assert_eq!(hold_inside(-50.0, 5000.0, PC), (4.0, 840.0));
    }

    #[test]
    fn the_window_opens_beside_the_bubble() {
        let right = window(PC, Side::Right, (1328.0, 422.0));
        assert_eq!((right.left, right.top, right.w, right.h), (916.0, 120.0, 392.0, 660.0));
        assert_eq!(right.origin, (440.0, 330.0));
        assert_eq!(window(PC, Side::Left, (16.0, 16.0)).left, 92.0);
    }

    #[test]
    fn a_small_page_gets_a_small_window_in_the_middle() {
        let w = window(View { w: 360.0, h: 500.0 }, Side::Right, (288.0, 300.0));
        assert_eq!((w.left, w.top, w.w, w.h), (24.0, 28.0, 312.0, 444.0));
    }
}
