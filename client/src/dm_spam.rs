//! Which strangers' messages go to Spam. It reads only what this device already
//! decrypted: no list is fetched and nothing is reported.

use std::collections::{BTreeSet, HashMap, VecDeque};

/// Only shorteners that send anyone anywhere: `youtu.be` and its like name their site.
const SHORTENERS: &[&str] = &[
    "adf.ly",
    "bit.do",
    "bit.ly",
    "bitly.com",
    "bl.ink",
    "buff.ly",
    "clck.ru",
    "cutt.ly",
    "cutt.us",
    "dub.sh",
    "goo.gl",
    "goo.su",
    "is.gd",
    "j.mp",
    "lnkd.in",
    "n9.cl",
    "ouo.io",
    "ow.ly",
    "qps.ru",
    "rb.gy",
    "rebrand.ly",
    "s.id",
    "short.gy",
    "short.io",
    "shorturl.at",
    "shorte.st",
    "surl.li",
    "t.co",
    "t.ly",
    "t2m.io",
    "tiny.cc",
    "tinyurl.com",
    "tr.ee",
    "u.to",
    "urlz.fr",
    "v.gd",
    "vk.cc",
];

/// Shorter texts are greetings two honest strangers both send.
const MIN_WORDS: usize = 8;
const MAX_WORDS: usize = 64;
const MAX_SAID: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suspicion {
    HiddenLink,
    Repeated,
}

/// What strangers wrote, to notice one text arriving under many keys.
#[derive(Debug, Clone, Default)]
pub struct Strangers {
    said: VecDeque<(String, BTreeSet<String>)>,
    suspects: HashMap<String, Suspicion>,
}

impl Strangers {
    pub fn suspicion(&self, peer: &str) -> Option<Suspicion> {
        self.suspects.get(peer).copied()
    }

    pub fn heard(&self, peer: &str) -> bool {
        self.suspects.contains_key(peer) || self.said.iter().any(|(who, _)| who == peer)
    }

    pub fn hear(&mut self, peer: &str, text: &str) {
        if has_hidden_link(text) {
            self.suspects.insert(peer.to_owned(), Suspicion::HiddenLink);
        }
        let words = words(text);
        if words.len() < MIN_WORDS {
            return;
        }
        let mut repeated = false;
        for (other, said) in &self.said {
            if !alike(&words, said) {
                continue;
            }
            if other == peer {
                return;
            }
            repeated = true;
            self.suspects
                .entry(other.clone())
                .or_insert(Suspicion::Repeated);
        }
        if repeated {
            self.suspects
                .entry(peer.to_owned())
                .or_insert(Suspicion::Repeated);
        }
        if self.said.len() == MAX_SAID {
            self.said.pop_front();
        }
        self.said.push_back((peer.to_owned(), words));
    }
}

/// Four words in five: each copy of a campaign changes its link and a word or two.
fn alike(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    let longest = a.len().max(b.len());
    let enough = |n: usize| n * 5 >= longest * 4;
    enough(a.len().min(b.len())) && enough(a.intersection(b).count())
}

fn words(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for token in text.split_whitespace() {
        if token.contains("://") || link_host(token).is_some() {
            continue;
        }
        for word in token.split(|c: char| !c.is_alphanumeric()) {
            if out.len() == MAX_WORDS {
                return out;
            }
            if !word.is_empty() {
                out.insert(word.to_lowercase());
            }
        }
    }
    out
}

fn has_hidden_link(text: &str) -> bool {
    // Invisible characters would split a host no eye sees split.
    let shown: String = text
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{ad}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}'
            )
        })
        .collect();
    shown
        .split(|c: char| c.is_whitespace() || "<>()[]{}\"'`|,;*".contains(c))
        .filter_map(link_host)
        .any(|host| SHORTENERS.contains(&host.as_str()))
}

/// The host of a link with something after it, its scheme written or not.
fn link_host(token: &str) -> Option<String> {
    let rest = token.split_once("://").map_or(token, |(_, rest)| rest);
    let (host, path) = rest.split_once('/')?;
    if path.is_empty() {
        return None;
    }
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.trim_end_matches('.').to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    host.contains('.').then(|| host.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAIT: &str = "I'm going to delete this soon. Check it before I change my mind.";

    #[test]
    fn a_shortened_link_is_caught_however_it_is_written() {
        for text in [
            "Check it. https://u.to/tjLkHG",
            "u.to/tjLkHG",
            "look HTTPS://WWW.U.TO/tjLkHG!",
            "[photos](https://bit.ly/3x)",
            "see:https://user@tinyurl.com:443/abc",
            "https://u.\u{200b}to/tjLkHG",
        ] {
            assert!(has_hidden_link(text), "{text}");
        }
    }

    #[test]
    fn an_ordinary_link_or_a_bare_host_is_not() {
        for text in [
            "https://github.com/someone/project",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://example.com/?next=https://u.to/x",
            "https://notu.to/x",
            "I use bit.ly at work",
            "https://t.co/",
            "and/or",
        ] {
            assert!(!has_hidden_link(text), "{text}");
        }
    }

    #[test]
    fn one_text_from_two_keys_marks_both_and_a_changed_word_does_not_hide_it() {
        let mut heard = Strangers::default();
        heard.hear("a", &format!("{BAIT} https://one.example/a"));
        assert_eq!(heard.suspicion("a"), None);
        heard.hear("b", "I'm going to delete this soon, look at it before I change my mind https://two.example/b");
        assert_eq!(heard.suspicion("a"), Some(Suspicion::Repeated));
        assert_eq!(heard.suspicion("b"), Some(Suspicion::Repeated));
    }

    #[test]
    fn repeating_oneself_a_greeting_or_a_different_text_is_no_campaign() {
        let mut heard = Strangers::default();
        heard.hear("a", BAIT);
        heard.hear("a", BAIT);
        heard.hear("b", "hi, how are you?");
        heard.hear("c", "hi, how are you?");
        heard.hear(
            "d",
            "Hello! I read your post about relays and I have a question for you",
        );
        for peer in ["a", "b", "c", "d"] {
            assert_eq!(heard.suspicion(peer), None, "{peer}");
        }
    }

    #[test]
    fn what_is_remembered_is_bounded() {
        let mut heard = Strangers::default();
        for n in 0..MAX_SAID * 2 {
            let text: Vec<String> = (0..MIN_WORDS).map(|w| format!("w{n}x{w}")).collect();
            heard.hear(&n.to_string(), &text.join(" "));
        }
        assert_eq!(heard.said.len(), MAX_SAID);
        assert!(heard.suspects.is_empty());
    }
}
