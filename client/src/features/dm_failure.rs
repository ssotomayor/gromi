use dioxus::prelude::*;

use crate::i18n::text;
use crate::protocol::Id;
use crate::report::{Device, Report};
use crate::state::use_app_state;

/// The message whose failure is being explained; a row's "Why?" sets it.
#[derive(Clone, Copy)]
pub struct FailureShown(pub Signal<Option<Id>>);

pub fn use_failure_shown() {
    let shown = use_signal(|| None);
    use_context_provider(|| FailureShown(shown));
}

#[derive(Clone, PartialEq)]
enum Sending {
    Idle,
    Busy,
    Sent,
    Refused(String),
}

#[component]
pub fn DmFailureDialog() -> Element {
    let Some(FailureShown(shown)) = try_use_context::<FailureShown>() else {
        return rsx! {};
    };
    let Some(message_id) = shown() else {
        return rsx! {};
    };
    rsx! {
        for id in [message_id] {
            Explained { key: "{id}", message_id: id, shown }
        }
    }
}

#[component]
fn Explained(message_id: Id, mut shown: Signal<Option<Id>>) -> Element {
    let state = use_app_state();
    let mut sending = use_signal(|| Sending::Idle);
    // Held, so a Retry that clears the failure cannot change what is being read or sent.
    let failure = use_hook(|| state.peek().dm_failures.get(&message_id).cloned());
    let Some(failure) = failure else {
        return rsx! {};
    };
    let report = Report::dm(&failure, &Device::default());
    let preview = report.preview();
    let close = move |_| shown.set(None);
    let send = move |_| {
        let report = report.clone();
        sending.set(Sending::Busy);
        spawn(async move {
            sending.set(match report.send().await {
                Ok(()) => Sending::Sent,
                Err(why) => Sending::Refused(why),
            });
        });
    };
    let now = sending();

    rsx! {
        div {
            class: "dxf-backdrop-in fixed inset-0 z-50 flex items-center justify-center bg-black/50",
            onclick: close,
            div {
                class: "dxf-modal-in w-[26rem] flex flex-col bg-[var(--panel-solid)] border border-[var(--border)] rounded-lg shadow-xl overflow-hidden",
                "data-dxf-steady": "true",
                onclick: move |e| e.stop_propagation(),
                div { class: "px-4 py-3 border-b border-[var(--border)]",
                    h3 { class: "text-sm font-medium", {text("Why it was not sent", &[])} }
                }
                div { class: "px-4 py-3 flex flex-col gap-2 text-sm text-[var(--text-muted)]",
                    p { {failure.summary()} }
                    if let Some(hint) = failure.clock_hint() {
                        p { class: "text-[var(--warn)]", "{hint}" }
                    }
                    for (relay, said) in failure.lines() {
                        p { class: "break-words",
                            span { class: "text-[var(--text)]", "{relay} " }
                            "{said}"
                        }
                    }
                    p { class: "text-[var(--text-dim)]",
                        {text("You can send this report to the people who make Gromi. It holds only what is below: no message, no key and no contact.", &[])}
                    }
                    pre { class: "text-xs whitespace-pre-wrap break-words max-h-48 overflow-y-auto", style: "user-select: text;", {preview.join("\n")} }
                    match &now {
                        Sending::Sent => rsx! {
                            p { style: "user-select: text;", {text("Report sent. Its code is {0}: give it to whoever is helping you.", std::slice::from_ref(&failure.code))} }
                        },
                        Sending::Refused(why) => rsx! {
                            p { class: "text-[var(--danger)]", {crate::i18n::label(why).to_string()} }
                        },
                        Sending::Idle | Sending::Busy => rsx! {},
                    }
                }
                div { class: "px-4 py-3 border-t border-[var(--border)] flex items-center justify-end gap-2",
                    button { class: "dxf-btn-quiet", onclick: close, {text("Close", &[])} }
                    if now != Sending::Sent {
                        button {
                            class: "dxf-cta",
                            disabled: now == Sending::Busy,
                            onclick: send,
                            if now == Sending::Busy { {text("Sending…", &[])} } else { {text("Send report", &[])} }
                        }
                    }
                }
            }
        }
    }
}
