//! Direct messages and the chat's extras: what never touches the gateway (trap 7)
//! goes through the account's Nostr service, as the Dioxus composer sends it.

use super::*;
use crate::dm_standing::DmStanding as Standing;
use crate::nostr::service::NostrCmd;

pub(super) fn received_id<'a>(s: &'a AppState, m: &crate::protocol::Message) -> Option<&'a String> {
    let peer = &s.dm_of(m.channel_id)?.other_pubkey;
    if peer != &m.author.pubkey {
        return None;
    }
    s.nostr_event_ids.get(&m.id)
}

/// What the phone says of itself, for a report.
#[derive(uniffi::Record)]
pub struct ReportDevice {
    pub model: Option<String>,
    pub os_version: Option<String>,
}

impl From<ReportDevice> for crate::report::Device {
    fn from(device: ReportDevice) -> Self {
        Self {
            model: device.model,
            os_version: device.os_version,
        }
    }
}

#[derive(uniffi::Record)]
pub struct RelayFailure {
    pub relay: String,
    pub said: String,
}

#[derive(uniffi::Record)]
pub struct DmFailure {
    pub summary: String,
    pub clock_hint: Option<String>,
    pub relays: Vec<RelayFailure>,
    pub code: String,
    /// Every line of the report, as it is sent.
    pub report: Vec<String>,
}

#[uniffi::export]
impl Core {
    /// The Inbox, most recent first.
    pub async fn dms(&self) -> Answer<Vec<DmRow>> {
        self.read(Vec::new(), |s, _| {
            project::dms(s, Standing::Inbox, chrono::Utc::now().timestamp())
        })
        .await
    }

    /// Messages from people you share no server with and have not added.
    pub async fn dm_requests(&self) -> Answer<Vec<DmRow>> {
        self.read(Vec::new(), |s, _| {
            project::dms(s, Standing::Request, chrono::Utc::now().timestamp())
        })
        .await
    }

    pub async fn dm_request_count(&self) -> Answer<u32> {
        self.read(0, |s, _| s.dm_count(Standing::Request) as u32)
            .await
    }

    /// Requests the person marked, or `dm_spam` caught.
    pub async fn dm_spam(&self) -> Answer<Vec<DmRow>> {
        self.read(Vec::new(), |s, _| {
            project::dms(s, Standing::Spam, chrono::Utc::now().timestamp())
        })
        .await
    }

    pub async fn dm_spam_count(&self) -> Answer<u32> {
        self.read(0, |s, _| s.dm_count(Standing::Spam) as u32).await
    }

    /// Opens a conversation already in the list, and reads it.
    pub async fn open_dm(&self, channel_id: String) -> Answer<()> {
        let channel = id(&channel_id)?;
        self.run(move |inner| async move {
            let mut state = inner.state()?;
            crate::channel_selection::open_dm(&mut state, channel);
            Ok(())
        })
        .await
    }

    /// An npub or a hex key, as the start-a-DM field takes it; the error is its English.
    pub fn pubkey_from_input(&self, input: String) -> Answer<String> {
        crate::identity::pubkey_from_input(&input).map_err(CoreError::from)
    }

    /// Opens (or reopens) the conversation with `pubkey`, which accepts it.
    pub async fn start_dm(&self, pubkey: String) -> Answer<()> {
        let peer = crate::identity::pubkey_from_input(&pubkey)?;
        self.nostr(NostrCmd::Open { peer }).await
    }

    /// This machine only; the relays keep their copy, and a new message reopens it.
    pub async fn forget_dm(&self, pubkey: String) -> Answer<()> {
        self.run(move |inner| async move {
            crate::state::forget_dm(inner.state()?, inner.settings()?, &pubkey);
            Ok(())
        })
        .await
    }

    pub async fn accept_dm_request(&self, pubkey: String) -> Answer<()> {
        self.run(move |inner| async move {
            inner.state()?.write().accept_dm(&pubkey);
            Ok(())
        })
        .await
    }

    pub async fn mark_dm_spam(&self, pubkey: String) -> Answer<()> {
        self.run(move |inner| async move {
            inner.state()?.write().mark_dm_spam(&pubkey);
            Ok(())
        })
        .await
    }

    /// Back to the requests, for good.
    pub async fn mark_dm_not_spam(&self, pubkey: String) -> Answer<()> {
        self.run(move |inner| async move {
            let choice = Some(crate::dm_standing::DmChoice::NotSpam);
            inner.state()?.write().choose_dm(&pubkey, choice);
            Ok(())
        })
        .await
    }

