use std::collections::HashMap;
use std::time::Duration;

pub fn diagram_sources(source: &str) -> Result<Vec<String>, String> {
    fn visit(node: &markdown::mdast::Node, result: &mut Vec<String>) {
        if let markdown::mdast::Node::Code(code) = node {
            if code.lang.as_deref() == Some("mermaid") {
                result.push(code.value.clone());
            }
        }
        if let Some(children) = node.children() {
            for child in children {
                visit(child, result);
            }
        }
    }
    let node =
        markdown::to_mdast(source, &markdown::ParseOptions::gfm()).map_err(|e| e.to_string())?;
    let mut result = Vec::new();
    visit(&node, &mut result);
    Ok(result)
}

#[derive(Clone)]
pub struct Document {
    pub source: String,
    pub diagrams: HashMap<String, Result<String, String>>,
}

static RENDER_GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

pub async fn render_document_serialized(
    body: &str,
    filetype: &str,
    dark: bool,
    control: merman::OperationControl,
) -> Result<Document, String> {
    let _permit = RENDER_GATE
        .acquire()
        .await
        .map_err(|error| error.to_string())?;
    render_document(body, filetype, dark, control)
}

pub fn render_document(
    body: &str,
    filetype: &str,
    dark: bool,
    control: merman::OperationControl,
) -> Result<Document, String> {
    if body.len() > 16 * 1024 * 1024 {
        return Err("Document exceeds the 16 MiB preview limit".into());
    }
    let source = if filetype == "sh" || filetype == "json" {
        let fence = "`".repeat(
            body.split(|c| c != '`')
                .map(str::len)
                .max()
                .unwrap_or(0)
                .max(2)
                + 1,
        );
        format!(
            "{fence}{}\n{body}\n{fence}",
            if filetype == "sh" { "bash" } else { "json" }
        )
    } else {
        body.to_string()
    };
    let mut document = Document {
        source,
        diagrams: HashMap::new(),
    };
    let mut bytes = 0;
    for diagram in diagram_sources(&document.source)? {
        if document.diagrams.contains_key(&diagram) {
            continue;
        }
        let mut svg = if bytes >= 64 * 1024 * 1024 {
            Err("Diagram preview cache limit reached".into())
        } else {
            render_with_control(&diagram, dark, control.clone())
        };
        if let Ok(value) = &svg {
            if value.len() > 64 * 1024 * 1024 - bytes {
                svg = Err("Diagram preview cache limit reached".into());
            } else {
                bytes += value.len();
            }
        }
        document.diagrams.insert(diagram, svg);
    }
    Ok(document)
}

pub fn render_mermaid(source: &str, dark: bool) -> Result<String, String> {
    render_with_control(
        source,
        dark,
        merman::OperationControl::new().with_deadline(Duration::from_secs(5)),
    )
}

fn render_with_control(
    source: &str,
    dark: bool,
    control: merman::OperationControl,
) -> Result<String, String> {
    if source.len() > 1024 * 1024 {
        return Err("Diagram exceeds the 1 MiB preview limit".into());
    }
    let parser = merman::SemanticParser::new().with_site_config(
        merman::model::config::MermaidConfig::from_value(serde_json::json!({
            "theme":if dark{"dark"}else{"default"},"layout":"elk","look":"classic",
            "fontFamily":"-apple-system, BlinkMacSystemFont, \"Segoe UI\", Roboto, \"Helvetica Neue\", Arial, sans-serif"
        })),
    );
    let renderer = merman::Renderer::new().with_semantic_parser(parser);
    let request = merman::SvgRequest {
        pipeline: Some(merman::svg::SvgPipeline::resvg_safe()),
        ..Default::default()
    };
    let output = renderer
        .render(merman::RenderRequest::svg(source, control, request))
        .map_err(|e| e.to_string())?;
    match output {
        merman::RenderOutput::Svg(Some(svg)) => {
            if svg.svg().len() > 16 * 1024 * 1024 {
                return Err("Rendered diagram exceeds the 16 MiB preview limit".into());
            }
            Ok(svg.svg().to_string())
        }
        _ => Err("No Mermaid diagram was found".into()),
    }
}
