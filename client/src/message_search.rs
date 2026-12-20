//! The chat tools' search, pinned list and file limits, as `ChatTools` sends them.

use crate::protocol::{ClientMessage, Id, Message, MessageSearch};
use crate::state::AppState;

/// A page of results; a full one means there may be an older page.
pub(crate) const PAGE: u32 = 100;
pub(crate) const PATIENCE: std::time::Duration = std::time::Duration::from_secs(30);
pub(crate) const STALLED: &str = "Search did not finish. Reconnect and try again.";

/// A `YYYY-MM-DD` day as UTC midnight; `next_day` for the end of a range that includes it.
pub(crate) fn date_ms(value: &str, next_day: bool) -> Result<Option<i64>, String> {
    if value.is_empty() {
        return Ok(None);
    }
    let date = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| "Invalid date")?;
    let date = if next_day {
        date.succ_opt().ok_or("Invalid date")?
    } else {
        date
    };
    Ok(Some(
        date.and_hms_opt(0, 0, 0)
            .ok_or("Invalid date")?
            .and_utc()
            .timestamp_millis(),
    ))
}

/// The search form's fields; dates are `YYYY-MM-DD` or empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Form {
    pub text: String,
    pub author: String,
    pub after: String,
    pub before: String,
    pub files: bool,
    pub pins: bool,
}

/// The query a search (or, with `only_pins`, the pinned list) sends.
pub(crate) fn query(form: &Form, only_pins: bool) -> Result<MessageSearch, String> {
    let (after_ms, before_ms) = date_ms(&form.after, false)
        .and_then(|start| date_ms(&form.before, true).map(|end| (start, end)))?;
    if after_ms.zip(before_ms).is_some_and(|(a, b)| a >= b) {
        return Err("The end date must follow the start date.".into());
    }
    Ok(MessageSearch {
        text: if only_pins {
            String::new()
        } else {
            form.text.clone()
        },
        author: (!only_pins && !form.author.is_empty()).then(|| form.author.clone()),
        after_ms: if only_pins { None } else { after_ms },
        before_ms: if only_pins { None } else { before_ms },
        has_attachment: !only_pins && form.files,
        pinned_only: only_pins || form.pins,
    })
}

pub(crate) fn dm_results(
    s: &AppState,
    channel: Id,
    query: &MessageSearch,
    offset: u32,
) -> Vec<Message> {
    let text = query.text.trim().to_lowercase();
    s.messages
        .get(&channel)
        .into_iter()
        .flatten()
        .rev()
        .filter(|m| {
            let at = m.created_at.timestamp_millis();
            let image = s.dm_images.get(&m.id);
            let transfer = crate::dm_transfer::Invitation::from_message(&m.content);
            let name = transfer
                .as_ref()
                .map(|file| &file.name)
                .or_else(|| image.and_then(|i| i.descriptor.name.as_ref()))
                .or_else(|| m.attachment.as_ref().map(|file| &file.name));
            m.channel_id == channel
                && query
                    .author
                    .as_ref()
                    .is_none_or(|author| author == &m.author.pubkey)
                && query.after_ms.is_none_or(|from| at >= from)
                && query.before_ms.is_none_or(|until| at < until)
                && (!query.pinned_only || m.pinned)
                && (!query.has_attachment
                    || transfer.is_some()
                    || image.is_some()
                    || m.image.is_some()
                    || m.attachment.is_some())
                && (text.is_empty()
                    || crate::dm_transfer::Invitation::display_text(&m.content)
                        .to_lowercase()
                        .contains(&text)
                    || name.is_some_and(|name| name.to_lowercase().contains(&text)))
        })
        .skip(offset as usize)
        .take(PAGE as usize)
        .cloned()
        .collect()
}

pub(crate) fn request(
    channel_id: Id,
    request_id: Id,
    offset: u32,
    query: MessageSearch,
) -> ClientMessage {
    ClientMessage::SearchMessages {
        channel_id,
        request_id,
        offset,
        query,
    }
}

/// The answer to `request` in `channel`, once the server sent it.
pub(crate) fn results(s: &AppState, channel: Id, request: Id) -> Option<Vec<Message>> {
    s.message_search
        .as_ref()
        .filter(|(cid, id, _)| *cid == channel && *id == request)
        .map(|(_, _, m)| m.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dm_search_filters_before_paging_and_keeps_the_newest_first() {
        let channel = Id::new_v4();
        let mut s = AppState::empty();
        let messages = (0..=PAGE + 1)
            .map(|i| {
                serde_json::from_value(serde_json::json!({
                    "id": Id::new_v4(), "channel_id": channel,
                    "author": {"pubkey": if i == PAGE { "me" } else { "peer" }, "username": "name"},
                    "content": format!("Árbol {i}"),
                    "created_at": "2026-01-02T23:59:00Z",
                }))
                .unwrap()
            })
            .collect();
        s.messages.insert(channel, messages);
        let other = Id::new_v4();
        let mut elsewhere = s.messages[&channel][0].clone();
        elsewhere.channel_id = other;
        elsewhere.content = "solo en otro chat".into();
        s.messages.insert(other, vec![elsewhere]);
        let private = query(
            &Form {
                text: "otro chat".into(),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert!(dm_results(&s, channel, &private, 0).is_empty());
        assert_eq!(dm_results(&s, other, &private, 0).len(), 1);
        let mut q = query(
            &Form {
                text: " árbol ".into(),
                author: "peer".into(),
                before: "2026-01-02".into(),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let first = dm_results(&s, channel, &q, 0);
        assert_eq!(first.len(), PAGE as usize);
        assert_eq!(first[0].content, format!("Árbol {}", PAGE + 1));
        let rest = dm_results(&s, channel, &q, PAGE);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].content, "Árbol 0");
        q.has_attachment = true;
        assert!(dm_results(&s, channel, &q, 0).is_empty());
        s.messages.get_mut(&channel).unwrap()[0].image = Some("media:photo".into());
        assert_eq!(dm_results(&s, channel, &q, 0).len(), 1);
        q.before_ms = date_ms("2026-01-02", false).unwrap();
        assert!(dm_results(&s, channel, &q, 0).is_empty());
    }

    #[test]
    fn dates_bound_the_search_and_the_pinned_list_ignores_the_form() {
        let form = Form {
            text: "hi".into(),
            author: "ab".into(),
            after: "2026-01-02".into(),
            before: "2026-01-02".into(),
            files: true,
            ..Form::default()
        };
        let q = query(&form, false).unwrap();
        assert_eq!(q.before_ms.unwrap() - q.after_ms.unwrap(), 86_400_000);
        assert!(q.has_attachment && !q.pinned_only);
        let pins = query(&form, true).unwrap();
        assert!(pins.pinned_only && pins.text.is_empty() && pins.author.is_none());
        let backwards = Form {
            after: "2026-01-03".into(),
            before: "2026-01-01".into(),
            ..Form::default()
        };
        assert_eq!(
            query(&backwards, false).unwrap_err(),
            "The end date must follow the start date."
        );
        assert_eq!(date_ms("soon", false).unwrap_err(), "Invalid date");
    }
}
