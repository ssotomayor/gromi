use std::{collections::VecDeque, sync::Arc, time::Duration};

use bytes::Bytes;
use gromi_rt::clock::Instant;
use parking_lot::Mutex;

use super::{MAX_CIPHER_BYTES, blossom, upload, upload_error};

#[derive(Debug)]
pub(super) enum AttemptError {
    Http(u16),
    Other(String),
}

impl From<String> for AttemptError {
    fn from(reason: String) -> Self {
        Self::Other(reason)
    }
}

impl AttemptError {
    pub(super) fn message(self) -> String {
        match self {
            Self::Http(code) => upload_error(code),
            Self::Other(reason) => reason,
        }
    }
}

const RECHECK: Duration = Duration::from_secs(3600);
const COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Accepted,
    Unsupported,
    Failed,
}

struct Observation {
    server: String,
    outcome: Outcome,
    at: Instant,
}

#[derive(Clone, Default)]
pub(super) struct History(Arc<Mutex<VecDeque<Observation>>>);

pub(super) struct Servers {
    candidates: Vec<String>,
    history: History,
}

fn canonical(server: &str) -> String {
    url::Url::parse(server)
        .map(|url| url.to_string())
        .unwrap_or_else(|_| server.to_owned())
        .trim_end_matches('/')
        .to_owned()
}

impl History {
    pub(super) fn plan(&self, preferred: &str, backups: &[String]) -> Servers {
        let preferred = canonical(preferred);
        // A custom provider must not silently opt the sender into public presets.
        let public = blossom::PRESETS.contains(&preferred.as_str());
        let mut candidates = vec![preferred];
        for server in backups
            .iter()
            .take(8)
            .map(String::as_str)
            .chain(blossom::PRESETS.into_iter().filter(|_| public))
        {
            let server = canonical(server);
            if !candidates.contains(&server) {
                candidates.push(server);
            }
        }
        Servers {
            candidates,
            history: self.clone(),
        }
    }

    fn record(&self, server: &str, outcome: Outcome, at: Instant) {
        let mut recent = self.0.lock();
        recent.retain(|item| item.server != server);
        recent.push_front(Observation {
            server: server.to_owned(),
            outcome,
            at,
        });
        recent.truncate(16);
    }

    pub(super) fn retry(&self, server: &str) {
        let server = canonical(server);
        self.0.lock().retain(|item| item.server != server);
    }
}

impl Servers {
    fn order(&self, now: Instant) -> Vec<&str> {
        let recent = self.history.0.lock();
        let mut ranked = Vec::new();
        for (index, server) in self.candidates.iter().enumerate() {
            let known = recent
                .iter()
                .find(|item| item.server == *server)
                .and_then(|item| {
                    let ttl = if item.outcome == Outcome::Failed {
                        COOLDOWN
                    } else {
                        RECHECK
                    };
                    (now.saturating_duration_since(item.at) < ttl).then_some(item.outcome)
                });
            let rank = match known {
                Some(Outcome::Unsupported) => continue,
                Some(Outcome::Failed) => 3,
                _ if index == 0 => 0,
                Some(Outcome::Accepted) => 1,
                None => 2,
            };
            ranked.push((rank, server.as_str()));
        }
        ranked.sort_by_key(|&(rank, _)| rank);
        ranked.into_iter().map(|(_, server)| server).collect()
    }

    pub(super) async fn upload(
        &self,
        secret: &secp256k1::SecretKey,
        bytes: Vec<u8>,
        hash: &str,
    ) -> Result<String, String> {
        self.send(bytes, hash, |server, body| async move {
            upload(&server, secret, body, hash).await
        })
        .await
    }

    pub(super) async fn send<F: Future<Output = Result<String, AttemptError>>>(
        &self,
        bytes: Vec<u8>,
        hash: &str,
        mut attempt: impl FnMut(String, Bytes) -> F,
    ) -> Result<String, String> {
        if bytes.len() > MAX_CIPHER_BYTES || blossom::sha256_hex(&bytes) != hash {
            return Err("Invalid encrypted upload.".into());
        }
        let encrypted = Bytes::from(bytes);
        let mut failure = None;
        for server in self.order(Instant::now()) {
            match attempt(server.to_owned(), encrypted.clone()).await {
                Ok(url) => {
                    self.history
                        .record(server, Outcome::Accepted, Instant::now());
                    return Ok(url);
                }
                Err(AttemptError::Http(415)) => {
                    self.history
                        .record(server, Outcome::Unsupported, Instant::now());
                }
                Err(error) => {
                    // A size limit on one attachment says nothing about the next one.
                    if !matches!(error, AttemptError::Http(413)) {
                        self.history.record(server, Outcome::Failed, Instant::now());
                    }
                    failure = Some(error.message());
                }
            }
        }
        Err(failure.unwrap_or_else(|| upload_error(415)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_fallback_is_automatic_but_custom_servers_stay_private() {
        let history = History::default();
        let now = Instant::now();
        let [a, b, d, c, e] = blossom::PRESETS;
        assert_eq!(history.plan(c, &[]).order(now), [c, a, b, d, e]);
        let saved = vec![
            "https://BACKUP.example:443/".into(),
            "https://backup.example".into(),
        ];
        assert_eq!(
            history.plan(c, &saved).order(now),
            [c, "https://backup.example", a, b, d, e]
        );
        assert_eq!(
            history.plan("https://private.example/", &saved).order(now),
            ["https://private.example", "https://backup.example"]
        );
    }

    #[test]
    fn prefer_confirmed_backups_and_recheck_after_cooldown() {
        let history = History::default();
        let [a, b, d, c, e] = blossom::PRESETS;
        let plan = history.plan(c, &[]);
        let now = Instant::now();
        history.record(b, Outcome::Accepted, now);
        history.record(c, Outcome::Failed, now);
        assert_eq!(plan.order(now), [b, a, d, e, c]);
        assert_eq!(plan.order(now + COOLDOWN), [c, b, a, d, e]);
        history.record(c, Outcome::Unsupported, now);
        assert_eq!(plan.order(now), [b, a, d, e]);
        assert_eq!(plan.order(now + RECHECK), [c, a, b, d, e]);
    }

    #[tokio::test]
    async fn only_415_excludes_a_server_and_manual_retry_rechecks_it() {
        let history = History::default();
        let [a, b, _, c, _] = blossom::PRESETS;
        let plan = history.plan(c, &[]);
        let bytes = vec![1; 48];
        let hash = blossom::sha256_hex(&bytes);
        let result = plan
            .send(bytes.clone(), &hash, |server, _| async move {
                if server == c {
                    Err(AttemptError::Http(413))
                } else if server == a {
                    Err(AttemptError::Http(503))
                } else {
                    Err(AttemptError::Http(415))
                }
            })
            .await;
        assert_eq!(result, Err(upload_error(503)));
        assert_eq!(plan.order(Instant::now()), [c, a]);
        let result = plan
            .send(bytes.clone(), &hash, |_, _| async {
                Err(AttemptError::Http(415))
            })
            .await;
        assert_eq!(result, Err(upload_error(415)));
        assert!(plan.order(Instant::now()).is_empty());
        history.retry(b);
        assert_eq!(plan.order(Instant::now()), [b]);
        let invalid = plan
            .send(bytes, "wrong", |_, _| async {
                panic!("invalid bytes reached a server")
            })
            .await;
        assert_eq!(invalid, Err("Invalid encrypted upload.".into()));
    }
}
