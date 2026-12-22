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
    Forja(ModelConfig),
}

impl Chat {
    pub fn new(preset: Preset, config: ModelConfig) -> Self {
        if preset == Preset::Forja {
            Self::Forja(config)
        } else {
            Self::Http(Http::new(config))
        }
    }
}

impl Harness for Chat {
    async fn reply(&self, prompt: Prompt) -> Result<Reply, HarnessError> {
        match self {
            Self::Http(http) => http.reply(prompt).await,
            #[cfg(windows)]
            Self::Forja(config) => {
                use tokio::net::windows::named_pipe::ClientOptions;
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
                let body = gromi_agent::openai_body(config, &prompt).to_string();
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
            Self::Forja(_config) => Err(HarnessError::Network(instructions())),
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
