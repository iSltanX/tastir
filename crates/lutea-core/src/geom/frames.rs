//! Frame transforms: composing `Frame.transform` into the root frame (ADR-0006, charter §5.1).
//!
//! `Frame.transform` maps a frame's coordinates to its parent's: `x' = a·x + c·y + e`,
//! `y' = b·x + d·y + f` (the coefficient order of [`kurbo::Affine`]). The transform of a frame to
//! the root is therefore `T_n ∘ … ∘ T_1`, where `T_1` is the frame's own transform and `T_n` the
//! transform of the root's child. The root frame's own transform is the identity by definition and
//! is not read.

use std::collections::BTreeMap;

use kurbo::Affine;

use crate::common::{Direction, FrameId, Rect};
use crate::scene::{Frame, Scene};

/// Why a frame could not be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// No frame has this id.
    UnknownFrame(FrameId),
    /// The `parent` links lead around in a circle (the frame leads into the cycle).
    Cycle(FrameId),
    /// The frame has no parent but is not the scene's root frame.
    Detached(FrameId),
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FrameError::UnknownFrame(id) => write!(f, "no frame `{id}`"),
            FrameError::Cycle(id) => write!(f, "frame `{id}` leads into a parent cycle"),
            FrameError::Detached(id) => {
                write!(f, "frame `{id}` has no parent and is not the root frame")
            }
        }
    }
}

impl std::error::Error for FrameError {}

/// The frames of a scene, indexed by id.
#[derive(Debug, Clone)]
pub struct FrameTree<'a> {
    root: &'a FrameId,
    by_id: BTreeMap<&'a FrameId, &'a Frame>,
}

impl<'a> FrameTree<'a> {
    /// Index the frames of `scene`.
    pub fn new(scene: &'a Scene) -> Self {
        Self {
            root: &scene.root_frame,
            by_id: scene.frames.iter().map(|f| (&f.id, f)).collect(),
        }
    }

    /// The frame with this id.
    pub fn frame(&self, id: &FrameId) -> Result<&'a Frame, FrameError> {
        self.by_id
            .get(id)
            .copied()
            .ok_or_else(|| FrameError::UnknownFrame(id.clone()))
    }

    /// The root frame.
    pub fn root(&self) -> Result<&'a Frame, FrameError> {
        self.frame(self.root)
    }

    /// The transform from `frame` to the root frame (the identity for the root itself).
    pub fn to_root(&self, frame: &FrameId) -> Result<Affine, FrameError> {
        let mut total = Affine::IDENTITY;
        let mut current = self.frame(frame)?;
        let mut steps = 0usize;
        while &current.id != self.root {
            // x_root = … ∘ T_parent ∘ T_current: the next (outer) transform applies last.
            total = affine_of(current) * total;
            let parent = current
                .parent
                .as_ref()
                .ok_or_else(|| FrameError::Detached(current.id.clone()))?;
            current = self.frame(parent)?;
            steps += 1;
            if steps > self.by_id.len() {
                return Err(FrameError::Cycle(frame.clone()));
            }
        }
        Ok(total)
    }

    /// The inline base direction of the content laid out directly in `frame`: its own
    /// `direction`, else the nearest ancestor's. `None` only when no frame up the chain declares
    /// one (an invalid scene: the root frame must).
    pub fn direction_of(&self, frame: &FrameId) -> Result<Option<Direction>, FrameError> {
        let mut current = self.frame(frame)?;
        for _ in 0..=self.by_id.len() {
            if let Some(d) = current.direction {
                return Ok(Some(d));
            }
            match &current.parent {
                Some(p) => current = self.frame(p)?,
                None => return Ok(None),
            }
        }
        Err(FrameError::Cycle(frame.clone()))
    }
}

/// The affine map of a frame to its parent.
pub fn affine_of(frame: &Frame) -> Affine {
    Affine::new(frame.transform)
}

/// True when the map sends axis-aligned rectangles to axis-aligned rectangles: no rotation or
/// skew, only scale, flips, translation and quarter-turns.
pub fn is_axis_aligned(t: &Affine) -> bool {
    let [a, b, c, d, _, _] = t.as_coeffs();
    let tiny = |small: f64, big: f64| small.abs() <= 1e-12 * big.abs();
    let upright = tiny(b, a) && tiny(b, d) && tiny(c, a) && tiny(c, d);
    let quarter_turned = tiny(a, b) && tiny(a, c) && tiny(d, b) && tiny(d, c);
    upright || quarter_turned
}

/// The smallest axis-aligned rectangle containing the image of `r`. It *is* the image exactly
/// when [`is_axis_aligned`]; under a rotation it over-covers, so callers that need exactness use
/// [`exact_rect`].
pub fn bounding_rect(t: &Affine, r: &Rect) -> Rect {
    let corners = [
        *t * kurbo::Point::new(r.x0, r.y0),
        *t * kurbo::Point::new(r.x1, r.y0),
        *t * kurbo::Point::new(r.x0, r.y1),
        *t * kurbo::Point::new(r.x1, r.y1),
    ];
    let mut out = Rect {
        x0: f64::INFINITY,
        y0: f64::INFINITY,
        x1: f64::NEG_INFINITY,
        y1: f64::NEG_INFINITY,
    };
    for p in corners {
        out.x0 = out.x0.min(p.x);
        out.y0 = out.y0.min(p.y);
        out.x1 = out.x1.max(p.x);
        out.y1 = out.y1.max(p.y);
    }
    out
}

