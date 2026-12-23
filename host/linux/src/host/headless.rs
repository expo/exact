//! Render a standalone Contract to whole pixels without a display (LLP 1231 D2).
//!
//! Enable `headless` on the `exact-linux` dependency from `host/linux`. Pin the
//! repository revision when reproducible output matters. Use [Session::render]
//! for a still. For video, the caller chooses the frame rate and encodes the
//! pixels. A frame number is an argument to an ordinary Contract action.
//!
//! ```
//! use exact_linux::headless::Session;
//!
//! let source = r#"component App
//!   state currentFrame = 0
//!   action seek(n: number)
//!     currentFrame = n
//!   view
//!     text `${currentFrame}`
//! "#;
//! let mut movie = Session::compile(source, (64, 32))?;
//! for n in 0..2 {
//!     let frame = movie.render_frame("seek", n)?;
//!     assert_eq!(frame.tree()?[0].name, n.to_string());
//!     assert_eq!(frame.pixels.len(), 64 * 32);
//! }
//! # Ok::<(), String>(())
//! ```
//!
//! Use boxes, ASCII text in the built-in bitmap font and images with explicit
//! sizes. Supply decoded images with [Session::set_image]. The CPU painter
//! rounds edges to whole pixels, scales the font in whole steps and applies
//! opacity to each paint. The session runs without a clock or external services.
//! Each side of a frame or image takes 1 to 16,384 pixels, up to 16,777,216
//! pixels in total.

use super::Host;
use crate::font;
pub use crate::Picture;
use exact_core_plan::BindingKey;
pub use exact_painted::Accessible;
use exact_plan::{Plan, Value};
pub use exact_scene::Role;
use exact_schema::{NodeType, PropId, StyleId};

/// A compiled Contract with its own app state and pictures.
pub struct Session {
    host: Host,
    spare: Vec<u32>,
    validation: Result<(), String>,
}

/// Pixels and scene stay together until the next mutable session call.
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub revision: u64,
    /// Opaque `0xFFRRGGBB` words in rows from the top left, with no padding.
    pub pixels: &'a [u32],
    scene: &'a exact_scene::Snapshot,
}

impl Frame<'_> {
    /// Build this revision's accessibility tree only when requested.
    pub fn tree(&self) -> Result<Vec<Accessible>, String> {
        exact_painted::read_accessibility(self.scene)
    }
}

fn area((width, height): (u32, u32)) -> Result<usize, String> {
    if !(1..=16384).contains(&width)
        || !(1..=16384).contains(&height)
        || width * height > 16_777_216
    {
        return Err("use 1 to 16384 pixels per side and at most 16777216 pixels in total".into());
    }
    Ok((width * height) as usize)
}

fn admit(plan: &Plan) -> Result<(), String> {
    for node in plan.nodes.iter() {
        let kind = NodeType::from_wire(node.node_type).ok_or("unknown headless node")?;
        if !matches!(kind, NodeType::View | NodeType::Text | NodeType::Image) {
            return Err(format!(
                "headless cannot draw {}. Use boxes, text or a supplied image",
                kind.name()
            ));
        }
    }
    for binding in plan.bindings.iter() {
        use StyleId::*;
        let Some(style) = binding.style_id() else {
            use PropId::*;
            let prop = PropId::from_wire(binding.id).ok_or("unknown headless property")?;
            if !matches!(
                prop,
                Text | ImageSource
                    | Id
                    | TestId
                    | AccessibilityLabel
                    | AccessibilityRole
                    | AccessibilityHeadingLevel
                    | AccessibilityElementsHidden
                    | SemanticTag
            ) {
                return Err(format!("remove {} from the headless template", prop.name()));
            }
            continue;
        };
        match style {
            BorderStyleTop | BorderStyleRight | BorderStyleBottom | BorderStyleLeft => {
                if !matches!(binding.direct_text(plan), Some("solid" | "none")) {
                    return Err("use a literal solid border or none in a headless template".into());
                }
            }
            BackgroundColor
            | Opacity
            | ZIndex
            | ObjectFit
            | BorderColorTop
            | BorderColorRight
            | BorderColorBottom
            | BorderColorLeft
            | BorderRadiusTopLeft
            | BorderRadiusTopRight
            | BorderRadiusBottomLeft
            | BorderRadiusBottomRight
            | FontSize
            | TextColor
            | TextAlign
            | WhiteSpace
            | OverflowWrap => {}
            _ if style.affects_layout() && !style.affects_text() => {}
            _ => {
                return Err(format!(
                    "remove {} from the headless template",
                    style.name().replace('_', "-")
                ))
            }
        }
    }
    if !plan.sources.is_empty()
        || !plan.keyframes.is_empty()
        || !exact_core_plan::never_wakes(plan)
        || exact_core_plan::any_command(plan, |_, _| true)
    {
        return Err("use local state and a numeric frame action in place of timers, animations, commands and external data".into());
    }
    Ok(())
}

