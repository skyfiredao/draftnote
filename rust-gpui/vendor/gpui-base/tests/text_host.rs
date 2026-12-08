#[cfg(feature = "gpui-fast")]
use gpui_fast as gpui;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use gpui::{Context, IntoElement, ParentElement as _, Render, TestAppContext, Window, div};
use gpui_base::{
    TextViewStyle,
    text::editor_host::{BlockNode, FlowPosition, LinkMark, RenderContext, parse_markdown},
};

struct ExternalText {
    blocks: Vec<(u64, BlockNode)>,
    context: RenderContext,
}

impl Render for ExternalText {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let blocks: Vec<_> = self.blocks.iter().map(|(_, block)| block).collect();
        div().children(self.blocks.iter().enumerate().map(|(ix, (id, block))| {
            block.render_with_id(
                ("external-block", *id),
                FlowPosition::at(&blocks, ix, ix + 1 == blocks.len()),
                &self.context,
                window,
                cx,
            )
        }))
    }
}

/// Compile and render as an outside consumer: no private node/context access.
#[gpui::test]
fn external_host_uses_local_rendering_services(cx: &mut TestAppContext) {
    let highlights = Arc::new(AtomicUsize::new(0));
    let images = Arc::new(AtomicUsize::new(0));
    let context = RenderContext::new(TextViewStyle::default())
        .with_code_block_highlighter({
            let highlights = highlights.clone();
            move |block| {
                assert_eq!(block.lang().as_deref(), Some("rust"));
                highlights.fetch_add(1, Ordering::SeqCst);
                Vec::new()
            }
        })
        .with_image_source({
            let images = images.clone();
            move |uri| {
                images.fetch_add(1, Ordering::SeqCst);
                uri.clone().into()
            }
        })
        .on_link_click(|_, _, _, _| {})
        .with_link_reference(
            "target",
            LinkMark {
                url: "https://example.com".into(),
                ..Default::default()
            },
        );
    cx.update(gpui_base::init);
    let blocks = parse_markdown(
        "```rust\nfn main() {}\n```\n\n![image](test://image)\n\n[reference][target]\n\n[target]: https://example.com\n",
        Default::default(),
    )
    .unwrap();
    // Allocate identity once when importing this immutable fixture, not in render.
    let blocks = blocks
        .into_iter()
        .enumerate()
        .map(|(ix, block)| (ix as u64 + 100, block))
        .collect();
    let (_, vcx) = cx.add_window_view(move |_, _| ExternalText { blocks, context });
    vcx.run_until_parked();
    vcx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(highlights.load(Ordering::SeqCst) > 0);
    assert!(images.load(Ordering::SeqCst) > 0);
}

#[cfg(feature = "test-support")]
mod markdown_images {
    use super::*;
    use gpui::{Image, ImageFormat, ImageSource, StyleRefinement, Styled as _, px};
    use gpui_base::{TextView, TextViewStyle, test_support};

    struct MarkdownImages {
        source: String,
        css_layout: bool,
    }

    impl Render for MarkdownImages {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            test_support::begin_frame(window);
            let style = if self.css_layout {
                TextViewStyle::default()
                    .with_css_block_style(|_| StyleRefinement::default())
                    .with_css_block_width(px(600.))
            } else {
                TextViewStyle::default()
            };
            div().w(px(600.)).child(
                TextView::markdown("images", self.source.clone())
                    .style(style)
                    .scrollable(false),
            )
        }
    }

    #[gpui::test]
    fn failed_markdown_images_show_original_path(cx: &mut TestAppContext) {
        cx.update(gpui_base::init);
        for path in [
            "missing-image.png",
            "images/不存在.png",
            "https://example.invalid/missing.png",
            "data:image/png;base64,bm90IGFuIGltYWdl",
        ] {
            for (source, css_layout) in [
                (format!("![alternative text]({path})"), false),
                (format!("![alternative text]({path})"), true),
                (format!("Before ![alternative text]({path}) after"), false),
                (format!("Before ![alternative text]({path}) after"), true),
                (
                    format!("Before <img src=\"{path}\" width=\"8\" height=\"8\"> after"),
                    true,
                ),
                (format!("# ![alternative text]({path})"), true),
                (format!("> ![alternative text]({path})"), true),
                (format!("- ![alternative text]({path})"), true),
                (
                    format!("| Image |\n| --- |\n| ![alternative text]({path}) |"),
                    true,
                ),
            ] {
                let inline = source.starts_with("Before");
                let (_, vcx) = cx.add_window_view(|_, _| MarkdownImages { source, css_layout });
                vcx.run_until_parked();
                vcx.update(|window, cx| window.draw(cx).clear(cx));
                let texts = vcx.update(|window, _| test_support::texts(window));
                assert!(
                    texts
                        .iter()
                        .any(|text| text.visible() && text.text() == path),
                    "failed image must display its original path {path:?}, painted: {texts:?}",
                );
                if inline {
                    assert!(texts.iter().any(|text| text.text().contains("Before")));
                    assert!(texts.iter().any(|text| text.text().contains("after")));
                    if path.starts_with("https:") {
                        let fallback = texts.iter().find(|text| text.text() == path).unwrap();
                        assert!(
                            fallback.bounds().size.width > px(100.),
                            "the path must not be squeezed into an inline image icon: {fallback:?}",
                        );
                    }
                }
            }
        }
    }

    #[gpui::test]
    fn valid_markdown_images_still_load_without_path_fallback(cx: &mut TestAppContext) {
        const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\"><rect width=\"24\" height=\"24\" fill=\"red\"/></svg>";
        const URL: &str = "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%20width%3D%2224%22%20height%3D%2224%22%3E%3Crect%20width%3D%2224%22%20height%3D%2224%22%20fill%3D%22red%22%2F%3E%3C%2Fsvg%3E";
        cx.update(gpui_base::init);
        for (source, css_layout) in [
            (format!("![dot]({URL})"), false),
            (format!("![dot]({URL})"), true),
            (format!("Before ![dot]({URL}) after"), false),
            (format!("Before ![dot]({URL}) after"), true),
        ] {
            let (_, vcx) = cx.add_window_view(|_, _| MarkdownImages { source, css_layout });
            vcx.run_until_parked();
            vcx.update(|window, cx| window.draw(cx).clear(cx));
            let image = Arc::new(Image::from_bytes(ImageFormat::Svg, SVG.as_bytes().to_vec()));
            assert!(vcx.update(|_, cx| ImageSource::Image(image).is_asset_cached(cx)));
            let texts = vcx.update(|window, _| test_support::texts(window));
            assert!(texts.iter().all(|text| text.text() != URL), "{texts:?}");
        }
    }
}
