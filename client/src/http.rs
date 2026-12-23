//! Where reqwest in a page differs from the native one: it is `fetch`, whose body
//! is a stream and has no `chunk()` (#731).

pub(crate) struct Body(Inner);

#[cfg(not(target_family = "wasm"))]
type Inner = reqwest::Response;
#[cfg(target_family = "wasm")]
type Inner = std::pin::Pin<Box<dyn futures_util::Stream<Item = reqwest::Result<bytes::Bytes>>>>;

impl Body {
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn of(response: reqwest::Response) -> Self {
        Self(response)
    }

    #[cfg(target_family = "wasm")]
    pub(crate) fn of(response: reqwest::Response) -> Self {
        Self(Box::pin(response.bytes_stream()))
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) async fn chunk(&mut self) -> reqwest::Result<Option<bytes::Bytes>> {
        self.0.chunk().await
    }

    #[cfg(target_family = "wasm")]
    pub(crate) async fn chunk(&mut self) -> reqwest::Result<Option<bytes::Bytes>> {
        use futures_util::StreamExt;
        self.0.next().await.transpose()
    }
}
