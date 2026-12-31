//! What transforms and motion change of a frame: which boxes are turned, scaled or moved, and what each
//! node shows in place of what the scene says.
#[cfg(feature = "scales")]
use super::uniform::Other;
use super::uniform::{Look, Pose};
use crate::Host;
use display::{paint::Effect, Calls};
use std::collections::{HashMap, HashSet};

/// The page of a box is drawn upright, with so many of its pixels for a CSS pixel, and moved by so many CSS
/// pixels first.
pub(crate) type Upright = (f32, [f32; 2]);

#[derive(Default)]
pub(crate) struct Turned {
    /// How each box goes from its place in the scene to the one in the page around it, in CSS pixels.
    pub poses: HashMap<u32, Pose>,
    pub upright: HashMap<u32, Upright>,
    /// In the order of the nodes.
    pub played: Vec<Look>,
}

/// Where a frame takes them from.
pub(crate) struct Changes<'a> {
    /// What transforms and motion change of a node, unless the page has none.
    #[cfg_attr(not(feature = "scales"), allow(dead_code))]
    pub effect: Option<&'a dyn Fn(u32) -> Effect>,
    /// Whether nothing plays.
    #[cfg(feature = "motion")]
    pub rests: bool,
}

#[cfg(not(feature = "scales"))]
impl Changes<'_> {
    pub fn find<C: Calls>(
        &self,
        _: &Host<C>,
        _: impl Fn(u32, Option<f32>) -> f32,
        _: &Turned,
        _: f32,
        _: &HashSet<u32>,
    ) -> Turned {
        Turned::default()
    }
}

#[cfg(feature = "scales")]
impl Changes<'_> {
    /// `opacity` gives what the page has as a node's own when nothing plays, and what it has when that is
    /// played. `before` is what the last frame had. A CSS pixel has `scale` of the display's. Each of
    /// `layers` is the top of a page.
    pub fn find<C: Calls>(
        &self,
        host: &Host<C>,
        opacity: impl Fn(u32, Option<f32>) -> f32,
        before: &Turned,
        scale: f32,
        layers: &HashSet<u32>,
    ) -> Turned {
        let Some(effect) = self.effect else {
            return Turned::default();
        };
        #[cfg(feature = "motion")]
        let still = self.rests;
        #[cfg(not(feature = "motion"))]
        let still = true;
        let scene = host.snapshot();
        let (mut poses, mut played) = (HashMap::new(), vec![]);
        for item in (0..scene.node_count()).filter_map(|place| scene.item_at(place)) {
            let node = item.node.node;
            let change = effect(node);
            if let Some(colour) = change.background {
                played.push(Look::played(node, Other::Background([colour; 2])));
            }
            let rest = opacity(node, None);
            #[cfg(feature = "motion")]
            let shown = change.opacity.map_or(rest, |own| opacity(node, Some(own)));
            #[cfg(not(feature = "motion"))]
            let shown = rest;
            if shown != rest {
                played.push(Look::played(node, Other::Opacity(shown)));
            }
            let pose = match (change.pose, [change.dx, change.dy]) {
                (Some(pose), _) => {
                    let (x, y, ..) = scene.window_frame(node).unwrap_or_default();
                    let [x, y] = [x, y].map(f64::from);
                    let to = Pose(pose.matrix()).after(Pose::moved([-x, -y]));
                    Some(Pose::moved([x, y]).after(to))
                }
                // The top of a page is faded as a picture of it.
                (None, [0, 0]) => {
                    let fades = shown < 1. && layers.contains(&node);
                    fades.then(|| Pose::moved([0.; 2]))
                }
                (None, by) => Some(Pose::moved(by.map(f64::from))),
            };
            poses.extend(pose.map(|pose| (node, pose)));
        }
        played.sort_by_key(|look| look.node);
        let mut upright = HashMap::new();
        for node in poses.keys() {
            let around = std::iter::successors(Some(*node), |node| {
                scene.parent(*node).filter(|_| !layers.contains(node))
            });
            let around: Vec<_> = around.filter(|node| poses.contains_key(node)).collect();
            let mut last = (scale, [0.; 2]);
            for node in around.iter().rev() {
                let pose = poses[node];
                let rests = still || before.poses.get(node) == Some(&pose);
                last = *upright
                    .entry(*node)
                    .or_insert_with(|| stand(pose, last, rests));
            }
        }
        Turned {
            poses,
            upright,
            played,
        }
    }
}

/// How to draw a box upright in a page that is drawn so itself. At rest the pixels of a box that is not turned
/// are those of the page around it.
#[cfg(feature = "scales")]
fn stand(pose: Pose, (around, by): Upright, rests: bool) -> Upright {
    let scale = around * pose.density(rests) as f32;
    let Pose([a, b, c, d, e, f]) = pose;
    if !rests || [b, c] != [0.; 2] || a != d || a <= 0. {
        return (scale, [0.; 2]);
    }
    let to = [e + f64::from(by[0]), f + f64::from(by[1])];
    let part = to.map(|to| (to * f64::from(around)).rem_euclid(1.) / f64::from(scale));
    (scale, part.map(|part| part as f32))
}

#[cfg(all(test, feature = "scales"))]
mod tests {
    use super::*;

    #[test]
    fn a_box_that_rests_is_drawn_for_the_pixels_that_show_it() {
        // Half of a box, a third of a pixel to the right, on a display with 1.5 pixels for one of CSS.
        let pose = Pose([0.5, 0., 0., 0.5, 10. / 3., 8.]);
        let (scale, by) = stand(pose, (1.5, [0.; 2]), true);
        assert_eq!(scale, 0.75);
        let back = Pose::moved(by.map(|by| -f64::from(by))).after(Pose::scaled(1. / 0.75));
        let shown = Pose::scaled(1.5).after(pose.after(back));
        assert_eq!(shown.shift(), Some([5, 12]));
        // One that grows is drawn again only at each power of two, and one that is turned is not aligned.
        assert_eq!(stand(pose, (1.5, [0.; 2]), false), (0.75, [0.; 2]));
        let turned = Pose([0., 1., -1., 0., 0.5, 0.]);
        assert_eq!(stand(turned, (1., [0.; 2]), true), (2., [0.; 2]));
    }
}
