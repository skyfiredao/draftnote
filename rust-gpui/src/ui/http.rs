use std::{sync::Arc, time::Duration};

use futures::future::BoxFuture;
use gpui_http::{AsyncBody, HttpClient, Method, Request, Response};

pub(super) struct ImageHttpClient {
    runtime: tokio::runtime::Handle,
    client: reqwest::Client,
}

impl ImageHttpClient {
    pub(super) fn new(runtime: tokio::runtime::Handle) -> anyhow::Result<Arc<Self>> {
        Ok(Arc::new(Self {
            runtime,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    let url = attempt.url();
                    if !["http", "https"].contains(&url.scheme())
                        || !url.username().is_empty()
                        || url.password().is_some()
                    {
                        attempt.error("Unsupported or credential-bearing image redirect URL")
                    } else if attempt.previous().len() >= 5 {
                        attempt.error("Image redirect limit reached")
                    } else {
                        attempt.follow()
                    }
                }))
                .user_agent("draftnote")
                .build()?,
        }))
    }
}

impl HttpClient for ImageHttpClient {
    fn user_agent(&self) -> Option<&gpui_http::http::HeaderValue> {
        None
    }
    fn proxy(&self) -> Option<&url::Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let client = self.client.clone();
        let runtime = self.runtime.clone();
        Box::pin(async move {
            anyhow::ensure!(
                request.method() == Method::GET,
                "Image client only supports GET"
            );
            let url = url::Url::parse(&request.uri().to_string())?;
            anyhow::ensure!(
                ["http", "https"].contains(&url.scheme()),
                "Unsupported image URL scheme"
            );
            anyhow::ensure!(
                url.username().is_empty() && url.password().is_none(),
                "Image URL must not contain credentials"
            );
            runtime
                .spawn(async move {
                    let mut remote = client.get(url).send().await?;
                    const LIMIT: usize = 16 * 1024 * 1024;
                    anyhow::ensure!(
                        remote.content_length().is_none_or(|n| n <= LIMIT as u64),
                        "Image exceeds 16 MiB limit"
                    );
                    let mut response = Response::builder().status(remote.status());
                    if let Some(content_type) = remote.headers().get(reqwest::header::CONTENT_TYPE)
                    {
                        response = response.header("Content-Type", content_type);
                    }
                    let mut bytes = Vec::new();
                    while let Some(chunk) = remote.chunk().await? {
                        anyhow::ensure!(
                            chunk.len() <= LIMIT - bytes.len(),
                            "Image exceeds 16 MiB limit"
                        );
                        bytes.extend_from_slice(&chunk);
                    }
                    Ok::<_, anyhow::Error>(response.body(AsyncBody::from(bytes))?)
                })
                .await?
        })
    }
}
