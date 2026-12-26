//! What the media store holds and how it gives space back: the operator's
//! cleanup, the expiry of chat pictures and files, and room for a new one.

use std::collections::{HashMap, HashSet};

use super::{AppState, durable};
use crate::protocol::{
    CleanupScope, CleanupTotals, Id, STORAGE_FULL, ServerMessage, StorageLevel, StorageUsage,
    WhenFull,
};
use crate::store::{MediaUses, MessageMedia};

const DAY_MS: i64 = 86_400_000;
/// So one `MediaRemoved` never outgrows a frame.
const IDS_PER_FRAME: usize = 500;

/// Which messages lose their picture or file. Indexes into the rows it was made from.
#[derive(Debug, Default, PartialEq, Eq)]
struct Plan {
    images: Vec<usize>,
    files: Vec<usize>,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.images.is_empty() && self.files.is_empty()
    }
}

fn may_lose_image(row: &MessageMedia, uses: &MediaUses) -> bool {
    row.image.is_some() && !row.pinned && !row.image_blobs().any(|b| uses.is_asset(b))
}

fn may_lose_file(row: &MessageMedia, now: i64) -> bool {
    !row.pinned && row.live_file(now)
}

/// Everything older than the scope says.
fn older_than(rows: &[MessageMedia], uses: &MediaUses, scope: CleanupScope, now: i64) -> Plan {
    let past = |days: Option<u32>, row: &MessageMedia| {
        days.is_some_and(|d| row.created_ms < now - i64::from(d) * DAY_MS)
    };
    let pick = |wanted: &dyn Fn(&MessageMedia) -> bool| {
        rows.iter()
            .enumerate()
            .filter_map(|(i, row)| wanted(row).then_some(i))
            .collect()
    };
    Plan {
        images: pick(&|row| past(scope.image_days, row) && may_lose_image(row, uses)),
        files: pick(&|row| past(scope.file_days, row) && may_lose_file(row, now)),
    }
}

/// The oldest pictures and files that together give back `needed` bytes, or
/// `None` when all of them would not. A blob several messages show goes with
/// all of them or not at all: taking it off one frees nothing.
fn oldest(
    rows: &[MessageMedia],
    uses: &MediaUses,
    sizes: &HashMap<String, u64>,
    needed: u64,
    now: i64,
) -> Option<Plan> {
    struct Group<'a> {
        blob: &'a str,
        newest: i64,
        rows: Vec<usize>,
        image: bool,
        keep: bool,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        let image = row.image.as_deref().and_then(|v| v.strip_prefix("media:"));
        let file = row.file_blob().filter(|_| row.live_file(now));
        for (blob, image) in [(image, true), (file, false)] {
            let Some(blob) = blob else { continue };
            let group = *at.entry(blob).or_insert_with(|| {
                groups.push(Group {
                    blob,
                    newest: row.created_ms,
                    rows: Vec::new(),
                    image,
                    keep: uses.is_asset(blob),
                });
                groups.len() - 1
            });
            let group = &mut groups[group];
            group.newest = group.newest.max(row.created_ms);
            group.keep |= row.pinned;
            group.rows.push(i);
        }
    }
    groups.retain(|g| !g.keep);
    groups.sort_by_key(|g| g.newest);
    let mut plan = Plan::default();
    let mut freed = 0u64;
    for group in groups {
        if freed >= needed {
            break;
        }
        let Some(size) = sizes.get(group.blob).filter(|s| **s > 0) else {
            continue;
        };
        freed += size;
        if group.image {
            plan.images.extend(group.rows);
        } else {
            plan.files.extend(group.rows);
        }
    }
    (freed >= needed).then_some(plan)
}

