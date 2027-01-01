//! Why a DM was not sent: what its row explains, and all a report (`crate::report`) is made of.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::i18n::text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The relay answered no, with these words.
    Refused(String),
    /// No connection to it, and why.
    Unreachable(String),
    /// Connected, and it never answered.
    Silent,
}

impl Cause {
    fn weight(&self) -> u8 {
        match self {
            Cause::Refused(_) => 2,
            Cause::Unreachable(_) => 1,
            Cause::Silent => 0,
        }
    }
}

/// What each relay did with one message, by its address.
pub type Attempt = BTreeMap<String, Cause>;

/// A later try replaces an earlier one unless it says less: a relay that refused once
/// and then went quiet is explained by its refusal.
pub fn merge(known: &mut Attempt, latest: Attempt) {
    for (relay, cause) in latest {
        let keep = known
            .get(&relay)
            .is_some_and(|old| old.weight() > cause.weight());
        if !keep {
            known.insert(relay, cause);
        }
    }
}

/// Relays refuse an event dated further ahead than about this.
const CLOCK_TOLERANCE: i64 = 5 * 60;
const SAID_CHARS: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Empty when the recipient's own list names no relay we can use.
    pub relays: Attempt,
    /// The relays are the recipient's own, not our guess at them.
    pub listed: bool,
    pub took: Duration,
    pub clock_ahead: Option<i64>,
    /// Unix seconds, by this device's clock.
    pub at: i64,
    /// What the person reads out so a report can be found; says nothing about them.
    pub code: String,
}

impl Failure {
    pub fn new(relays: Attempt, listed: bool, took: Duration, clock_ahead: Option<i64>) -> Failure {
        let relays = relays
            .into_iter()
            .map(|(relay, cause)| (relay, tidy(cause)))
            .collect();
        Failure {
            relays,
            listed,
            took,
            clock_ahead,
            at: chrono::Utc::now().timestamp(),
            code: code(),
        }
    }

    pub fn log(&self) {
        tracing::warn!(
            relays = ?self.relays,
            listed = self.listed,
            took_secs = self.took.as_secs(),
            clock_ahead = ?self.clock_ahead,
            "DM not sent"
        );
    }

    pub fn summary(&self) -> String {
        if self.relays.is_empty() {
            return text(
                "This person's app lists no relay to receive messages on, so there was nowhere to send it.",
                &[],
            );
        }
        if self.listed {
            text(
                "None of the relays this person receives messages on accepted it.",
                &[],
            )
        } else {
            text(
                "We could not find the relays this person uses, so it went to yours. None accepted it.",
                &[],
            )
        }
    }

    /// Each relay's name and what it did, in the person's language.
    pub fn lines(&self) -> Vec<(String, String)> {
        self.relays
            .iter()
            .map(|(relay, cause)| {
                let said = match cause {
                    Cause::Refused(said) if said.is_empty() => {
                        text("refused it without saying why", &[])
                    }
                    Cause::Refused(said) => text("refused it: {0}", std::slice::from_ref(said)),
                    Cause::Unreachable(why) => {
                        text("could not be reached: {0}", std::slice::from_ref(why))
                    }
                    Cause::Silent => text("did not answer", &[]),
                };
                (host(relay), said)
            })
            .collect()
    }

    /// Set when this device's clock is far enough off for relays to refuse what it dates.
    pub fn clock_hint(&self) -> Option<String> {
        let off = self.clock_ahead?.unsigned_abs();
        (off >= CLOCK_TOLERANCE.unsigned_abs()).then(|| {
            text(
                "This device's clock is off by about {0} minutes. Turn on automatic date and time, then write the message again: Retry sends the one with the old date.",
                &[(off / 60).to_string()],
            )
        })
    }
}

/// A relay's words are a stranger's: one line, and short.
fn tidy(cause: Cause) -> Cause {
    let clean = |said: String| -> String {
        said.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .filter(|c| !c.is_control())
            .take(SAID_CHARS)
            .collect()
    };
    match cause {
        Cause::Refused(said) => Cause::Refused(clean(said)),
        Cause::Unreachable(why) => Cause::Unreachable(clean(why)),
        Cause::Silent => Cause::Silent,
    }
}

/// A relay as its host alone.
pub fn host(relay: &str) -> String {
    url::Url::parse(relay)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| "?".into())
}

fn code() -> String {
    use rand::Rng;
    // No 0/O or 1/I/L: it is read out loud or typed from a screenshot.
    const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut rng = rand::thread_rng();
    let mut pick = || LETTERS[rng.gen_range(0..LETTERS.len())] as char;
    let half = |pick: &mut dyn FnMut() -> char| (0..4).map(|_| pick()).collect::<String>();
    format!("{}-{}", half(&mut pick), half(&mut pick))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(said: &str) -> Cause {
        Cause::Refused(said.into())
    }

    #[test]
    fn a_later_try_never_hides_a_refusal() {
        let relay = "wss://a.example".to_string();
        let mut known = Attempt::from([(relay.clone(), refused("rate-limited: slow down"))]);
        merge(&mut known, Attempt::from([(relay.clone(), Cause::Silent)]));
        assert_eq!(known[&relay], refused("rate-limited: slow down"));
        merge(
            &mut known,
            Attempt::from([(relay.clone(), refused("blocked: no"))]),
        );
        assert_eq!(known[&relay], refused("blocked: no"));
    }

    #[test]
    fn a_relays_words_are_one_short_line() {
        let said = format!("blocked:\n\u{7}{}", "x".repeat(900));
        let failure = Failure::new(
            Attempt::from([("wss://a.example/path".into(), refused(&said))]),
            true,
            Duration::ZERO,
            None,
        );
        let (relay, line) = &failure.lines()[0];
        assert_eq!(relay, "a.example");
        assert!(line.starts_with("refused it: blocked: xxx"), "{line}");
        assert!(line.len() < 230 && !line.contains('\n') && !line.contains('\u{7}'));
    }

    #[test]
    fn only_a_clock_relays_would_mind_is_mentioned() {
        let with = |ahead| Failure::new(Attempt::new(), true, Duration::ZERO, ahead).clock_hint();
        assert_eq!(with(None), None);
        assert_eq!(with(Some(40)), None);
        assert!(with(Some(7_200)).unwrap().contains("120 minutes"));
        assert!(with(Some(-7_200)).is_some());
    }

    #[test]
    fn codes_are_easy_to_read_out_and_differ() {
        let (a, b) = (code(), code());
        assert_ne!(a, b);
        assert_eq!(a.len(), 9);
        assert!(!a.contains(['0', 'O', '1', 'I', 'L']));
    }
}
