use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{AvailableSpace, Edges, Size, TextStyle, point, quad, size};

use super::*;
use crate::LengthExt as _;

pub(super) struct CssDocument {
    blocks: Vec<BlockNode>,
    context: NodeContext,
}

impl CssDocument {
    pub(super) fn new(blocks: Vec<BlockNode>, context: NodeContext) -> Self {
        Self { blocks, context }
    }
}

pub(super) struct Layout {
    nodes: Vec<Placed>,
    size: Size<Pixels>,
}

type NativeSizes = HashMap<(String, u32), Size<Pixels>>;

fn has_native_block(block: &BlockNode, context: &NodeContext) -> bool {
    match block {
        BlockNode::Paragraph(p) | BlockNode::Heading { children: p, .. } => {
            p.children.iter().any(|child| child.image.is_some())
        }
        BlockNode::Definition { .. }
        | BlockNode::Break { .. }
        | BlockNode::Unknown => false,
        BlockNode::Root { children, .. }
        | BlockNode::Blockquote { children, .. }
        | BlockNode::List { children, .. }
        | BlockNode::ListItem { children, .. } => children
            .iter()
            .any(|block| has_native_block(block, context)),
        BlockNode::CodeBlock(_) => !css_code_enabled(context),
        _ => true,
    }
}

struct Placed {
    origin: Point<Pixels>,
    size: Size<Pixels>,
    style: gpui::TextStyle,
    content: Content,
}

enum Content {
    Text(Paragraph, Option<TextLeafKey>, Pixels),
    Children(Vec<Placed>),
    Quote(Vec<Placed>, Bounds<Pixels>, Hsla),
    Marker(String),
    Disc(Option<u64>),
    Task(bool, Option<u64>),
    Native(BlockNode),
    Code(CodeBlock, usize, Pixels),
    Frame(Vec<Placed>, Option<u64>, StyleRefinement),
}

fn css_code_enabled(context: &NodeContext) -> bool {
    context.style.code_block_content_style().is_some()
        && !context.style.code_block_language_label()
        && context.code_block_actions.is_none()
}