/// The blobs a plan takes off messages that nothing else names.
fn unnamed_after(
    rows: &[MessageMedia],
    uses: &MediaUses,
    plan: &Plan,
    reserved: &HashSet<String>,
    now: i64,
) -> (HashSet<String>, HashSet<String>) {
    let lost_images: HashSet<usize> = plan.images.iter().copied().collect();
    let lost_files: HashSet<usize> = plan.files.iter().copied().collect();
    let mut kept: HashSet<&str> = reserved.iter().map(String::as_str).collect();
    for (i, row) in rows.iter().enumerate() {
        if !lost_images.contains(&i) {
            kept.extend(row.image_blobs());
        }
        if !lost_files.contains(&i) && row.live_file(now) {
            kept.extend(row.file_blob());
        }
    }
    let gone = |blobs: &mut dyn Iterator<Item = &str>| -> HashSet<String> {
        blobs
            .filter(|b| !kept.contains(b) && !uses.is_asset(b))
            .map(str::to_owned)
            .collect()
    };
    (
        gone(&mut plan.images.iter().flat_map(|i| rows[*i].image_blobs())),
        gone(&mut plan.files.iter().filter_map(|i| rows[*i].file_blob())),
    )
}

impl AppState {
    /// Previews of uploads still arriving: on disk, and in no row yet.
    pub(super) fn pending_previews(&self) -> HashSet<String> {
        self.pending_image_uploads
            .iter()
            .filter_map(|p| p.preview.strip_prefix("media:").map(str::to_owned))
            .collect()
    }

    pub async fn storage_usage(&self) -> StorageUsage {
        let uses = self.store.media_uses().await.unwrap_or_else(|error| {
            tracing::error!(%error, "storage usage without its breakdown");
            MediaUses::default()
        });
        let mut usage = StorageUsage::default();
        for (name, size) in self.media.sizes() {
            let slot = if uses.apps.contains(&name) {
                &mut usage.apps
            } else if uses.profiles.contains(&name) {
                &mut usage.profiles
            } else if uses.emojis.contains(&name) {
                &mut usage.emojis
            } else if uses.images.contains(&name) {
                &mut usage.images
            } else if uses.files.contains(&name) {
                &mut usage.files
            } else {
                &mut usage.other
            };
            *slot += size;
        }
        usage
    }

    pub async fn cleanup_preview(&self, scope: CleanupScope) -> Result<CleanupTotals, String> {
        let (rows, uses) = self.media_rows().await?;
        let now = chrono::Utc::now().timestamp_millis();
        let plan = older_than(&rows, &uses, scope, now);
        let (images, files) = unnamed_after(&rows, &uses, &plan, &self.pending_previews(), now);
        let size = |names: &HashSet<String>| {
            names
                .iter()
                .filter_map(|n| self.media.stored_size(&format!("media:{n}")))
                .sum()
        };
        Ok(CleanupTotals {
            images: plan.images.len() as u32,
            image_bytes: size(&images),
            files: plan.files.len() as u32,
            file_bytes: size(&files),
        })
    }

    pub async fn free_storage(&self, scope: CleanupScope) -> Result<CleanupTotals, String> {
        let _write = self.durable_writes.lock().await;
        let (rows, uses) = self.media_rows().await?;
        let now = chrono::Utc::now().timestamp_millis();
        let plan = older_than(&rows, &uses, scope, now);
        self.take_off(&rows, &uses, plan, now).await
    }

    /// Deletes the oldest pictures and files until what is held fits the cap.
    /// When they are not enough, takes them all: the operator asked for the space.
    pub async fn free_to_fit(&self) -> Result<CleanupTotals, String> {
        let _write = self.durable_writes.lock().await;
        let needed = self.media.shortfall(0);
        if needed == 0 {
            return Ok(CleanupTotals::default());
        }
        let (rows, uses) = self.media_rows().await?;
        let now = chrono::Utc::now().timestamp_millis();
        let plan = oldest(&rows, &uses, &self.media.sizes(), needed, now).unwrap_or_else(|| {
            let everything = CleanupScope {
                image_days: Some(0),
                file_days: Some(0),
            };
            older_than(&rows, &uses, everything, now + 1)
        });
        self.take_off(&rows, &uses, plan, now).await
    }

    /// Refuses, or makes room, before a chat picture or file is stored.
    pub(super) async fn room_for(&self, incoming: u64) -> Result<(), String> {
        if self.media.shortfall(incoming) == 0 {
            return Ok(());
        }
        let _write = self.durable_writes.lock().await;
        self.room_for_locked(incoming).await
    }