impl Session {
    /// Compile one source string and open it at the given width and height in pixels.
    pub fn compile(source: &str, size: (u32, u32)) -> Result<Self, String> {
        area(size)?;
        let plan = contract::compile(source).map_err(|error| error.to_string())?;
        admit(&plan)?;
        Ok(Self {
            host: Host::boot(plan, "/", (), (), size)?,
            spare: Vec::new(),
            validation: Ok(()),
        })
    }

    /// Supply an image by its Contract source. Pixels are straight `0xRRGGBBAA` words.
    pub fn set_image(&mut self, source: &str, picture: Picture) -> Result<(), String> {
        if picture.pixels.len() != area((picture.width, picture.height))? {
            return Err(format!("supply width × height pixels for {source:?}"));
        }
        self.host.given.insert(source.to_owned(), picture);
        self.host.stale = true;
        Ok(())
    }

    /// Invoke a declared root action with the frame number, then render the result.
    /// State persists across calls. To seek in any order, assign the number directly.
    /// If an image is missing, supply it and call [Self::render] to avoid replaying the action.
    pub fn render_frame(&mut self, action: &str, index: u32) -> Result<Frame<'_>, String> {
        self.host
            .engine
            .act_by_name(action, &[Value::Number(index.into())])
            .map_err(|error| format!("{error}. Use a root action like {action}(n: number)"))?;
        self.host.settle()?;
        self.render()
    }

    fn validate_frame(&self) -> Result<(), String> {
        let sources = self
            .host
            .companion
            .nodes
            .values()
            .filter_map(|m| m.image_source.as_deref());
        if let Some(source) = sources.filter(|s| !self.host.given.contains_key(*s)).min() {
            return Err(format!(
                "supply {source:?} with set_image and retry render()"
            ));
        }
        let text = self.host.snapshot().rows::<exact_scene::Text>();
        for (_, line) in text.values() {
            if let Some(c) = line.chars().find(|&c| {
                !matches!(c, '\n' | '\r' | '\t')
                    && font::FIRST + font::glyph_index(c) as u32 != c as u32
            }) {
                return Err(format!(
                    "no bitmap glyph for {c:?}. Use ASCII text or supply an image"
                ));
            }
        }
        Ok(())
    }

    /// Render a still from the current state, reusing unchanged pixels.
    pub fn render(&mut self) -> Result<Frame<'_>, String> {
        if self.host.stale() {
            // Acknowledging the opening frame can release the first action's revision.
            // Only the requested revision needs its assets and glyphs.
            while self.host.stale() {
                let staged = self
                    .host
                    .stage_in(std::mem::take(&mut self.spare), |_, _, _| false);
                self.spare = self.host.present_recycling(staged)?;
            }
            self.validation = self.validate_frame();
        }
        self.validation.clone()?;
        let scene = self.host.snapshot();
        let frame = &self.host.presented().unwrap().frame;
        Ok(Frame {
            width: frame.width,
            height: frame.height,
            pixels: &frame.pixels,
            revision: scene.header.revision,
            scene,
        })
    }
}
