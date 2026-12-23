use std::io;
#[cfg(not(target_family = "wasm"))]
use std::io::SeekFrom;
#[cfg(not(target_family = "wasm"))]
use std::time::Duration;

#[cfg(not(target_family = "wasm"))]
#[cfg(any(test, any(feature = "ffi", feature = "ui")))]
use iroh::{Endpoint, RelayMode, endpoint::presets};
#[cfg(not(target_family = "wasm"))]
use iroh::{EndpointAddr, EndpointId, TransportAddr, endpoint::Connection};
use serde::{Deserialize, Serialize};
#[cfg(not(target_family = "wasm"))]
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
};

use crate::protocol::Id;
#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
use crate::quic::ClosingEndpoint;

#[cfg(not(target_family = "wasm"))]
const ALPN: &[u8] = b"gromi/dm-file/2";
pub const INVITATION_LABEL: &str = "Direct file transfer";
#[cfg(not(target_family = "wasm"))]
const BLOCK_BYTES: usize = 1024 * 1024;
/// Every version's invitations start so; only v2 is accepted, but an older one still reads as a label.
const INVITE_FAMILY: &str = "gromi-file-transfer/";
const INVITE_PREFIX: &str = "gromi-file-transfer/v2:";
const MAX_INVITE_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub id: Id,
    pub bytes: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invitation {
    pub offer: Offer,
    pub name: String,
    #[cfg(not(target_family = "wasm"))]
    pub endpoint: EndpointAddr,
    /// A page dials nobody (#731), but an invitation still has to parse to be shown.
    #[cfg(target_family = "wasm")]
    endpoint: serde_json::Value,
}

impl Invitation {
    pub fn display_text(message: &str) -> &str {
        if message.starts_with(INVITE_FAMILY) {
            INVITATION_LABEL
        } else {
            message
        }
    }

    pub fn to_message(&self) -> io::Result<String> {
        let json = serde_json::to_string(self).map_err(io::Error::other)?;
        let message = format!("{INVITE_PREFIX}{json}");
        if Self::from_message(&message).is_none() {
            return Err(invalid("invalid file transfer invitation"));
        }
        Ok(message)
    }

    pub fn from_message(message: &str) -> Option<Self> {
        if message.len() > MAX_INVITE_BYTES {
            return None;
        }
        let json = message.strip_prefix(INVITE_PREFIX)?;
        let mut invitation: Self = serde_json::from_str(json).ok()?;
        if invitation.offer.id.is_nil()
            || invitation.name.is_empty()
            || invitation.name.len() > 255
            || matches!(invitation.name.as_str(), "." | "..")
            || invitation.name.ends_with([' ', '.'])
            || invitation
                .name
                .chars()
                .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
        {
            return None;
        }
        invitation.keep_dialable().then_some(invitation)
    }

    /// Whether an address worth dialling is left once the others are dropped.
    #[cfg(not(target_family = "wasm"))]
    fn keep_dialable(&mut self) -> bool {
        if self.endpoint.addrs.len() > 16 {
            return false;
        }
        let relays = iroh::defaults::prod::default_relay_map();
        self.endpoint.addrs.retain(|addr| match addr {
            TransportAddr::Relay(url) => relays.contains(url),
            TransportAddr::Ip(addr) => {
                let ip = addr.ip().to_canonical();
                addr.port() != 0 && !ip.is_unspecified() && !ip.is_multicast() && !ip.is_loopback()
            }
            _ => false,
        });
        !self.endpoint.addrs.is_empty()
    }

    #[cfg(target_family = "wasm")]
    fn keep_dialable(&mut self) -> bool {
        !self.endpoint.is_null()
    }
}

#[cfg(not(target_family = "wasm"))]
impl Offer {
    pub async fn from_file(id: Id, file: &File) -> io::Result<Self> {
        let metadata = file.metadata().await?;
        if !metadata.is_file() {
            return Err(invalid("the selected item is not a regular file"));
        }
        Ok(Self {
            id,
            bytes: metadata.len(),
        })
    }
}

#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
async fn endpoint() -> io::Result<ClosingEndpoint> {
    Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Default)
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await
        .map(ClosingEndpoint::new)
        .map_err(|error| io::Error::new(io::ErrorKind::AddrNotAvailable, error))
}

