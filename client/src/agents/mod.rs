//! A person's own LLM agents (#453), run on this device. The engine is
//! `gromi-agent`; this holds where they are kept and what keeps them running.

pub mod dms;
pub mod gnome;
pub(crate) mod provider;
pub mod service;
pub mod store;

pub use gnome::Gnome;
#[cfg(feature = "ui")]
pub use service::use_agents;
pub use service::{Agents, RunState, current_server};
pub use store::{AgentEntry, Preset, Secrets, ServerRef};
