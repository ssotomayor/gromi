//! A failure report, sent only when the person presses Send: OTLP's JSON over HTTP, which
//! the collector in `deploy/reports/` takes as it is.

use std::time::Duration;

use serde_json::{Value, json};

use crate::nostr::failure::{Cause, Failure, host};

const DEFAULT_URL: &str = "https://reports.usegromi.xyz/v1/logs";
const TIMEOUT: Duration = Duration::from_secs(15);
const HIDDEN: &str = "[hidden]";

/// Build-time default, overridable at run time like `GROMI_PUSH_RELAY_URL`.
fn url() -> String {
    std::env::var("GROMI_REPORT_URL")
        .ok()
        .or_else(|| option_env!("GROMI_REPORT_URL").map(str::to_owned))
        .map(|url| url.trim().to_owned())
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| DEFAULT_URL.to_owned())
}

/// What the platform knows of the device and the core does not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub model: Option<String>,
    pub os_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    at: i64,
    fields: Vec<(String, String)>,
}

impl Report {
    /// Every field is named here. Nothing is copied from the log, which was never written
    /// to be shared, and a relay's own words go through `redact`.
    pub fn dm(failure: &Failure, device: &Device) -> Report {
        let mut fields = vec![
            ("code", failure.code.clone()),
            ("version", crate::version::VERSION.to_string()),
            ("os", std::env::consts::OS.to_string()),
        ];
        let known = |value: &Option<String>| value.as_deref().map(redact);
        fields.extend(known(&device.os_version).map(|v| ("os_version", v)));
        fields.extend(known(&device.model).map(|v| ("device", v)));
        if let Some(at) = chrono::DateTime::from_timestamp(failure.at, 0) {
            fields.push(("failed_at", at.to_rfc3339()));
        }
        let list = match (failure.relays.is_empty(), failure.listed) {
            (true, _) => "empty",
            (false, true) => "published",
            (false, false) => "not found",
        };
        fields.push(("relay_list", list.into()));
        fields.push(("seconds", failure.took.as_secs().to_string()));
        if let Some(ahead) = failure.clock_ahead {
            fields.push(("clock_ahead_seconds", ahead.to_string()));
        }
        let mut fields: Vec<(String, String)> = fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect();
        for (index, (relay, cause)) in failure.relays.iter().enumerate() {
            let did = match cause {
                Cause::Refused(said) => format!("refused: {}", redact(said)),
                Cause::Unreachable(why) => format!("unreachable: {}", redact(why)),
                Cause::Silent => "no answer".into(),
            };
            let relay = redact(&host(relay));
            fields.push((format!("relay_{}", index + 1), format!("{relay} {did}")));
        }
        Report {
            at: failure.at,
            fields,
        }
    }

    /// Exactly what `send` sends, one field a line.
    pub fn preview(&self) -> Vec<String> {
        self.fields
            .iter()
            .map(|(key, value)| format!("{key}: {value}"))
            .collect()
    }

    fn body(&self) -> Value {
        let attribute =
            |key: &str, value: &str| json!({"key": key, "value": {"stringValue": value}});
        let attributes: Vec<Value> = self
            .fields
            .iter()
            .map(|(key, value)| attribute(key, value))
            .collect();
        json!({"resourceLogs": [{
            "resource": {"attributes": [attribute("service.name", "gromi")]},
            "scopeLogs": [{"logRecords": [{
                // OTLP's JSON writes a 64-bit integer as a string.
                "timeUnixNano": format!("{}000000000", self.at.max(0)),
                "severityNumber": 17,
                "severityText": "ERROR",
                "body": {"stringValue": "dm not sent"},
                "attributes": attributes,
            }]}],
        }]})
    }

    pub async fn send(&self) -> Result<(), String> {
        self.send_to(&url()).await
    }

    async fn send_to(&self, url: &str) -> Result<(), String> {
        let unsent = || "Could not send the report. Try again in a while.".to_string();
        let answer = reqwest::Client::new()
            .post(url)
            .timeout(TIMEOUT)
            .json(&self.body())
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(%error, "Could not send a report");
                unsent()
            })?;
        if !answer.status().is_success() {
            tracing::warn!(status = %answer.status(), "The report was not accepted");
            return Err(unsent());
        }
        Ok(())
    }
}