    /// The caller holds `durable_writes`.
    pub(super) async fn room_for_locked(&self, incoming: u64) -> Result<(), String> {
        let short = self.media.shortfall(incoming);
        if short == 0 {
            return Ok(());
        }
        if crate::server_settings::effective(self).when_full == WhenFull::DeleteOldest {
            let (rows, uses) = self.media_rows().await?;
            let now = chrono::Utc::now().timestamp_millis();
            let sizes = self.media.sizes();
            // A little extra, or a full server reads every row again for each upload.
            let ample = short.saturating_add(self.media.max_bytes() / 100);
            if let Some(plan) = oldest(&rows, &uses, &sizes, ample, now)
                .or_else(|| oldest(&rows, &uses, &sizes, short, now))
            {
                self.take_off(&rows, &uses, plan, now).await?;
            }
        }
        if self.media.shortfall(incoming) == 0 {
            return Ok(());
        }
        self.share_storage_level();
        Err(STORAGE_FULL.into())
    }

    /// Holds what is stored to the operator's expiry, both ways: a file's date
    /// follows the setting, and a pinned message's file has none.
    pub async fn apply_expiry(&self) -> Result<CleanupTotals, String> {
        let _write = self.durable_writes.lock().await;
        let limits = crate::server_settings::limits(self);
        let (rows, uses) = self.media_rows().await?;
        let now = chrono::Utc::now().timestamp_millis();
        let days = i64::from(limits.max_file_retention_days) * DAY_MS;
        let mut moved = Vec::new();
        let mut plan = older_than(
            &rows,
            &uses,
            CleanupScope {
                image_days: limits.max_image_retention_days,
                file_days: None,
            },
            now,
        );
        for (i, row) in rows.iter().enumerate().filter(|(_, r)| r.live_file(now)) {
            let expires = (!row.pinned).then(|| row.created_ms + days);
            if expires.is_some_and(|ms| ms <= now) {
                plan.files.push(i);
            } else if row.file.as_ref().is_some_and(|f| f.expires_ms != expires) {
                moved.push((row, expires));
            }
        }
        if !moved.is_empty() {
            durable(
                self.store.rewrite_message_media(&[], &moved).await,
                "file expiry",
            )?;
        }
        self.take_off(&rows, &uses, plan, now).await
    }

    async fn media_rows(&self) -> Result<(Vec<MessageMedia>, MediaUses), String> {
        let read = async {
            let rows = self.store.message_media().await?;
            Ok::<_, sqlx::Error>((rows, self.store.media_uses().await?))
        };
        read.await.map_err(|e| format!("store error: {e}"))
    }

    /// Rows first, then the blobs, then whoever is looking. The caller holds `durable_writes`.
    async fn take_off(
        &self,
        rows: &[MessageMedia],
        uses: &MediaUses,
        plan: Plan,
        now: i64,
    ) -> Result<CleanupTotals, String> {
        if plan.is_empty() {
            return Ok(CleanupTotals::default());
        }
        let (images, files) = unnamed_after(rows, uses, &plan, &self.pending_previews(), now);
        let lost_images: Vec<&MessageMedia> = plan.images.iter().map(|i| &rows[*i]).collect();
        let lost_files: Vec<(&MessageMedia, Option<i64>)> =
            plan.files.iter().map(|i| (&rows[*i], Some(now))).collect();
        durable(
            self.store
                .rewrite_message_media(&lost_images, &lost_files)
                .await,
            "media cleanup",
        )?;
        let image_bytes = self.media.remove(&images).freed_bytes;
        let file_bytes = self.media.remove(&files).freed_bytes;
        self.announce_removed(&lost_images, &lost_files);
        self.share_storage_level();
        let totals = CleanupTotals {
            images: lost_images.len() as u32,
            image_bytes,
            files: lost_files.len() as u32,
            file_bytes,
        };
        tracing::info!(?totals, "chat pictures and files deleted");
        Ok(totals)
    }

