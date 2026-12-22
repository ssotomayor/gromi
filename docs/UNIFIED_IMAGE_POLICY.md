# Shared image policy and progressive viewer

Guilds and DMs show the same bounded preview and open the original in a
progressive viewer. The sender makes a derivative with `image-policy/` and
sends it with the original. In guilds the server stores both; in a DM the
thumbnail is encrypted and uploaded as its own blob before the original. The
original stays the highest-quality source, and a sender that supplies no
thumbnail gets the older path. For new DM uploads the sender omits a
derivative when its encoded size equals or exceeds the original. The
recipient then downloads the original once, generates the chat thumbnail
locally and reuses the encrypted cache when opening the viewer.

## Early DM previews (opt-in pilot)

Build both clients with the Rust feature `dm-preview-pilot` for the trial.
Standard builds, unknown peers and inbox lists without `gromi:dm-preview:1`
keep the existing delivery sequence. Only the latest signed inbox list counts.
Files, view-once pictures and pictures without a separate derivative skip the pilot.

After saving the encrypted preview URL, the sender can send an expiring
gift wrap containing a kind 24136 rumor. Its JSON carries the encrypted
original's hash, the separate preview descriptor, phase and timestamp in
milliseconds. The original key and caption stay with the final delivery.
The receiver matches the authenticated peer, protocol version and both
ciphertext hashes. A match links the resources but cannot prove visual similarity.

Only the open, accepted conversation displays live hints (up to four).
They expire after three minutes and never enter history or notifications.
Sender retries update the upload state. A failed upload keeps the thumbnail
until expiry. A receiver can separately retry downloading the thumbnail.
Cancelling removes it. The normal image message is authoritative even
when the hint is lost or expires. An open viewer follows that message in
place. Closing the viewer ends the upgrade.

Before enabling by default, compare a standard build with the pilot using
two accounts, identical large JPEG and transparent PNG inputs, and an
animated control. Repeat five times each with cold and warm caches on
normal and throttled uplinks. Record selection to first visible thumbnail,
upload completion, viewer latency, bytes, CPU, private commit and cache size.
Require earlier display on slow uploads, unchanged final bytes and ordering,
and no extra original downloads. Also test cancellation, offline recovery,
mixed versions and closing the viewer during upload.

| Area | Implementation |
|---|---|
| Shared engine | `image-policy/`; at most 640×480, never upscaled. JPEG quality 92; PNG keeps format and alpha. Input limits 10 MiB, 16 million pixels, 8192 per side, 128 MiB decoder allocation. Derivative up to 2 MiB |
| Color and animation | EXIF orientation applied to pixels; bounded RGB/GRAY ICC copied. GIF, APNG, WebP and AVIF keep the original. PNG with non-standard transfer/primaries or HDR metadata keeps the original, because the encoder cannot reproduce them |
| Guilds | `protocol/src/lib.rs`, `server/src/media.rs`, `server/src/gateway/connection.rs`, `client/src/net.rs`, `features/chat.rs`. `SendMessage.image_preview` is optional; the server validates and stores the thumbnail in `ImageMetadata.preview`. Older clients keep using the original |
| Server cache | Versioned sidecars inside `MediaStore`, counted in the quota. Sub-budget min(128 MiB, quota/8); evicts the oldest before refusing an upload of originals. A reference to the original protects its derivative from the sweep |
| Saturation | Two active server jobs, 16 admitted globally, up to eight per connection and 64 names per request. No slot: an empty answer, and the client retries after eight seconds. Blocking work runs off the socket |
| Client cache | `media_cache.rs`; preview and original keys share one LRU of 128 MiB / 2048 entries on desktop (64 MiB on Android) |
| DMs | `client/src/nostr/dm_image.rs`, `features/dm_images.rs`, `client/src/nostr/service.rs`, `state.rs`. The optional `preview-*` descriptor encrypts an independent thumbnail with AES-GCM and stays compatible with earlier events. No change to AES, NIP-17 or Blossom. Old thumbnails are ignored without deleting ciphertext or messages |
| Presentation | `features/image_attachment.rs`, `image_assets.rs`; CSS at most 320×240. Above DPR 2 the original is used |
| Progressive viewer | `features/image_viewer.rs`, `assets/image-viewer.js`, `image-viewer.css`. Opens on the thumbnail, then swaps the source keeping instance, zoom and scroll. A failure keeps the thumbnail and offers a retry; 30 s timeout; session and attempt identity discard late answers |

## Measure

On Windows: `scripts/measure-unified-images.cjs` (A/B, nine variants),
`summarize-unified-images.cjs`, `check-unified-images.cjs` (policy) and
`check-progressive-images.cjs` (viewer), with `tools/image-memory-probe`
(`--features unified-policy` / `progressive-viewer`). Output goes to
`target/image-reports/`.