/// Hides what could name a person or a machine: addresses, links, keys, paths.
fn redact(said: &str) -> String {
    said.split_whitespace()
        .map(|word| {
            // One slash is "and/or"; a path or a link has more, or starts with one.
            let path = word.matches('/').count() > 1 || word.starts_with('/');
            if path || word.contains(['@', '\\', '~']) {
                return HIDDEN.to_string();
            }
            let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '_' | '-');
            if word.split(|c| !part(c)).any(identifies) {
                HIDDEN.to_string()
            } else {
                word.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn identifies(part: &str) -> bool {
    use std::net::{IpAddr, SocketAddr};
    let bare = part.trim_matches(['.', ':', '-', '_']);
    let address = [part, bare]
        .iter()
        .any(|p| p.parse::<IpAddr>().is_ok() || p.parse::<SocketAddr>().is_ok());
    let quad = |s: &str| {
        let mut groups = s.split('.');
        s.split('.').count() == 4 && groups.all(|g| g.parse::<u8>().is_ok())
    };
    let key = bare
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|run| run.len() >= 16 && run.bytes().any(|b| b.is_ascii_digit()));
    address || key || bare.split([':', '-', '_']).any(quad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nostr::failure::Attempt;

    fn failure() -> Failure {
        Failure::new(
            Attempt::from([
                (
                    "wss://a.example/inbox?user=ana".into(),
                    Cause::Refused("invalid: created_at too late".into()),
                ),
                ("wss://b.example".into(), Cause::Silent),
                (
                    "wss://203.0.113.9:7777".into(),
                    Cause::Unreachable("refused by 203.0.113.9:7777".into()),
                ),
            ]),
            true,
            Duration::from_secs(53),
            Some(7_200),
        )
    }

    #[test]
    fn the_preview_is_every_attribute_that_is_sent() {
        let device = Device {
            model: Some("Xiaomi Redmi Note 7".into()),
            os_version: Some("10".into()),
        };
        let report = Report::dm(&failure(), &device);
        let record = report.body()["resourceLogs"][0]["scopeLogs"][0]["logRecords"][0].clone();
        let sent: Vec<String> = record["attributes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                format!(
                    "{}: {}",
                    a["key"].as_str().unwrap(),
                    a["value"]["stringValue"].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(sent, report.preview());
        for line in [
            "device: Xiaomi Redmi Note 7",
            "os_version: 10",
            "relay_list: published",
            "seconds: 53",
            "clock_ahead_seconds: 7200",
            "relay_2: a.example refused: invalid: created_at too late",
            "relay_3: b.example no answer",
        ] {
            assert!(sent.iter().any(|s| s == line), "{line} not in {sent:#?}");
        }
        let all = report.body().to_string();
        assert!(
            !all.contains("203.0.113.9") && !all.contains("ana"),
            "{all}"
        );
    }

    #[test]
    fn a_relays_words_cannot_carry_a_key_or_an_address() {
        let key = "3bf0c63fcb93463407af97a5e5ee64fa883d107ef9e558472c4eb9aaaefa459d";
        for secret in [
            key,
            "npub180cvv07tjdrrgpa0j7j7tmnyl2yr6yr7l8j4s3evf6u64th6gkwsyjh6w6",
            "198.51.100.7",
            "198.51.100.7:443",
            "2001:db8::17",
            "[2001:db8::17]:443",
            "https://ana.example/join",
            "ana@example.com",
            "/home/ana/.config",
        ] {
            for said in [
                format!("blocked: {secret} is not welcome"),
                format!("blocked: ({secret})."),
                format!("blocked: who={secret}, sorry"),
            ] {
                let shown = redact(&said);
                assert!(!shown.contains(secret), "{shown}");
                assert!(shown.starts_with("blocked: "), "{shown}");
            }
        }
    }

    #[test]
    fn ordinary_refusals_survive_whole() {
        for said in [
            "rate-limited: you are noting too much",
            "invalid: event creation date is too far off from the current time",
            "auth-required: we only accept events from registered users",
            "pow: difficulty 25.3 is less than 30",
            "IO error: Connection refused (os error 111)",
        ] {
            assert_eq!(redact(said), said);
        }
    }

    #[tokio::test]
    async fn a_report_is_posted_as_json_and_a_refusal_is_an_error() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/logs", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut seen = Vec::new();
            for status in ["200 OK", "429 Too Many Requests"] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut raw = Vec::new();
                let mut chunk = [0; 4096];
                loop {
                    let n = stream.read(&mut chunk).await.unwrap();
                    raw.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&raw);
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length = head
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length: ")?
                                .parse()
                                .ok()
                        })
                        .unwrap_or(0);
                    if body.len() >= length {
                        break;
                    }
                }
                let answer =
                    format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
                stream.write_all(answer.as_bytes()).await.unwrap();
                seen.push(String::from_utf8(raw).unwrap());
            }
            seen
        });
        let report = Report::dm(&failure(), &Device::default());
        assert_eq!(report.send_to(&url).await, Ok(()));
        assert!(report.send_to(&url).await.is_err());
        let seen = server.await.unwrap();
        let (head, body) = seen[0].split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("POST /v1/logs "));
        assert!(
            head.to_lowercase()
                .contains("content-type: application/json")
        );
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), report.body());
    }
}