/// The image of `r` when the map keeps rectangles rectangles, `None` under rotation or skew.
pub fn exact_rect(t: &Affine, r: &Rect) -> Option<Rect> {
    is_axis_aligned(t).then(|| bounding_rect(t, r))
}

/// Map a rectangle given in `frame` to the root frame. `None` when the composed transform
/// rotates or skews (the image of a box is then not a box).
pub fn rect_to_root(
    tree: &FrameTree<'_>,
    frame: &FrameId,
    r: &Rect,
) -> Result<Option<Rect>, FrameError> {
    Ok(exact_rect(&tree.to_root(frame)?, r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::Unit;
    use crate::scene::{AdapterInfo, Media, SceneFormat, SourceDocument, YAxis};

    fn frame(id: &str, parent: Option<&str>, t: [f64; 6]) -> Frame {
        Frame {
            id: id.into(),
            parent: parent.map(FrameId::from),
            unit: Unit::CssPx,
            y_axis: YAxis::Down,
            direction: parent.is_none().then_some(Direction::Ltr),
            transform: t,
            device_pixel_ratio: None,
            extent: None,
        }
    }

    fn scene(frames: Vec<Frame>) -> Scene {
        Scene {
            format: SceneFormat::V0_2,
            source: SourceDocument {
                media: Media::Html,
                uri: None,
                sha256: None,
            },
            adapter: AdapterInfo {
                name: "t".into(),
                version: "0".into(),
                engine: None,
                platform: None,
            },
            root_frame: "root".into(),
            frames,
            fonts: vec![],
            elements: vec![],
        }
    }

    const ID: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

    #[test]
    fn composes_child_then_parent() {
        // child: scale by 2; mid: translate by (10, 20); root: identity.
        let s = scene(vec![
            frame("root", None, ID),
            frame("mid", Some("root"), [1.0, 0.0, 0.0, 1.0, 10.0, 20.0]),
            frame("child", Some("mid"), [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]),
        ]);
        let tree = FrameTree::new(&s);
        let t = tree.to_root(&"child".into()).unwrap();
        // The point (1, 1) of the child: scaled to (2, 2), then translated to (12, 22).
        let p = t * kurbo::Point::new(1.0, 1.0);
        assert_eq!((p.x, p.y), (12.0, 22.0));
        assert_eq!(tree.to_root(&"root".into()).unwrap(), Affine::IDENTITY);
    }

    #[test]
    fn a_y_flip_frame_maps_a_y_up_box_into_a_y_down_root() {
        // A PDF page, y up and 100 high; in the root (y down) y' = 100 - y.
        let s = scene(vec![
            frame("root", None, ID),
            frame("pdf", Some("root"), [1.0, 0.0, 0.0, -1.0, 0.0, 100.0]),
        ]);
        let tree = FrameTree::new(&s);
        let r = rect_to_root(
            &tree,
            &"pdf".into(),
            &Rect {
                x0: 10.0,
                y0: 20.0,
                x1: 30.0,
                y1: 40.0,
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            r,
            Rect {
                x0: 10.0,
                y0: 60.0,
                x1: 30.0,
                y1: 80.0
            }
        );
    }

    #[test]
    fn a_quarter_turn_is_exact_and_a_diagonal_rotation_is_refused() {
        let quarter = Affine::new([0.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
        assert!(is_axis_aligned(&quarter));
        let diagonal = Affine::rotate(0.5);
        assert!(!is_axis_aligned(&diagonal));
        let r = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 4.0,
            y1: 2.0,
        };
        assert!(exact_rect(&diagonal, &r).is_none());
        // The bounding rectangle is still available, and over-covers.
        let b = bounding_rect(&diagonal, &r);
        assert!(b.width() * b.height() > 8.0);
    }

    #[test]
    fn broken_trees_are_errors_not_panics() {
        let s = scene(vec![
            frame("root", None, ID),
            frame("a", Some("b"), ID),
            frame("b", Some("a"), ID),
            frame("lost", None, ID),
            frame("orphan", Some("nowhere"), ID),
        ]);
        let tree = FrameTree::new(&s);
        assert!(matches!(
            tree.to_root(&"a".into()),
            Err(FrameError::Cycle(_))
        ));
        assert!(matches!(
            tree.to_root(&"lost".into()),
            Err(FrameError::Detached(_))
        ));
        assert!(matches!(
            tree.to_root(&"orphan".into()),
            Err(FrameError::UnknownFrame(_))
        ));
        assert!(matches!(
            tree.to_root(&"zzz".into()),
            Err(FrameError::UnknownFrame(_))
        ));
    }

    #[test]
    fn direction_is_inherited_from_the_nearest_ancestor() {
        let mut inner = frame("inner", Some("root"), ID);
        inner.direction = Some(Direction::Rtl);
        let s = scene(vec![
            frame("root", None, ID),
            inner,
            frame("leaf", Some("inner"), ID),
        ]);
        let tree = FrameTree::new(&s);
        assert_eq!(
            tree.direction_of(&"leaf".into()).unwrap(),
            Some(Direction::Rtl)
        );
        assert_eq!(
            tree.direction_of(&"root".into()).unwrap(),
            Some(Direction::Ltr)
        );
    }
}