#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
pub(crate) async fn prepare_invitation(
    offer: Offer,
    name: String,
) -> io::Result<(ClosingEndpoint, String)> {
    let endpoint = endpoint().await?;
    // The DM contains a snapshot of the routes. A relay learned later cannot update it.
    if gromi_rt::time::timeout(Duration::from_secs(12), endpoint.online())
        .await
        .is_err()
    {
        tracing::debug!("file transfer relay unavailable, trying direct routes");
    }
    let invitation = Invitation {
        offer,
        name,
        endpoint: endpoint.addr(),
    };
    let text = invitation
        .to_message()
        .map_err(|_| io::ErrorKind::AddrNotAvailable)?;
    Ok((endpoint, text))
}

#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
pub(crate) fn transfer_error(kind: io::ErrorKind) -> &'static str {
    use io::ErrorKind::*;
    match kind {
        AddrNotAvailable => "Could not start the transfer. Check your connection and try again.",
        TimedOut | ConnectionRefused => {
            "Could not reach the sender after 3 attempts. Ask them to keep Gromi open and resend the file."
        }
        UnexpectedEof | BrokenPipe | ConnectionReset | ConnectionAborted | NotConnected
        | Interrupted => {
            "The transfer was interrupted after 3 attempts. Try accepting again to resume."
        }
        InvalidData => "File verification failed. Start a new transfer.",
        PermissionDenied => "Access denied. Check file permissions and try again.",
        StorageFull => "Not enough space. Free up storage and try again.",
        AlreadyExists => "Choose a new destination for this file.",
        NotFound => "File or folder not found. Choose it again.",
        _ => "Could not read or save the file. Check storage and permissions.",
    }
}

#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
pub(crate) async fn serve(
    endpoint: &Endpoint,
    offer: Offer,
    source: &mut File,
    mut progress: impl FnMut(u64),
    mut waiting: impl FnMut(),
) -> io::Result<()> {
    let expired = || io::Error::other("The invitation expired. Send the file again.");
    let mut deadline = gromi_rt::time::Instant::now() + Duration::from_secs(600);
    loop {
        let incoming = gromi_rt::time::timeout_at(deadline, endpoint.accept())
            .await
            .map_err(|_| expired())?
            .ok_or_else(|| io::Error::other(transfer_error(io::ErrorKind::AddrNotAvailable)))?;
        let connection = match gromi_rt::time::timeout_at(deadline, incoming)
            .await
            .map_err(|_| expired())?
        {
            Ok(connection) => connection,
            Err(error) => {
                tracing::debug!(%error, "file transfer connection failed");
                continue;
            }
        };
        let mut authorized = false;
        let result = send(&connection, offer, source, |bytes| {
            authorized = true;
            progress(bytes);
        })
        .await;
        if authorized {
            deadline = gromi_rt::time::Instant::now() + Duration::from_secs(600);
        }
        match result {
            Ok(()) => return Ok(()),
            Err(error) if authorized && !retryable(error.kind()) => {
                return Err(io::Error::other(transfer_error(error.kind())));
            }
            Err(error) if gromi_rt::time::Instant::now() < deadline => {
                waiting();
                tracing::debug!(%error, "file transfer may be resumed");
            }
            Err(_) => return Err(expired()),
        }
    }
}

#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
pub(crate) async fn receive_file(
    invite: &Invitation,
    file: &mut File,
    mut progress: impl FnMut(u64),
    retrying: impl FnMut(),
) -> io::Result<()> {
    retry_download(
        async || {
            file.flush().await?;
            receive_once(invite, file, &mut progress).await
        },
        retrying,
    )
    .await
}

#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
fn retryable(kind: io::ErrorKind) -> bool {
    use io::ErrorKind::*;
    matches!(
        kind,
        TimedOut
            | NotConnected
            | ConnectionRefused
            | BrokenPipe
            | ConnectionReset
            | ConnectionAborted
            | UnexpectedEof
            | Interrupted
            | AddrNotAvailable
    )
}

