//! The first screen in a page: the passphrase its keys are sealed under. Nothing
//! stores it, so it is asked at every visit, and nothing can recover it.

use dioxus::prelude::*;
use zeroize::Zeroizing;

use crate::identity::Identity;

const INPUT: &str = "w-full bg-transparent border border-[var(--edge)] rounded-lg px-3 py-2 text-sm text-[var(--text)] focus:outline-none focus:border-[var(--accent)]";
const LABEL: &str = "text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]";
const MIN_LENGTH: usize = 8;

/// `on_open` gets the identity that was signed in here, if one was.
#[component]
pub fn Unlock(on_open: EventHandler<Option<Identity>>) -> Element {
    let mut existing = use_signal(|| crate::identity::encrypted_keys_exist().unwrap_or(false));
    let mut forgetting = use_signal(|| false);
    let mut passphrase = use_signal(String::new);
    let mut again = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let mut busy = use_signal(|| false);

    let (title, blurb, action) = if existing() {
        (
            crate::i18n::text("Unlock Gromi", &[]),
            crate::i18n::text(
                "Your keys are stored in this browser, sealed under your passphrase.",
                &[],
            ),
            crate::i18n::text("Unlock", &[]),
        )
    } else {
        (
            crate::i18n::text("Choose a passphrase", &[]),
            crate::i18n::text(
                "It seals your keys in this browser and is asked for at every visit. Nobody can reset it; your recovery phrase is what brings an account back.",
                &[],
            ),
            crate::i18n::text("Continue", &[]),
        )
    };
    rsx! {
        div { class: "h-full w-full flex items-center justify-center bg-[var(--bg)] px-8",
            form {
                class: "w-full max-w-md space-y-4",
                onsubmit: move |event: FormEvent| {
                    event.prevent_default();
                    if busy() {
                        return;
                    }
                    let typed = Zeroizing::new(passphrase.peek().clone());
                    if !existing() {
                        if typed.chars().count() < MIN_LENGTH {
                            error.set(Some("Use at least 8 characters.".into()));
                            return;
                        }
                        if *typed != *again.peek() {
                            error.set(Some("The two passphrases do not match.".into()));
                            return;
                        }
                    }
                    busy.set(true);
                    error.set(None);
                    spawn(async move {
                        // Opening a key is a second of hashing on the page's only thread: paint first.
                        gromi_rt::time::sleep(std::time::Duration::from_millis(50)).await;
                        match open(typed) {
                            Ok(found) => on_open.call(found),
                            Err(message) => {
                                error.set(Some(message));
                                busy.set(false);
                            }
                        }
                    });
                },
                div { class: "flex flex-col items-center gap-3 mb-2",
                    crate::app::GromiMark { kind: crate::app::Mark::Full, class: "w-14 h-14" }
                    h1 { class: "dxf-display text-2xl font-bold text-[var(--text)]", "{title}" }
                    p { class: "text-sm text-[var(--text-muted)] text-center leading-relaxed", "{blurb}" }
                }
                label { class: "block space-y-1",
                    span { class: LABEL, {crate::i18n::text("Passphrase", &[])} }
                    input {
                        class: INPUT,
                        r#type: "password",
                        name: "passphrase",
                        autocomplete: if existing() { "current-password" } else { "new-password" },
                        autofocus: true,
                        value: "{passphrase}",
                        oninput: move |event| passphrase.set(event.value()),
                    }
                }
                if !existing() {
                    label { class: "block space-y-1",
                        span { class: LABEL, {crate::i18n::text("Passphrase again", &[])} }
                        input {
                            class: INPUT,
                            r#type: "password",
                            name: "passphrase-again",
                            autocomplete: "new-password",
                            value: "{again}",
                            oninput: move |event| again.set(event.value()),
                        }
                    }
                }
                if let Some(message) = error() {
                    div { class: "text-xs text-[var(--danger)] border border-[var(--danger)]/40 rounded-lg px-3 py-2", role: "alert",
                        {crate::i18n::message(&message)}
                    }
                }
                button { class: "dxf-cta dxf-btn-lg w-full", r#type: "submit", disabled: busy(),
                    if busy() { {crate::i18n::text("Unlocking…", &[])} } else { "{action}" }
                }
                if existing() && forgetting() {
                    div { class: "border border-[var(--danger)]/40 rounded-lg p-3 space-y-3",
                        p { class: "text-xs text-[var(--text-muted)] leading-relaxed",
                            {crate::i18n::text("Nothing can recover a forgotten passphrase. Erasing removes every key and setting Gromi keeps in this browser; an account comes back only from its recovery phrase or private key.", &[])}
                        }
                        div { class: "flex gap-2 justify-end",
                            button {
                                class: "dxf-btn-quiet dxf-btn-sm",
                                r#type: "button",
                                onclick: move |_| forgetting.set(false),
                                {crate::i18n::text("Cancel", &[])}
                            }
                            button {
                                class: "dxf-btn-danger dxf-btn-sm",
                                r#type: "button",
                                onclick: move |_| {
                                    match gromi_rt::fs::remove_dir_all(crate::identity::config_dir()) {
                                        Ok(()) => {
                                            existing.set(false);
                                            forgetting.set(false);
                                            passphrase.set(String::new());
                                            error.set(None);
                                        }
                                        Err(failure) => error.set(Some(failure.to_string())),
                                    }
                                },
                                {crate::i18n::text("Erase this browser's keys", &[])}
                            }
                        }
                    }
                } else if existing() {
                    button {
                        class: "w-full text-xs text-[var(--text-muted)] hover:text-[var(--text)] py-1 transition-colors",
                        r#type: "button",
                        onclick: move |_| forgetting.set(true),
                        {crate::i18n::text("Forgot your passphrase?", &[])}
                    }
                }
            }
        }
    }
}

fn open(typed: Zeroizing<String>) -> Result<Option<Identity>, String> {
    if !crate::identity::passphrase_opens(&typed)? {
        return Err("That passphrase does not open the keys in this browser.".into());
    }
    crate::keyvault::hold(typed);
    Identity::load()
}
