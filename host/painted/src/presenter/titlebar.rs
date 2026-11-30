use super::*;
use exact_kernel::{AppRegion, StyleId};

impl<D: DataSource> Presenter<D> {
    /// Whether the loaded plan provides app-region styling for an overlay.
    pub fn uses_window_drag_regions(&self) -> bool {
        self.host.runner().plan().bindings.iter().any(|binding| {
            binding.kind == exact_plan::BindingKind::Style
                && binding.id == StyleId::AppRegion as u16
        })
    }

    /// Painted hit areas in front-to-back order. The closest authored app
    /// region on the hit's ancestor path decides whether it moves the window.
    pub fn title_bar_regions(&self) -> Vec<(PaintedBox, bool)> {
        let kernel = self.host.kernel();
        let Some(area) = kernel.env().titlebar_area else {
            return Vec::new();
        };
        if self.top_open() || self.menu.is_some() || self.sheet_open() {
            return Vec::new();
        }
        self.boxes
            .iter()
            .rev()
            .filter(|b| b.visible && b.pointer_hit)
            .filter(|b| {
                let (x, y, w, h) = b.hit_rect();
                x < area.x + area.width
                    && x + w > area.x
                    && y < area.y + area.height
                    && y + h > area.y
            })
            .map(PaintedBox::for_hit)
            .map(|b| {
                let mut view = Some(b.id);
                while let Some(node) = view.and_then(|id| kernel.node(id)) {
                    if node.style.mask.has(StyleId::AppRegion) {
                        return (b, node.style.app_region == AppRegion::Drag);
                    }
                    view = node.parent;
                }
                (b, false)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_kernel::Rect;

    #[test]
    fn a_control_inside_the_title_bar_keeps_its_mouse_input() {
        let plan = crate::test_plan(
            r#"component App
  state picked = false
  action choose
    picked = true
  view
    column width=240 height=80
      row width="env(titlebar-area-width, 0px)" height="env(titlebar-area-height, 0px)" margin-top="env(titlebar-area-y, 0px)" app-region="drag"
        box width=70 height=32 app-region="no-drag"
          button "Choose" press=choose width=70 height=32
"#,
        );
        let (mut presenter, error) = Presenter::boot_with_fixture_fonts(
            &plan,
            (),
            (240., 80.),
            1.,
            PathBuf::new(),
            PainterChoice::Cpu,
        )
        .unwrap();
        assert!(error.is_none(), "{error:?}");
        assert!(presenter.uses_window_drag_regions());

        let kernel = presenter.host_mut().runner_mut().kernel_mut();
        let env = kernel
            .env()
            .with_titlebar_area(Some(Rect::new(0., 4., 150., 32.)));
        kernel.set_env(env).unwrap();
        assert_eq!(presenter.resize(240., 80.), None);
        presenter.frame();

        let regions = presenter.title_bar_regions();
        let at = |x, y| {
            regions
                .iter()
                .find(|(b, _)| b.contains(x, y))
                .map(|(_, drag)| *drag)
        };
        assert_eq!(at(10., 20.), Some(false));
        assert_eq!(at(100., 20.), Some(true));
        assert_ne!(at(160., 20.), Some(true));
        assert_ne!(at(100., 2.), Some(true));
    }
}