#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
async fn retry_download(
    mut attempt: impl AsyncFnMut() -> io::Result<()>,
    mut retrying: impl FnMut(),
) -> io::Result<()> {
    let mut delays = [2, 5].into_iter();
    loop {
        let Err(error) = attempt().await else {
            return Ok(());
        };
        if !retryable(error.kind()) {
            return Err(error);
        }
        let Some(seconds) = delays.next() else {
            return Err(error);
        };
        tracing::debug!(kind = ?error.kind(), seconds, "retrying direct download");
        retrying();
        gromi_rt::time::sleep(Duration::from_secs(seconds)).await;
    }
}

#[cfg(not(target_family = "wasm"))]
#[cfg(any(feature = "ffi", feature = "ui"))]
async fn receive_once(
    invite: &Invitation,
    file: &mut File,
    progress: impl FnMut(u64),
) -> io::Result<()> {
    let length = file.metadata().await?.len();
    let block = BLOCK_BYTES as u64;
    if length < invite.offer.bytes && !length.is_multiple_of(block) {
        file.set_len(length - length % block).await?;
    }
    let endpoint = endpoint().await?;
    let connection = gromi_rt::time::timeout(
        Duration::from_secs(20),
        endpoint.connect(invite.endpoint.clone(), ALPN),
    )
    .await
    .map_err(|_| io::ErrorKind::TimedOut)?
    .map_err(|error| io::Error::new(io::ErrorKind::ConnectionRefused, error))?;
    let result = receive(
        &connection,
        invite.endpoint.id,
        invite.offer,
        file,
        progress,
    )
    .await;
    endpoint.close().await;
    result
}

#[cfg(not(target_family = "wasm"))]
pub async fn send(
    connection: &Connection,
    offer: Offer,
    source: &mut File,
    progress: impl FnMut(u64),
) -> io::Result<()> {
    check_protocol(connection)?;
    let (send, recv) = gromi_rt::time::timeout(Duration::from_secs(15), connection.accept_bi())
        .await?
        .map_err(io::Error::other)?;
    send_stream(&mut tokio::io::join(recv, send), offer, source, progress).await
}

#[cfg(not(target_family = "wasm"))]
pub async fn receive(
    connection: &Connection,
    sender: EndpointId,
    offer: Offer,
    partial: &mut File,
    progress: impl FnMut(u64),
) -> io::Result<()> {
    check_protocol(connection)?;
    if connection.remote_id() != sender {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "connection does not match the file transfer sender",
        ));
    }
    let (send, recv) = connection
        .open_bi()
        .await
        .map_err(|error| io::Error::new(io::ErrorKind::ConnectionAborted, error))?;
    receive_stream(&mut tokio::io::join(recv, send), offer, partial, progress).await
}

#[cfg(not(target_family = "wasm"))]
fn check_protocol(connection: &Connection) -> io::Result<()> {
    if connection.alpn() != ALPN {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "connection does not use the file transfer protocol",
        ));
    }
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
async fn send_stream(
    stream: &mut (impl AsyncReadExt + AsyncWriteExt + Unpin),
    offer: Offer,
    source: &mut File,
    mut progress: impl FnMut(u64),
) -> io::Result<()> {
    let mut id = [0; 16];
    let mut prefix = [0; 32];
    let offset = gromi_rt::time::timeout(Duration::from_secs(15), async {
        stream.read_exact(&mut id).await?;
        let offset = stream.read_u64().await?;
        stream.read_exact(&mut prefix).await?;
        Ok::<_, io::Error>(offset)
    })
    .await??;
    // The recipient's endpoint is ephemeral; only someone with the encrypted offer has this ID.
    let metadata = source.metadata().await?;
    if id != *offer.id.as_bytes() {
        return Err(invalid("unknown transfer"));
    }
    if offset > offer.bytes || metadata.len() != offer.bytes {
        stream.write_u8(0).await?;
        stream.shutdown().await?;
        return Err(invalid(
            "the file or the resume request does not match the offer",
        ));
    }

    let mut block = vec![0; BLOCK_BYTES];
    let mut hash = hash_prefix(source, offset, &mut block).await?;
    if hash.finalize().as_bytes() != &prefix {
        stream.write_u8(0).await?;
        stream.shutdown().await?;
        return Err(invalid("the partial file does not match the sender's copy"));
    }
    stream.write_u8(1).await?;
    progress(offset);
    let mut remaining = offer.bytes - offset;
    let mut next = vec![0; BLOCK_BYTES];
    let mut count = read_block(source, remaining, &mut block).await?;
    while count != 0 {
        remaining -= count as u64;
        let current = &block[..count];
        hash.update(current);
        (count, ()) = tokio::try_join!(
            read_block(source, remaining, &mut next),
            write_block(stream, current)
        )?;
        progress(offer.bytes - remaining);
        std::mem::swap(&mut block, &mut next);
    }
    let after = source.metadata().await?;
    if after.len() != metadata.len() || after.modified()? != metadata.modified()? {
        return Err(invalid("the source file changed during the transfer"));
    }
    stream.write_all(hash.finalize().as_bytes()).await?;
    if stream.read_u8().await? != 1 {
        return Err(invalid("the receiver did not verify the file"));
    }
    stream.shutdown().await
}