fn code_flow(code: &CodeBlock, index: usize, context: &NodeContext) -> InlineFlow {
    let text = code.line_box_code();
    let key = code.span.map(|span| TextLeafKey::block(span.start));
    let mut content = StyleRefinement::default().p(px(0.)).border(px(0.));
    if let Some(style) = context.style.code_block_content_style() {
        content.refine(style);
    }
    let base = InlineHighlight {
        style: HighlightStyle {
            color: content.text.color,
            font_weight: content.text.font_weight,
            font_style: content.text.font_style,
            underline: content.text.underline,
            strikethrough: content.text.strikethrough,
            ..Default::default()
        },
        font_family: content.text.font_family.clone(),
        font_size_scale: Some(1.),
        code_style: Some(content),
    };
    let syntax = if context.style.code_block_highlighting() {
        context
            .code_block_highlighter
            .as_ref()
            .map(|highlighter| code.highlighted_styles(highlighter))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let language = code.lang();
    let highlights = combine_highlights(
        [(0..text.len(), base)],
        syntax.into_iter().filter_map(|(range, mut style)| {
            let end = range.end.min(text.len());
            if let Some(token) = text.get(range.start..end) {
                context
                    .style
                    .refine_code_highlight(language.as_deref(), token, &mut style);
            }
            (range.start < end).then(|| (range.start..end, InlineHighlight::from(style)))
        }),
    );
    let len = text.len();
    InlineFlow::new(
        block_element_id("css-code", code.span, index),
        vec![InlineFlowItem::Text {
            state: code.state.clone(),
            text,
            links: Vec::new(),
            highlights: fade_highlights(highlights, context.stream_fades(key)),
            backgrounds: context.range_backgrounds(key).to_vec(),
            reveal: context.reveal_at(key, 0, len),
        }],
        context.link_click_handler.clone(),
    )
    .fractional_line_height(true)
    .editor_key(code.state.lock().ok().and_then(|state| state.editor_key))
}

fn length(value: Option<gpui::Length>, body: Pixels, rem: Pixels) -> Pixels {
    value
        .and_then(|value| value.to_pixels(body.into(), rem))
        .unwrap_or(px(0.))
}

fn padding(value: Option<DefiniteLength>, body: Pixels, rem: Pixels) -> Pixels {
    value
        .map(|value| value.to_pixels(body.into(), rem))
        .unwrap_or(px(0.))
}

fn paragraph_flow(
    p: &Paragraph,
    key: Option<TextLeafKey>,
    context: &NodeContext,
    cx: &mut App,
) -> InlineFlow {
    InlineFlow::new(
        leaf_element_id(key),
        p.inline_flow_items(
            key,
            context.stream_fades(key),
            context.range_backgrounds(key),
            context,
            cx,
        ),
        context.link_click_handler.clone(),
    )
    .fractional_line_height(true)
    .link_hover_underline(context.style.link_hover_underline())
    .editor_key(p.leaf_key())
}

fn first_leaf_key(blocks: &[BlockNode]) -> Option<u64> {
    blocks.iter().find_map(|block| match block {
        BlockNode::Paragraph(p) | BlockNode::Heading { children: p, .. } => p.leaf_key(),
        BlockNode::Root { children, .. }
        | BlockNode::Blockquote { children, .. }
        | BlockNode::List { children, .. }
        | BlockNode::ListItem { children, .. } => first_leaf_key(children),
        _ => None,
    })
}

fn layout(
    blocks: &[BlockNode],
    width: Pixels,
    inherited: &TextStyle,
    context: &NodeContext,
    first_flush: bool,
    tight: bool,
    window: &mut Window,
    cx: &mut App,
    native_sizes: &mut NativeSizes,
    measure_native: bool,
    first_line_inset: Pixels,
) -> Layout {
    let body = body_font_size(context, window);
    let rem = window.rem_size();
    let mut y = px(0.);
    let mut previous = px(0.);
    let mut nodes = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        if matches!(
            block,
            BlockNode::Definition { .. } | BlockNode::Break { .. } | BlockNode::Unknown
        ) {
            continue;
        }
        let mut refinement = block
            .css_kind()
            .and_then(|kind| context.style.css_block_style(kind))
            .unwrap_or_default();
        let code_frame = matches!(block, BlockNode::CodeBlock(_)) && css_code_enabled(context);
        if code_frame {
            refinement.refine(context.style.code_block());
        }
        let mut style = inherited.clone();
        style.refine(&refinement.text);
        let top = if tight || (nodes.is_empty() && first_flush) {
            px(0.)
        } else {
            length(refinement.margin.top, body, rem)
        };
        y += top.max(px(0.)).max(previous.max(px(0.))) + top.min(px(0.)).min(previous.min(px(0.)));
        let inset = Edges {
            top: padding(refinement.padding.top, body, rem),
            bottom: padding(refinement.padding.bottom, body, rem),
            left: padding(refinement.padding.left, body, rem)
                + refinement
                    .border_widths
                    .left
                    .map(|v| v.to_pixels(rem))
                    .unwrap_or(px(0.)),
            right: padding(refinement.padding.right, body, rem),
        };
        let inner_width = (width - inset.left - inset.right).max(px(1.));
        // Asset measurement needs the rendered view, which deferred layout does not retain.
        let image_size_key = match block {
            BlockNode::Paragraph(p) | BlockNode::Heading { children: p, .. }
                if p.children.iter().any(|child| child.image.is_some()) =>
            {
                Some((
                    format!("{}:{style:?}", block.to_markdown()),
                    inner_width.as_f32().to_bits(),
                ))
            }
            _ => None,
        };
        let (content, content_size) = match block {
            BlockNode::CodeBlock(code) if code_frame => {
                let measured = code_flow(code, index, context).measure_fractional(
                    inner_width,
                    &style,
                    window,
                    cx,
                );
                (
                    Content::Code(code.clone(), index, measured.width),
                    size(inner_width, measured.height),
                )
            }
            BlockNode::Paragraph(p) => {
                let key = p.span.map(|span| TextLeafKey::block(span.start));
                let inset = if index == 0 { first_line_inset } else { px(0.) };
                let measured = if let Some(key) = &image_size_key
                    && !measure_native
                {
                    native_sizes.get(key).copied().unwrap_or_default()
                } else {
                    paragraph_flow(p, key, context, cx)
                        .first_line_inset(inset)
                        .measure_fractional(inner_width, &style, window, cx)
                };
                (
                    Content::Text(p.clone(), key, inset),
                    size(inner_width, measured.height),
                )
            }
            BlockNode::Heading {
                children: p, span, ..
            } => {
                let key = span.map(|span| TextLeafKey::block(span.start));
                let measured = if let Some(key) = &image_size_key
                    && !measure_native
                {
                    native_sizes.get(key).copied().unwrap_or_default()
                } else {
                    paragraph_flow(p, key, context, cx).measure_fractional(
                        inner_width,
                        &style,
                        window,
                        cx,
                    )
                };
                (Content::Text(p.clone(), key, px(0.)), measured)
            }
            BlockNode::Root { children, .. } | BlockNode::Blockquote { children, .. } => {
                let child = layout(
                    children,
                    inner_width,
                    &style,
                    context,
                    false,
                    false,
                    window,
                    cx,
                    native_sizes,
                    measure_native,
                    if index == 0 { first_line_inset } else { px(0.) },
                );
                let content = if matches!(block, BlockNode::Blockquote { .. }) {
                    Content::Quote(
                        child.nodes,
                        Bounds::new(
                            point(-inset.left, -inset.top),
                            size(
                                refinement
                                    .border_widths
                                    .left
                                    .map(|v| v.to_pixels(rem))
                                    .unwrap_or(px(0.)),
                                inset.top + child.size.height + inset.bottom,
                            ),
                        ),
                        refinement.border_color.unwrap_or(context.style.border()),
                    )
                } else {
                    Content::Children(child.nodes)
                };
                (content, child.size)
            }
            BlockNode::List {
                children,
                ordered,
                start,
                ..
            } => {
                let indent = inset.left;
                let mut items = Vec::new();
                let mut height = px(0.);
                for (ix, item) in children.iter().enumerate() {
                    let BlockNode::ListItem {
                        children,
                        spread,
                        checked,
                        ..
                    } = item
                    else {
                        continue;
                    };
                    let task_prefix = if checked.is_some() {
                        let text_size = style.font_size.to_pixels(rem);
                        let space = window.text_system().shape_line(
                            " ".into(),
                            text_size,
                            &[gpui::TextRun {
                                len: 1,
                                font: style.font(),
                                color: style.color,
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }],
                            None,
                        );
                        px(16.) + space.width
                    } else {
                        px(0.)
                    };
                    let child = layout(
                        children,
                        inner_width,
                        &style,
                        context,
                        true,
                        !*spread,
                        window,
                        cx,
                        native_sizes,
                        measure_native,
                        task_prefix,
                    );
                    items.push(Placed {
                        origin: point(px(0.), height),
                        size: child.size,
                        style: style.clone(),
                        content: Content::Children(child.nodes),
                    });
                    items.push(Placed {
                        origin: point(-indent, height),
                        size: size(indent, child.size.height),
                        style: style.clone(),
                        content: if !*ordered {
                            Content::Disc(first_leaf_key(children))
                        } else {
                            Content::Marker(
                                list_item_prefix(ix, *start, *ordered, 0)
                                    .trim_end()
                                    .to_string(),
                            )
                        },
                    });
                    if let Some(checked) = checked {
                        items.push(Placed {
                            origin: point(px(0.), height),
                            size: size(px(16.), child.size.height),
                            style: style.clone(),
                            content: Content::Task(*checked, first_leaf_key(children)),
                        });
                    }
                    height += child.size.height;
                }
                (Content::Children(items), size(inner_width, height))
            }
            _ => {
                let key = (
                    format!("{}:{style:?}", block.to_markdown()),
                    inner_width.as_f32().to_bits(),
                );
                let measured = if measure_native {
                    let mut element = window.with_text_style(
                        Some(style.subtract(&Default::default())),
                        |window| {
                            block.render_block_content(
                                NodeRenderOptions {
                                    is_first: true,
                                    is_last: true,
                                    ..Default::default()
                                },
                                context,
                                window,
                                cx,
                            )
                        },
                    );
                    let measured = element.layout_as_root(
                        size(
                            AvailableSpace::Definite(inner_width),
                            AvailableSpace::MaxContent,
                        ),
                        window,
                        cx,
                    );
                    native_sizes.insert(key, measured);
                    measured
                } else {
                    native_sizes.get(&key).copied().unwrap_or_default()
                };
                (Content::Native(block.clone()), measured)
            }
        };
        if measure_native
            && let Some(key) = image_size_key
        {
            native_sizes.insert(key, content_size);
        }
        let node_size = size(width, inset.top + content_size.height + inset.bottom);
        let inner = Placed {
            origin: point(inset.left, inset.top),
            size: content_size,
            style: style.clone(),
            content,
        };
        let children = vec![inner];
        let content = if let BlockNode::CodeBlock(code) = block
            && code_frame
        {
            Content::Frame(
                children,
                code.state.lock().ok().and_then(|state| state.editor_key),
                refinement.clone(),
            )
        } else {
            Content::Children(children)
        };
        nodes.push(Placed {
            origin: point(px(0.), y),
            size: node_size,
            style,
            content,
        });
        y += node_size.height;
        previous = if tight {
            px(0.)
        } else {
            length(refinement.margin.bottom, body, rem)
        };
    }
    Layout {
        nodes,
        size: size(width, y + previous),
    }
}

