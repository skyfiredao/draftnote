use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, StyleRefinement, Window,
};

pub(super) struct TextFrame {
    content: AnyElement,
    key: Option<u64>,
    style: StyleRefinement,
}

impl TextFrame {
    pub(super) fn new(content: AnyElement, key: Option<u64>, style: StyleRefinement) -> Self {
        Self {
            content,
            key,
            style,
        }
    }
}

impl IntoElement for TextFrame {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for TextFrame {
    type RequestLayoutState = ();
    type PrepaintState = ();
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
        (self.content.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.prepaint(window, cx);
        if let Some(key) = self.key
            && let Some(sink) = super::editor_seam::current()
        {
            sink.report_box_style(key, 0..0, bounds, self.style.clone());
        }
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.paint(window, cx);
    }
}