#[cfg(not(target_family = "wasm"))]
async fn receive_stream(
    stream: &mut (impl AsyncReadExt + AsyncWriteExt + Unpin),
    offer: Offer,
    partial: &mut File,
    mut progress: impl FnMut(u64),
) -> io::Result<()> {
    let offset = partial.metadata().await?.len();
    if offset > offer.bytes {
        return Err(invalid("the partial file is larger than the offer"));
    }
    let mut block = vec![0; BLOCK_BYTES];
    let mut hash = hash_prefix(partial, offset, &mut block).await?;
    stream.write_all(offer.id.as_bytes()).await?;
    stream.write_u64(offset).await?;
    stream.write_all(hash.finalize().as_bytes()).await?;
    if stream.read_u8().await? != 1 {
        return Err(invalid("the sender refused the resume request"));
    }
    progress(offset);

    let mut remaining = offer.bytes - offset;
    let mut next = vec![0; BLOCK_BYTES];
    let mut count = read_verified_block(stream, remaining, &mut block).await?;
    while count != 0 {
        remaining -= count as u64;
        let current = &block[..count];
        hash.update(current);
        // Keep writing the verified block if the next network read is interrupted.
        let (read, ()) = tokio::try_join!(
            async { Ok::<_, io::Error>(read_verified_block(stream, remaining, &mut next).await) },
            partial.write_all(current)
        )?;
        progress(offer.bytes - remaining);
        match read {
            Ok(count_read) => count = count_read,
            Err(error) => {
                partial.flush().await?;
                return Err(error);
            }
        }
        std::mem::swap(&mut block, &mut next);
    }
    let mut expected = [0; 32];
    if let Err(error) = stream.read_exact(&mut expected).await {
        partial.flush().await?;
        return Err(error);
    }
    if hash.finalize().as_bytes() != &expected {
        partial.set_len(offset).await?;
        return Err(invalid("the downloaded file does not match the offer"));
    }
    partial.sync_all().await?;
    stream.write_u8(1).await?;
    stream.shutdown().await
}

#[cfg(not(target_family = "wasm"))]
async fn write_block(writer: &mut (impl AsyncWriteExt + Unpin), bytes: &[u8]) -> io::Result<()> {
    writer.write_all(blake3::hash(bytes).as_bytes()).await?;
    writer.write_all(bytes).await
}

#[cfg(not(target_family = "wasm"))]
async fn read_verified_block(
    reader: &mut (impl AsyncReadExt + Unpin),
    remaining: u64,
    block: &mut [u8],
) -> io::Result<usize> {
    if remaining == 0 {
        return Ok(0);
    }
    let mut expected = [0; 32];
    reader.read_exact(&mut expected).await?;
    let count = read_block(reader, remaining, block).await?;
    if blake3::hash(&block[..count]).as_bytes() != &expected {
        return Err(invalid("a received block failed verification"));
    }
    Ok(count)
}

#[cfg(not(target_family = "wasm"))]
async fn hash_prefix(
    file: &mut File,
    mut remaining: u64,
    block: &mut [u8],
) -> io::Result<blake3::Hasher> {
    file.seek(SeekFrom::Start(0)).await?;
    let mut hash = blake3::Hasher::new();
    while remaining != 0 {
        let count = read_block(file, remaining, block).await?;
        hash.update(&block[..count]);
        remaining -= count as u64;
    }
    Ok(hash)
}

