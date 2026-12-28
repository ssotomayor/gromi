use super::Preset;
use gromi_agent::{Harness, HarnessError, Http, ModelConfig, Prompt, Reply};

pub fn instructions() -> String {
    crate::i18n::text(
        "Start AI in Forja 50 and enable Gromi to use the active model.",
        &[],
    )
}

#[derive(Clone)]
pub enum Chat {
    Http(Http),
    Forja(ModelConfig, bool),
}

impl Chat {
    pub fn new(preset: Preset, config: ModelConfig) -> Self {
        Self::with_images(preset, config, false)
    }

    pub fn with_images(preset: Preset, config: ModelConfig, images: bool) -> Self {
        if preset == Preset::Forja {
            Self::Forja(config, images)
        } else {
            Self::Http(Http::new(config))
        }
    }
}

impl Harness for Chat {
    async fn reply(&self, prompt: Prompt) -> Result<Reply, HarnessError> {
        self.request(prompt, None).await
    }

    fn accepts_images(&self) -> bool {
        cfg!(windows) && matches!(self, Self::Forja(_, true))
    }

    async fn reply_with_image(&self, prompt: Prompt, image: String) -> Result<Reply, HarnessError> {
        if !self.accepts_images() {
            return Err(HarnessError::Decode("Images require local chat".into()));
        }
        self.request(prompt, Some(image)).await
    }
}

#[cfg(windows)]
fn thumbnail(url: String) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use image::ImageDecoder;
    let (header, encoded) = url.split_once(',')?;
    let expected = match header {
        "data:image/png;base64" => image::ImageFormat::Png,
        "data:image/jpeg;base64" => image::ImageFormat::Jpeg,
        "data:image/webp;base64" => image::ImageFormat::WebP,
        "data:image/gif;base64" => image::ImageFormat::Gif,
        _ => return None,
    };
    const MAX: usize = gromi_image_policy::MAX_INPUT_BYTES;
    if encoded.len() > MAX.div_ceil(3) * 4 {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() > MAX || image::guess_format(&bytes).ok()? != expected {
        return None;
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), expected);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    if width == 0
        || height == 0
        || u64::from(width) * u64::from(height) > 16_000_000
        || decoder.total_bytes() > 64 * 1024 * 1024
    {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    let small = picture.thumbnail(640, 640).to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 87)
        .encode_image(&small)
        .ok()?;
    let result = format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg));
    (result.len() <= 800_000).then_some(result)
}

impl Chat {
    async fn request(&self, prompt: Prompt, _image: Option<String>) -> Result<Reply, HarnessError> {
        match self {
            Self::Http(http) => http.reply(prompt).await,
            #[cfg(windows)]
            Self::Forja(config, _) => {
                use tokio::net::windows::named_pipe::ClientOptions;
                let mut body = gromi_agent::openai_body(config, &prompt);
                if let Some(url) = _image {
                    static DECODERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
                    let permit = DECODERS
                        .try_acquire()
                        .map_err(|_| HarnessError::Decode("Image processing busy".into()))?;
                    let url = gromi_rt::task::spawn_blocking(move || {
                        let _permit = permit;
                        thumbnail(url)
                    })
                    .await
                    .ok()
                    .flatten()
                    .ok_or_else(|| HarnessError::Decode("Invalid image".into()))?;
                    let last = body["messages"]
                        .as_array_mut()
                        .and_then(|a| a.last_mut())
                        .filter(|m| m["role"] == "user")
                        .ok_or_else(|| HarnessError::Decode("Missing user message".into()))?;
                    last["content"] = serde_json::json!([
                        {"type":"text","text":last["content"]},
                        {"type":"image_url","image_url":{"url":url}}
                    ]);
                }
                let mut retries = 10;
                let mut pipe = loop {
                    match ClientOptions::new().open(r"\\.\pipe\Forja50.Gromi.v1") {
                        Ok(pipe) => break pipe,
                        Err(e) if e.raw_os_error() == Some(231) && retries > 0 => {
                            retries -= 1;
                            gromi_rt::time::sleep(std::time::Duration::from_millis(50)).await;
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            return Err(HarnessError::Network(instructions()));
                        }
                        Err(e) => return Err(HarnessError::Network(e.to_string())),
                    }
                };
                let body = body.to_string();
                let response = gromi_rt::time::timeout(
                    std::time::Duration::from_secs(195),
                    exchange(&mut pipe, &body),
                )
                .await
                .map_err(|e| HarnessError::Network(e.to_string()))?
                .map_err(|e| HarnessError::Network(e.to_string()))?;
                gromi_agent::parse_openai(
                    serde_json::from_slice(&response)
                        .map_err(|e| HarnessError::Decode(e.to_string()))?,
                )
            }
            #[cfg(not(windows))]
            Self::Forja(_config, _) => Err(HarnessError::Network(instructions())),
        }
    }
}

