//! A DM call is a libwebrtc peer connection natively. A page will make its own
//! when calls arrive (#731); until then starting one says so, and a ring goes unanswered.

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use uuid::Uuid;

pub(crate) use crate::features::dm_call_view::guild_busy;
pub use crate::features::dm_call_view::{Action, CallView, Incoming, Phase};
use crate::nostr::calls::Signal;
use crate::state::AppState;
use crate::store::{Store, prelude::*};

pub enum Command {
    Action(Action),
    Incoming(Incoming),
    Published { call_id: Uuid, accepted: bool },
}

pub fn spawn_service(
    _our_key: String,
    mut state: Store<AppState>,
    outgoing: UnboundedSender<(String, Signal)>,
    records: UnboundedSender<crate::nostr::call_history::Record>,
    _handoff: crate::voice_handoff::Bridge,
) -> UnboundedSender<Command> {
    let (tx, mut rx) = unbounded_channel();
    crate::service_task::spawn(async move {
        // Held, not used: the DM service selects on both, and a closed one is always ready.
        let _open = (outgoing, records);
        while let Some(command) = rx.recv().await {
            if let Command::Action(Action::Start(_)) = command {
                state.write().error_toast =
                    Some("Calls are not available in the browser yet.".into());
            }
        }
    });
    tx
}
