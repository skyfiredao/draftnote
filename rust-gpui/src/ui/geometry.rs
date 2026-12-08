use gpui::{
    AnyElement, App, Bounds, Element, ElementId, FocusHandle, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Window, point,
};
use gpui_kit as gpui;

pub struct CenteredModal {
    child: AnyElement,
}

impl IntoElement for CenteredModal {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

pub fn centered_modal(child: impl IntoElement) -> CenteredModal {
    CenteredModal {
        child: child.into_any_element(),
    }
}

pub fn mermaid_baseline_gap(font_size: f32, ascent: Pixels, descent: Pixels) -> Pixels {
    let line_height = (font_size * 1.65 * 64.).floor() / 64.;
    gpui::px((((line_height - ascent.as_f32() + descent.as_f32()) / 2.) * 64.).floor() / 64.)
        .max(gpui::px(0.))
}

impl Element for CenteredModal {
    type RequestLayoutState = ();
    type PrepaintState = Option<FocusHandle>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let viewport = window.viewport_size();
        let scale = window.scale_factor();
        let align = |value: Pixels| gpui::px((value.as_f32() * scale).ceil() / scale);
        let origin = point(
            align((viewport.width - bounds.size.width) / 2.),
            align((viewport.height - bounds.size.height) / 2.),
        );
        window.with_element_offset(origin - bounds.origin, |window| {
            self.child.prepaint(window, cx)
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
