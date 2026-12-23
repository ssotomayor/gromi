//! The Agents panel makes and runs agents on this device, which a page cannot (#731).
//! Its server-side rows (app access, the operator's levers) wait on that split.

use dioxus::prelude::*;

use crate::protocol::Id;

#[component]
pub fn AgentsDialog() -> Element {
    rsx! {}
}

#[component]
pub fn MyAgentsSection(guild_id: Id) -> Element {
    rsx! {}
}

#[component]
pub fn ServerAppsPanel() -> Element {
    rsx! {}
}

#[component]
pub fn OfferedAgentsSection(guild_id: Id) -> Element {
    rsx! {}
}

#[component]
pub fn AppAccessRow(guild_id: Id, bot: crate::protocol::BotInstall) -> Element {
    rsx! {}
}

#[component]
pub fn AgentNotice() -> Element {
    rsx! {}
}
