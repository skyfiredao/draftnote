#[derive(Clone, Copy)]
pub enum Panel {
    Navigation,
    List,
}

pub struct PanelLayout {
    pub navigation: f32,
    pub list: f32,
    pub visible: bool,
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            navigation: 200.,
            list: 300.,
            visible: true,
        }
    }
}

impl PanelLayout {
    pub fn toolbar_width(&self, viewport_width: f32) -> f32 {
        (viewport_width
            - self.list
            - 4.
            - if self.visible {
                self.navigation + 4.
            } else {
                0.
            })
        .max(0.)
    }

    pub fn preview_content_width(&self, viewport_width: f32) -> f32 {
        (viewport_width
            - self.list
            - 4.
            - if self.visible {
                self.navigation + 4.
            } else {
                0.
            }
            - 12.
            - 64.)
            .max(1.)
    }

    pub fn resize(&mut self, panel: Panel, start: f32, delta: f32) {
        match panel {
            Panel::Navigation => self.navigation = (start + delta).clamp(140., 320.),
            Panel::List => self.list = (start + delta).clamp(200., 480.),
        }
    }
}