impl IntoElement for CssDocument {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for CssDocument {
    type RequestLayoutState = (Rc<RefCell<Option<Layout>>>, Rc<RefCell<NativeSizes>>);
    type PrepaintState = (Vec<AnyElement>, Vec<(Bounds<Pixels>, Hsla, Pixels)>);
    fn id(&self) -> Option<ElementId> {
        Some("css-block-flow".into())
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let native_sizes = if self.context.style.css_block_width().is_some() {
            Rc::new(RefCell::new(NativeSizes::default()))
        } else {
            window.with_optional_element_state(id, |state, _| {
                let state: Rc<RefCell<NativeSizes>> = state.flatten().unwrap_or_default();
                (state.clone(), Some(state))
            })
        };
        let current = Rc::new(RefCell::new(None));
        let output = current.clone();
        let blocks = self.blocks.clone();
        let context = self.context.clone();
        let style = window.text_style();
        if native_sizes.borrow().is_empty()
            && blocks.iter().any(|block| has_native_block(block, &context))
        {
            layout(
                &blocks,
                self.context
                    .style
                    .css_block_width()
                    .unwrap_or(window.viewport_size().width),
                &style,
                &context,
                true,
                false,
                window,
                cx,
                &mut native_sizes.borrow_mut(),
                true,
                px(0.),
            );
        }
        let sizes = native_sizes.clone();
        let id = window.request_measured_layout(
            Default::default(),
            move |known, available, window, cx| {
                let width = known
                    .width
                    .or(match available.width {
                        AvailableSpace::Definite(width) => Some(width),
                        _ => None,
                    })
                    .unwrap_or(window.viewport_size().width);
                let value = layout(
                    &blocks,
                    width,
                    &style,
                    &context,
                    true,
                    false,
                    window,
                    cx,
                    &mut sizes.borrow_mut(),
                    false,
                    px(0.),
                );
                let size = value.size;
                *output.borrow_mut() = Some(value);
                size
            },
        );
        (id, (current, native_sizes))
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        current: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let mut result = (Vec::new(), Vec::new());
        if let Some(previous) = current.0.borrow().as_ref() {
            if (!self
                .blocks
                .iter()
                .any(|block| has_native_block(block, &self.context))
                || self.context.style.css_block_width() == Some(bounds.size.width))
                && previous.size.width == bounds.size.width
            {
                prepaint_nodes(
                    &previous.nodes,
                    bounds.origin,
                    &self.context,
                    &mut result,
                    window,
                    cx,
                );
                return result;
            }
            let mut native_sizes = HashMap::new();
            let value = layout(
                &self.blocks,
                bounds.size.width,
                &window.text_style(),
                &self.context,
                true,
                false,
                window,
                cx,
                &mut native_sizes,
                true,
                px(0.),
            );
            *current.1.borrow_mut() = native_sizes;
            if (value.size.height - previous.size.height).as_f32().abs() > 0.001 {
                window.refresh();
            }
            prepaint_nodes(
                &value.nodes,
                bounds.origin,
                &self.context,
                &mut result,
                window,
                cx,
            );
        }
        result
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        state: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (bounds, color, radius) in &state.1 {
            window.paint_quad(quad(
                *bounds,
                *radius,
                *color,
                px(0.),
                gpui::transparent_black(),
                gpui::BorderStyle::Solid,
            ));
        }
        for element in &mut state.0 {
            element.paint(window, cx);
        }
    }
}

fn prepaint_nodes(
    nodes: &[Placed],
    origin: Point<Pixels>,
    context: &NodeContext,
    output: &mut (Vec<AnyElement>, Vec<(Bounds<Pixels>, Hsla, Pixels)>),
    window: &mut Window,
    cx: &mut App,
) {
    for node in nodes {
        let origin = origin + node.origin;
        match &node.content {
            Content::Frame(children, key, style) => {
                let bounds = Bounds::new(origin, node.size);
                let radius = style
                    .corner_radii
                    .top_left
                    .map(|radius| radius.to_pixels(window.rem_size()))
                    .unwrap_or(px(0.));
                if let Some(color) = style
                    .background
                    .as_ref()
                    .and_then(gpui::Fill::color)
                    .and_then(|color| color.as_solid())
                {
                    output.1.push((bounds, color, radius));
                }
                if let Some(key) = key
                    && let Some(sink) = super::super::editor_seam::current()
                {
                    sink.report_box_style(*key, 0..0, bounds, style.clone());
                }
                prepaint_nodes(children, origin, context, output, window, cx);
            }
            Content::Children(children) => {
                prepaint_nodes(children, origin, context, output, window, cx)
            }
            Content::Quote(children, bounds, color) => {
                output.1.push((
                    Bounds::new(origin + bounds.origin, bounds.size),
                    *color,
                    px(0.),
                ));
                prepaint_nodes(children, origin, context, output, window, cx);
            }
            Content::Disc(key) => {
                let mut style = node.style.clone();
                style.refine(&context.style.list_style().text);
                let font_size = style.font_size.to_pixels(window.rem_size());
                let font = window.text_system().resolve_font(&style.font());
                let ascent = window.text_system().ascent(font, font_size);
                let descent = window.text_system().descent(font, font_size).abs();
                let rounded_ascent = ascent.as_f32().round();
                let rounded_descent = descent.as_f32().round();
                let offset = (rounded_ascent * 2. / 3.).floor();
                let diameter = px(((offset + 1.) / 2.).floor().max(1.));
                let line_height = style
                    .line_height
                    .to_pixels(style.font_size, window.rem_size());
                let leading =
                    ((line_height.as_f32() - rounded_ascent - rounded_descent) / 2.).ceil();
                let top = px(leading + (3. * (rounded_ascent - offset) / 2.).floor());
                let bounds = Bounds::new(
                    origin + point(node.size.width - px(offset + 7.), top),
                    size(diameter, diameter),
                );
                let radius = diameter / 2.;
                output.1.push((bounds, style.color, radius));
                if let Some(key) = key
                    && let Some(sink) = super::super::editor_seam::current()
                {
                    sink.report_box_style(
                        *key,
                        0..0,
                        bounds,
                        StyleRefinement::default().bg(style.color).rounded(radius),
                    );
                }
            }
            _ => window.with_text_style(Some(node.style.subtract(&Default::default())), |window| {
                let mut element = match &node.content {
                    Content::Code(code, index, intrinsic_width) => {
                        let flow = code_flow(code, *index, context).logical_origin(origin);
                        if matches!(
                            context.style.code_block().overflow.x,
                            Some(Overflow::Scroll)
                        ) {
                            let scroll = window
                                .use_keyed_state(
                                    block_element_id("css-code-scroll", code.span, *index),
                                    cx,
                                    |_, _| ScrollHandle::default(),
                                )
                                .read(cx)
                                .clone();
                            div()
                                .id(block_element_id("css-code-viewport", code.span, *index))
                                .w(node.size.width)
                                .h(node.size.height)
                                .overflow_x_scroll()
                                .track_scroll(&scroll)
                                .child(div().w(*intrinsic_width).child(flow.logical_scroll(scroll)))
                                .into_any_element()
                        } else {
                            flow.into_any_element()
                        }
                    }
                    Content::Text(p, key, inset) => paragraph_flow(p, *key, context, cx)
                        .first_line_inset(*inset)
                        .logical_origin(origin)
                        .into_any_element(),
                    Content::Marker(marker) => div()
                        .w(node.size.width - body_font_size(context, window) * 0.3)
                        .text_right()
                        .refine_style(context.style.list_style())
                        .child(marker.clone())
                        .into_any_element(),
                    Content::Task(checked, key) => {
                        let line_height = node
                            .style
                            .line_height
                            .to_pixels(node.style.font_size, window.rem_size());
                        let box_bounds = Bounds::new(
                            origin + point(px(2.), (line_height - px(12.)) / 2. + px(1.5)),
                            size(px(12.), px(12.)),
                        );
                        if let Some(key) = key
                            && let Some(sink) = super::super::editor_seam::current()
                        {
                            sink.report_box_style(
                                *key,
                                0..0,
                                box_bounds,
                                StyleRefinement::default().bg(gpui::rgb(0xf3f3f3)),
                            );
                        }
                        let checked = *checked;
                        gpui::canvas(
                            |_, _, _| {},
                            move |_, _, window, _| {
                                window.paint_quad(
                                    gpui::fill(box_bounds, gpui::rgb(0xf3f3f3))
                                        .corner_radii(px(if checked { 6. } else { 3. })),
                                );
                                if checked {
                                    let mut path = gpui::PathBuilder::stroke(px(1.5));
                                    path.move_to(box_bounds.origin + point(px(3.), px(6.5)));
                                    path.line_to(box_bounds.origin + point(px(5.2), px(8.7)));
                                    path.line_to(box_bounds.origin + point(px(8.8), px(3.6)));
                                    match path.build() {
                                        Ok(path) => window.paint_path(path, gpui::rgb(0x858585)),
                                        Err(error) => eprintln!("Task checkbox: {error}"),
                                    }
                                }
                            },
                        )
                        .w(node.size.width)
                        .h(line_height)
                        .into_any_element()
                    }
                    Content::Native(block) => block.render_block_content(
                        NodeRenderOptions {
                            is_first: true,
                            is_last: true,
                            ..Default::default()
                        },
                        context,
                        window,
                        cx,
                    ),
                    _ => return,
                };
                element.prepaint_as_root(
                    origin,
                    size(
                        AvailableSpace::Definite(node.size.width),
                        AvailableSpace::MaxContent,
                    ),
                    window,
                    cx,
                );
                output.0.push(element);
            }),
        }
    }
}
