//! Which list a conversation belongs in. Pure, so the app and a push that
//! wakes a cold process (trap 40) decide from the same rule.

use std::collections::HashMap;

/// A bot with `Members` can harvest every pubkey and DM it over relays,
/// outside any server's reach (#311).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmStanding {
    Inbox,
    Request,
    Spam,
    Blocked,
}

/// What the person chose for a peer: one value, so a peer cannot be both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmChoice {
    Accepted,
    Spam,
    /// Still a request, whatever `dm_spam` makes of it.
    NotSpam,
}

/// `known` is a contact or a guild-mate: either outranks Spam, chosen or suspected.
pub fn standing(blocked: bool, choice: Option<DmChoice>, known: bool, suspect: bool) -> DmStanding {
    if blocked {
        DmStanding::Blocked
    } else if known || choice == Some(DmChoice::Accepted) {
        DmStanding::Inbox
    } else if choice == Some(DmChoice::Spam) || (choice.is_none() && suspect) {
        DmStanding::Spam
    } else {
        DmStanding::Request
    }
}

/// The sorted lists `settings.json` holds. A key in several was written by
/// older builds, where the accept won.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChoiceLists {
    pub accepted: Vec<String>,
    pub spam: Vec<String>,
    pub not_spam: Vec<String>,
}

impl ChoiceLists {
    pub fn choices(&self) -> HashMap<String, DmChoice> {
        let all = |keys: &[String], choice| -> Vec<_> {
            keys.iter().map(|key| (key.clone(), choice)).collect()
        };
        all(&self.not_spam, DmChoice::NotSpam)
            .into_iter()
            .chain(all(&self.spam, DmChoice::Spam))
            .chain(all(&self.accepted, DmChoice::Accepted))
            .collect()
    }

    pub fn of(choices: &HashMap<String, DmChoice>) -> Self {
        let all = |wanted| {
            let mut keys: Vec<String> = choices
                .iter()
                .filter(|(_, choice)| **choice == wanted)
                .map(|(key, _)| key.clone())
                .collect();
            keys.sort();
            keys
        };
        Self {
            accepted: all(DmChoice::Accepted),
            spam: all(DmChoice::Spam),
            not_spam: all(DmChoice::NotSpam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_standing() {
        use DmChoice::{Accepted, NotSpam};
        use DmStanding::*;
        let table = [
            (true, Some(Accepted), true, false, Blocked),
            (true, None, false, true, Blocked),
            (false, Some(Accepted), false, true, Inbox),
            (false, None, true, true, Inbox),
            (false, Some(DmChoice::Spam), true, false, Inbox),
            (false, Some(DmChoice::Spam), false, false, Spam),
            (false, None, false, true, Spam),
            (false, Some(NotSpam), false, true, Request),
            (false, None, false, false, Request),
        ];
        for (blocked, choice, known, suspect, expected) in table {
            assert_eq!(
                standing(blocked, choice, known, suspect),
                expected,
                "{blocked} {choice:?} {known} {suspect}"
            );
        }
    }

    #[test]
    fn the_lists_round_trip_and_an_accept_outranks_the_others() {
        let keys =
            |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };
        let choices = ChoiceLists {
            accepted: keys(&["a", "both"]),
            spam: keys(&["both", "s"]),
            not_spam: keys(&["n"]),
        }
        .choices();
        assert_eq!(choices["both"], DmChoice::Accepted);
        assert_eq!(
            ChoiceLists::of(&choices),
            ChoiceLists {
                accepted: keys(&["a", "both"]),
                spam: keys(&["s"]),
                not_spam: keys(&["n"]),
            }
        );
    }
}