#[cfg(not(target_family = "wasm"))]
async fn read_block(
    reader: &mut (impl AsyncReadExt + Unpin),
    remaining: u64,
    block: &mut [u8],
) -> io::Result<usize> {
    let count = remaining.min(block.len() as u64) as usize;
    reader.read_exact(&mut block[..count]).await?;
    Ok(count)
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(not(target_family = "wasm"))]
#[cfg(test)]
mod tests {
    use super::*;
    use tokio::fs::{self, OpenOptions};

    #[cfg(any(feature = "ffi", feature = "ui"))]
    #[tokio::test]
    async fn reconnect_resumes_from_the_last_verified_block() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("received");
        let mut partial = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .await
            .unwrap();
        let data = vec![0x52; BLOCK_BYTES + 10];
        let offer = Offer {
            id: Id::new_v4(),
            bytes: data.len() as u64,
        };
        let mut requests = Vec::new();
        let mut retries = 0;
        retry_download(
            async || {
                let (mut sender, mut receiver) = tokio::io::duplex(4096);
                let (_, result) = tokio::join!(
                    async {
                        let mut request = [0; 56];
                        sender.read_exact(&mut request).await.unwrap();
                        let offset =
                            u64::from_be_bytes(request[16..24].try_into().unwrap()) as usize;
                        requests.push(offset);
                        assert_eq!(&request[24..], blake3::hash(&data[..offset]).as_bytes());
                        sender.write_u8(1).await.unwrap();
                        if requests.len() == 1 {
                            write_block(&mut sender, &data[..BLOCK_BYTES])
                                .await
                                .unwrap();
                            sender.shutdown().await.unwrap();
                        } else {
                            write_block(&mut sender, &data[offset..]).await.unwrap();
                            sender
                                .write_all(blake3::hash(&data).as_bytes())
                                .await
                                .unwrap();
                            assert_eq!(sender.read_u8().await.unwrap(), 1);
                        }
                    },
                    receive_stream(&mut receiver, offer, &mut partial, |_| {})
                );
                result
            },
            || retries += 1,
        )
        .await
        .unwrap();
        assert_eq!(retries, 1);
        assert_eq!(requests, [0, BLOCK_BYTES]);
        assert_eq!(fs::read(path).await.unwrap(), data);
    }

    #[cfg(any(feature = "ffi", feature = "ui"))]
    #[tokio::test]
    async fn permanent_failures_are_not_retried() {
        use io::ErrorKind::*;
        for kind in [InvalidData, PermissionDenied, StorageFull, AlreadyExists] {
            let error = retry_download(
                async || Err(kind.into()),
                || panic!("permanent error retried"),
            )
            .await
            .unwrap_err();
            assert_eq!(error.kind(), kind);
            assert_ne!(transfer_error(error.kind()), transfer_error(TimedOut));
        }
    }

    #[cfg(any(feature = "ffi", feature = "ui"))]
    #[tokio::test]
    async fn network_failures_stop_after_three_attempts() {
        let mut errors = [
            io::ErrorKind::NotConnected,
            io::ErrorKind::UnexpectedEof,
            io::ErrorKind::ConnectionReset,
        ]
        .into_iter();
        let mut retries = 0;
        let error = retry_download(async || Err(errors.next().unwrap().into()), || retries += 1)
            .await
            .unwrap_err();
        assert_eq!(retries, 2);
        assert_eq!(error.kind(), io::ErrorKind::ConnectionReset);
        assert!(transfer_error(error.kind()).contains("resume"));
    }

    #[test]
    fn invitation_checks_names_and_removes_localhost_routes() {
        let endpoint = EndpointAddr::new(iroh::SecretKey::generate().public())
            .with_ip_addr("192.0.2.1:12000".parse().unwrap())
            .with_ip_addr("127.0.0.1:12000".parse().unwrap());
        let mut invite = Invitation {
            offer: Offer {
                id: Id::new_v4(),
                bytes: 123,
            },
            name: "report.pdf".into(),
            endpoint,
        };
        let message = invite.to_message().unwrap();
        let received = Invitation::from_message(&message).unwrap();
        assert_eq!(Invitation::display_text(&message), INVITATION_LABEL);
        assert_eq!(received.offer, invite.offer);
        assert_eq!(received.endpoint.addrs.len(), 1);
        let older = message.replacen(INVITE_PREFIX, "gromi-file-transfer/v1:", 1);
        assert!(
            Invitation::from_message(&older).is_none(),
            "an older invitation is not accepted"
        );
        assert_eq!(
            Invitation::display_text(&older),
            INVITATION_LABEL,
            "but still reads as one, not as its JSON"
        );
        assert_eq!(Invitation::display_text("ordinary DM"), "ordinary DM");
        invite.name = "../report.pdf".into();
        assert!(invite.to_message().is_err());
    }

    #[tokio::test]
    async fn resumes_a_partial_file_over_iroh() {
        gromi_rt::time::timeout(std::time::Duration::from_secs(15), async {
            let dir = tempfile::tempdir().unwrap();
            let mut payload = vec![0x5a; BLOCK_BYTES];
            if std::env::var_os("GROMI_DM_TRANSFER_BENCH").is_some() {
                payload.resize(128 * BLOCK_BYTES, 0x7c);
            }
            payload.extend(0..73);
            let original = dir.path().join("original");
            let partial_path = dir.path().join("download.part");
            fs::write(&original, &payload).await.unwrap();
            fs::write(&partial_path, &payload[..BLOCK_BYTES])
                .await
                .unwrap();
            let mut source = File::open(original).await.unwrap();
            let mut partial = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&partial_path)
                .await
                .unwrap();
            let offer = Offer::from_file(Id::new_v4(), &source).await.unwrap();
            let alpn = ALPN;
            let sender = Endpoint::builder(presets::Minimal)
                .relay_mode(RelayMode::Disabled)
                .alpns(vec![alpn.to_vec()])
                .bind()
                .await
                .unwrap();
            let receiver = Endpoint::builder(presets::Minimal)
                .relay_mode(RelayMode::Disabled)
                .bind()
                .await
                .unwrap();
            let (incoming, outgoing) = tokio::join!(
                async { sender.accept().await.unwrap().await.unwrap() },
                receiver.connect(sender.addr(), alpn)
            );
            let outgoing = outgoing.unwrap();
            assert_eq!(
                receive(&outgoing, receiver.id(), offer, &mut partial, |_| {})
                    .await
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::PermissionDenied
            );
            let started = gromi_rt::clock::Instant::now();
            let mut progress = Vec::new();
            let (sent, received) = tokio::join!(
                send(&incoming, offer, &mut source, |_| {}),
                receive(&outgoing, sender.id(), offer, &mut partial, |bytes| {
                    progress.push(bytes)
                })
            );
            sent.unwrap();
            received.unwrap();
            assert_eq!(progress.first(), Some(&(BLOCK_BYTES as u64)));
            assert_eq!(progress.last(), Some(&offer.bytes));
            eprintln!(
                "Transfer: {:.1} MiB/s",
                (payload.len() - BLOCK_BYTES) as f64
                    / BLOCK_BYTES as f64
                    / started.elapsed().as_secs_f64()
            );
            assert_eq!(fs::read(partial_path).await.unwrap(), payload);
            tokio::join!(sender.close(), receiver.close());
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_cut_mid_block_leaves_only_the_verified_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("partial");
        let mut partial = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .await
            .unwrap();
        let block = vec![0x23; BLOCK_BYTES];
        let offer = Offer {
            id: Id::new_v4(),
            bytes: BLOCK_BYTES as u64 + 3,
        };
        let (mut sender, mut receiver) = tokio::io::duplex(4096);
        let (_, result) = tokio::join!(
            async {
                let mut request = [0; 56];
                sender.read_exact(&mut request).await.unwrap();
                sender.write_u8(1).await.unwrap();
                sender
                    .write_all(blake3::hash(&block).as_bytes())
                    .await
                    .unwrap();
                sender.write_all(&block).await.unwrap();
                sender
                    .write_all(blake3::hash(b"end").as_bytes())
                    .await
                    .unwrap();
                sender.write_all(b"en").await.unwrap();
                sender.shutdown().await.unwrap();
            },
            receive_stream(&mut receiver, offer, &mut partial, |_| {})
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        let saved = fs::read(path).await.unwrap();
        assert_eq!(saved.len(), block.len());
        assert!(
            saved == block,
            "the saved prefix must match the verified block"
        );
    }
}