    /// `forget_dm` for everything in Spam.
    pub async fn forget_dm_spam(&self) -> Answer<()> {
        self.run(move |inner| async move {
            crate::state::forget_dm_spam(inner.state()?, inner.settings()?);
            Ok(())
        })
        .await
    }

    /// Mutes the key in the public Nostr mute list: its messages are dropped.
    pub async fn block_dm(&self, pubkey: String) -> Answer<()> {
        self.nostr(NostrCmd::SetMute {
            peer: pubkey,
            mute: true,
        })
        .await
    }

    /// The public contact list (trap 9).
    pub async fn set_contact(&self, pubkey: String, keep: bool) -> Answer<()> {
        self.nostr(NostrCmd::SetContact { peer: pubkey, keep })
            .await
    }

    /// A DM the relays did not accept goes again.
    pub async fn retry(&self, message_id: String) -> Answer<()> {
        let message_id = id(&message_id)?;
        self.nostr(NostrCmd::Retry { message_id }).await
    }

    /// Why a DM was not sent, and the report `send_dm_report` would send of it; `None` when
    /// it has since gone, or failed before this launch.
    pub async fn dm_failure(
        &self,
        message_id: String,
        device: ReportDevice,
    ) -> Answer<Option<DmFailure>> {
        let message_id = id(&message_id)?;
        self.read(None, move |s, _| {
            let failure = s.dm_failures.get(&message_id)?;
            Some(DmFailure {
                summary: failure.summary(),
                clock_hint: failure.clock_hint(),
                relays: failure
                    .lines()
                    .into_iter()
                    .map(|(relay, said)| RelayFailure { relay, said })
                    .collect(),
                code: failure.code.clone(),
                report: crate::report::Report::dm(failure, &device.into()).preview(),
            })
        })
        .await
    }

    /// Posts what `dm_failure` showed. Only ever on the person's own press.
    pub async fn send_dm_report(&self, message_id: String, device: ReportDevice) -> Answer<()> {
        let message_id = id(&message_id)?;
        self.run(move |inner| async move {
            let report = inner
                .state()?
                .peek()
                .dm_failures
                .get(&message_id)
                .map(|failure| crate::report::Report::dm(failure, &device.into()));
            let report = report.ok_or("This message is no longer waiting to be sent.")?;
            report
                .send()
                .await
                .map_err(|why| CoreError::from(crate::i18n::label(&why)))
        })
        .await
    }

    /// The DM home: DM mode on, the preferred conversation selected, as a phone's rail does.
    pub async fn select_dms(&self) -> Answer<()> {
        self.run(|inner| async move {
            crate::rail::open_dm_home(&mut inner.state()?.write(), true);
            Ok(())
        })
        .await
    }

    /// Saves or unsaves a held message, once the bookmark store is loaded and idle.
    pub async fn toggle_bookmark(&self, message_id: String) -> Answer<()> {
        let message = id(&message_id)?;
        self.run(move |inner| async move {
            let state = inner.state()?;
            let saved = {
                let s = state.peek();
                let held = s.messages.values().flatten().find(|m| m.id == message);
                held.and_then(|m| crate::bookmarks::SavedMessage::capture(&s, m))
            };
            let Some(saved) = saved else {
                return Err(NOT_HERE.into());
            };
            let account = inner.account()?;
            let store = account.bookmarks();
            let ready = {
                let held = store.state.peek();
                held.loaded && !held.busy
            };
            if ready {
                store.toggle(saved);
            }
            Ok(())
        })
        .await
    }

    /// Puts a picked emoji first in the recent list the quick reactions read.
    pub async fn note_emoji_used(&self, emoji: String) -> Answer<()> {
        self.run(move |inner| async move {
            crate::compose::note_emoji_used(inner.settings()?, &emoji);
            Ok(())
        })
        .await
    }

    /// Everyone `@` may complete to here, unranked.
    pub async fn mention_candidates(&self, channel_id: String) -> Answer<Vec<MentionCandidate>> {
        let channel = id(&channel_id)?;
        self.read(Vec::new(), move |s, _| {
            project::mention_candidates(s, channel)
        })
        .await
    }

    /// The built-in emoji with their shortcode names, in the pickers' order.
    pub fn unicode_emoji(&self) -> Vec<UnicodeEmoji> {
        project::unicode_emoji()
    }
}

impl Core {
    async fn nostr(&self, command: NostrCmd) -> Answer<()> {
        self.run(move |inner| async move {
            inner.account()?.nostr().send(command);
            Ok(())
        })
        .await
    }
}