#[cfg(any(windows, test))]
async fn exchange(
    pipe: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin),
    body: &str,
) -> std::io::Result<Vec<u8>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    const LIMIT: usize = 1024 * 1024;
    if body.len() > LIMIT {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    pipe.write_u32_le(body.len() as u32).await?;
    pipe.write_all(body.as_bytes()).await?;
    let size = pipe.read_u32_le().await? as usize;
    if !(1..=LIMIT).contains(&size) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut response = vec![0; size];
    pipe.read_exact(&mut response).await?;
    pipe.write_u8(1).await?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn only_local_forja_with_permission_accepts_images() {
        let model = || ModelConfig::anthropic("fixture", gromi_agent::ApiKey::new(""));
        assert!(!Chat::new(Preset::Forja, model()).accepts_images());
        assert!(!Chat::with_images(Preset::Anthropic, model(), true).accepts_images());
        assert_eq!(
            Chat::with_images(Preset::Forja, model(), true).accepts_images(),
            cfg!(windows)
        );
    }

    #[cfg(windows)]
    #[test]
    fn only_bounded_raster_data_is_reencoded() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        for bad in [
            "https://example.org/test.jpg",
            "file:///test.png",
            "data:image/svg+xml;base64,PHN2Zy8+",
            "data:image/jpeg;base64,AAAA",
        ] {
            assert!(thumbnail(bad.into()).is_none());
        }
        let mut wide = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(8193, 1)
            .write_to(&mut wide, image::ImageFormat::Png)
            .unwrap();
        assert!(
            thumbnail(format!(
                "data:image/png;base64,{}",
                STANDARD.encode(wide.into_inner())
            ))
            .is_none()
        );
        let mut buf = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(800, 400)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let encoded = STANDARD.encode(buf.into_inner());
        assert!(thumbnail(format!("data:image/jpeg;base64,{encoded}")).is_none());
        let out = thumbnail(format!("data:image/png;base64,{encoded}")).unwrap();
        let jpeg = STANDARD
            .decode(out.strip_prefix("data:image/jpeg;base64,").unwrap())
            .unwrap();
        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (640, 320));
        assert!(out.len() <= 800_000);
    }

    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "requires Forja 50 with Gromi sharing enabled"]
    async fn forja_live_chat() {
        let mut draft = crate::agents::AgentEntry::draft();
        draft.name = "Helper".into();
        draft.preset = Preset::Forja;
        draft.model = draft.preset.default_model().into();
        draft.base_url.clear();
        for _ in 0..2 {
            let reply = crate::agent_editor::try_answer(
                None,
                "Tester".into(),
                draft.clone(),
                String::new(),
                "¡Hola! Respondé con un saludo corto.".into(),
            )
            .await
            .unwrap()
            .text;
            assert!(!reply.trim().is_empty());
        }
    }

    #[tokio::test]
    async fn frames_are_bounded_and_count_utf8_bytes() {
        let (mut a, mut b) = tokio::io::duplex(64);
        b.write_u32_le(2).await.unwrap();
        b.write_all(b"{}").await.unwrap();
        assert_eq!(exchange(&mut a, "ñ").await.unwrap(), b"{}");
        assert_eq!(b.read_u32_le().await.unwrap(), 2);
        let mut bytes = [0; 2];
        b.read_exact(&mut bytes).await.unwrap();
        assert_eq!(bytes, *"ñ".as_bytes());
        assert_eq!(b.read_u8().await.unwrap(), 1);
        b.write_u32_le(u32::MAX).await.unwrap();
        assert!(exchange(&mut a, "{}").await.is_err());
    }
}