    fn announce_removed(&self, images: &[&MessageMedia], files: &[(&MessageMedia, Option<i64>)]) {
        let mut lost: HashMap<Id, (Vec<Id>, Vec<Id>)> = HashMap::new();
        for row in images {
            lost.entry(row.channel_id).or_default().0.push(row.id);
        }
        for (row, _) in files {
            lost.entry(row.channel_id).or_default().1.push(row.id);
        }
        for (channel_id, (images, files)) in lost {
            let Some(guild_id) = self.channel_guild(channel_id) else {
                continue;
            };
            let to = self.guild_member_pubkeys(guild_id);
            for (images, files) in images
                .chunks(IDS_PER_FRAME)
                .map(|c| (c.to_vec(), Vec::new()))
                .chain(
                    files
                        .chunks(IDS_PER_FRAME)
                        .map(|c| (Vec::new(), c.to_vec())),
                )
            {
                self.deliver(
                    to.clone(),
                    ServerMessage::MediaRemoved {
                        channel_id,
                        images,
                        files,
                    },
                );
            }
        }
    }

    pub fn storage_status(&self) -> ServerMessage {
        let used_bytes = self.media.kept_bytes();
        let max_bytes = self.media.max_bytes();
        ServerMessage::StorageStatus {
            level: StorageLevel::of(
                used_bytes,
                max_bytes,
                crate::server_settings::effective(self).when_full,
            ),
            used_bytes,
            max_bytes,
        }
    }

    /// Tells the operators when the server fills up, or no longer is.
    pub fn share_storage_level(&self) {
        let status = self.storage_status();
        let ServerMessage::StorageStatus { level, .. } = &status else {
            return;
        };
        let changed = {
            let mut last = self.storage_level.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::replace(&mut *last, *level) != *level
        };
        if changed {
            self.deliver(self.operators.iter().cloned().collect(), status);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Attachment;

    fn row(created_ms: i64, image: Option<&str>, file: Option<&str>) -> MessageMedia {
        MessageMedia {
            id: Id::new_v4(),
            channel_id: Id::nil(),
            created_ms,
            pinned: false,
            image: image.map(|n| format!("media:{n}")),
            image_metadata: None,
            file: file.map(|n| Attachment {
                name: n.into(),
                media: format!("media:{n}"),
                bytes: 10,
                expires_ms: None,
            }),
        }
    }

    fn sizes(names: &[&str]) -> HashMap<String, u64> {
        names.iter().map(|n| ((*n).to_owned(), 10)).collect()
    }

    #[test]
    fn the_oldest_go_first_and_only_as_many_as_are_needed() {
        let rows = [
            row(1, Some("a"), None),
            row(2, None, Some("f")),
            row(3, Some("c"), None),
        ];
        let held = sizes(&["a", "f", "c"]);
        let plan = oldest(&rows, &MediaUses::default(), &held, 15, 10).unwrap();
        assert_eq!((plan.images, plan.files), (vec![0], vec![1]));
        assert!(oldest(&rows, &MediaUses::default(), &held, 31, 10).is_none());
    }

    #[test]
    fn pinned_pictures_emojis_and_ones_posted_again_are_not_the_oldest() {
        let mut pinned = row(1, Some("pinned"), None);
        pinned.pinned = true;
        let rows = [
            pinned,
            row(2, Some("sticker"), None),
            row(3, Some("again"), None),
            row(4, Some("old"), None),
            row(9, Some("again"), None),
        ];
        let uses = MediaUses {
            emojis: ["sticker".to_owned()].into(),
            ..MediaUses::default()
        };
        let held = sizes(&["pinned", "sticker", "again", "old"]);
        let first = oldest(&rows, &uses, &held, 5, 10).unwrap();
        assert_eq!(first.images, [3]);
        let both = oldest(&rows, &uses, &held, 20, 10).unwrap();
        assert_eq!(both.images, [3, 2, 4], "both messages showing it lose it");
        assert!(oldest(&rows, &uses, &held, 21, 10).is_none());
    }

    #[test]
    fn a_blob_something_else_shows_is_not_counted_as_freed() {
        let now = 40 * DAY_MS;
        let rows = [row(1, Some("a"), None), row(now - 1, Some("a"), None)];
        let uses = MediaUses::default();
        let scope = CleanupScope {
            image_days: Some(30),
            file_days: None,
        };
        let plan = older_than(&rows, &uses, scope, now);
        assert_eq!(plan.images, [0]);
        let (images, _) = unnamed_after(&rows, &uses, &plan, &HashSet::new(), now);
        assert!(images.is_empty());
    }
}
