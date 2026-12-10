//! Length-prefixed `postcard` messages over QUIC streams.

use anyhow::{Context, Result, bail};
use iroh::endpoint::{RecvStream, SendStream};
use serde::{Serialize, de::DeserializeOwned};
use tokio::{sync::mpsc, task::JoinHandle};

/// Upper bound on a single message (a 4K keyframe fits comfortably).
pub const MAX_MESSAGE: usize = 32 * 1024 * 1024;

pub async fn write_msg<T: Serialize>(send: &mut SendStream, msg: &T) -> Result<()> {
    // Serialize after a length placeholder, so the body isn't copied again.
    let mut buf = postcard::to_extend(msg, vec![0u8; 4])?;
    let len = buf.len() - 4;
    if len > MAX_MESSAGE {
        bail!("message too large: {len} bytes");
    }
    buf[..4].copy_from_slice(&(len as u32).to_le_bytes());
    send.write_all(&buf).await.context("stream write")?;
    Ok(())
}

/// Reads one message; `Ok(None)` on a clean end of stream.
pub async fn read_msg<T: DeserializeOwned>(recv: &mut RecvStream) -> Result<Option<T>> {
    read_msg_max(recv, MAX_MESSAGE).await
}

/// [`read_msg`] with a smaller size limit, for messages from peers that
/// haven't authenticated yet (the buffer is allocated before it fills).
pub async fn read_msg_max<T: DeserializeOwned>(recv: &mut RecvStream, max: usize) -> Result<Option<T>> {
    let mut len = [0u8; 4];
    match recv.read_exact(&mut len).await {
        Ok(()) => {}
        Err(iroh::endpoint::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(e) => return Err(e).context("stream read"),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > max.min(MAX_MESSAGE) {
        bail!("peer sent oversized message: {len} bytes");
    }
    let mut body = vec![0u8; len];
    recv.read_exact(&mut body).await.context("stream read")?;
    Ok(Some(postcard::from_bytes(&body)?))
}

/// Reads a stream's messages on a task of its own, so a loop can wait for
/// them in `select!` next to other events. [`read_msg`] can't be used there:
/// it isn't cancel-safe, so a message half read when another branch wins
/// would be lost and the stream would fall out of step.
pub struct MsgReader<T> {
    rx: mpsc::Receiver<Result<Option<T>>>,
    task: JoinHandle<()>,
}

impl<T: DeserializeOwned + Send + 'static> MsgReader<T> {
    pub fn spawn(mut recv: RecvStream) -> Self {
        let (tx, rx) = mpsc::channel(16);
        let task = tokio::spawn(async move {
            loop {
                let msg = read_msg::<T>(&mut recv).await;
                let last = !matches!(msg, Ok(Some(_)));
                if tx.send(msg).await.is_err() || last {
                    break;
                }
            }
        });
        Self { rx, task }
    }

    /// The next message; `Ok(None)` once the stream has ended. Cancel-safe.
    pub async fn next(&mut self) -> Result<Option<T>> {
        self.rx.recv().await.unwrap_or(Ok(None))
    }
}

impl<T> Drop for MsgReader<T> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Like [`read_msg`] but treats end of stream as an error.
pub async fn expect_msg<T: DeserializeOwned>(recv: &mut RecvStream) -> Result<T> {
    read_msg(recv).await?.context("peer closed the stream")
}

/// [`expect_msg_max`] for a message that may carry optional extras after it
/// in the same frame (see `proto::HelloExtras`). Missing extras, or ones
/// that don't decode, read as the default; so do fields the sender is too
/// old to know.
pub async fn expect_msg_with_extras<T: DeserializeOwned, E: DeserializeOwned + Default>(
    recv: &mut RecvStream,
    max: usize,
) -> Result<(T, E)> {
    let mut len = [0u8; 4];
    recv.read_exact(&mut len).await.context("stream read")?;
    let len = u32::from_le_bytes(len) as usize;
    if len > max.min(MAX_MESSAGE) {
        bail!("peer sent oversized message: {len} bytes");
    }
    let mut body = vec![0u8; len];
    recv.read_exact(&mut body).await.context("stream read")?;
    decode_with_extras(&body)
}

fn decode_with_extras<T: DeserializeOwned, E: DeserializeOwned + Default>(body: &[u8]) -> Result<(T, E)> {
    let (msg, rest) = postcard::take_from_bytes::<T>(body)?;
    // An older peer's extras end before the fields added since: those read
    // as their defaults (postcard writes false, 0 and "empty" as a zero
    // byte), rather than the whole lot being thrown away.
    let extras = if rest.is_empty() {
        E::default()
    } else {
        let mut padded = rest.to_vec();
        padded.resize(rest.len() + 64, 0);
        postcard::from_bytes(&padded).unwrap_or_default()
    };
    Ok((msg, extras))
}

/// [`expect_msg`] with [`read_msg_max`]'s limit.
pub async fn expect_msg_max<T: DeserializeOwned>(recv: &mut RecvStream, max: usize) -> Result<T> {
    read_msg_max(recv, max).await?.context("peer closed the stream")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{HelloExtras, ViewerMsg};

    fn hello() -> ViewerMsg {
        ViewerMsg::Hello { version: 6, viewer_name: "viewer".into() }
    }

    #[test]
    fn hello_extras_stay_compatible_both_ways() {
        let extras = HelloExtras { chat_only: true, local_pointer: true, large_text: true };
        let with = postcard::to_stdvec(&(hello(), extras.clone())).unwrap();
        let without = postcard::to_stdvec(&hello()).unwrap();

        // A host that predates the extras reads just the Hello.
        let old: ViewerMsg = postcard::from_bytes(&with).unwrap();
        assert!(matches!(old, ViewerMsg::Hello { version: 6, .. }));

        // A current host reads them, and an older viewer's Hello as the default.
        let (msg, read) = decode_with_extras::<ViewerMsg, HelloExtras>(&with).unwrap();
        assert!(matches!(msg, ViewerMsg::Hello { .. }));
        assert_eq!(read, extras);
        let (_, read) = decode_with_extras::<ViewerMsg, HelloExtras>(&without).unwrap();
        assert_eq!(read, HelloExtras::default());

        // A viewer from before `local_pointer` sent one field: it still
        // counts, and the newer one reads as off.
        let mut older = without.clone();
        older.push(1);
        let (_, read) = decode_with_extras::<ViewerMsg, HelloExtras>(&older).unwrap();
        assert_eq!(read, HelloExtras { chat_only: true, local_pointer: false, large_text: false });

        // One from before `large_text` (0.43.2 and older) sent two: long
        // copied text isn't announced to it.
        let mut two = without.clone();
        two.extend([0, 1]);
        let (_, read) = decode_with_extras::<ViewerMsg, HelloExtras>(&two).unwrap();
        assert_eq!(read, HelloExtras { chat_only: false, local_pointer: true, large_text: false });

        // Unreadable extras fall back to the default rather than failing.
        let mut junk = without.clone();
        junk.push(7);
        let (_, read) = decode_with_extras::<ViewerMsg, HelloExtras>(&junk).unwrap();
        assert_eq!(read, HelloExtras::default());
    }

    #[test]
    fn host_extras_after_auth_ok_stay_compatible_both_ways() {
        use crate::proto::{Capabilities, HostExtras, HostMsg, SessionInfo};
        let ok = || HostMsg::AuthOk {
            confirm: [3; 32],
            session: SessionInfo {
                host_name: "host".into(),
                os: "Linux".into(),
                displays: Vec::new(),
                capabilities: Capabilities::default(),
            },
        };
        let extras = HostExtras { text_input: true, multi_display: true };
        let with = postcard::to_stdvec(&(ok(), extras.clone())).unwrap();
        // A viewer that predates them reads just the AuthOk.
        let old: HostMsg = postcard::from_bytes(&with).unwrap();
        assert!(matches!(old, HostMsg::AuthOk { confirm: [3, ..], .. }));
        let (_, read) = decode_with_extras::<HostMsg, HostExtras>(&with).unwrap();
        assert_eq!(read, extras);
        // An older host's AuthOk: none of them.
        let (_, read) = decode_with_extras::<HostMsg, HostExtras>(&postcard::to_stdvec(&ok()).unwrap()).unwrap();
        assert_eq!(read, HostExtras::default());
    }

    #[test]
    fn text_for_hosts_without_text_input_uses_us_keys() {
        use crate::proto::{InputEvent, us_keys_for_text};
        let key = |code: &str, down| InputEvent::Key { code: code.into(), down };
        assert_eq!(
            us_keys_for_text("a@"),
            [
                key("KeyA", true),
                key("KeyA", false),
                key("ShiftLeft", true),
                key("Digit2", true),
                key("Digit2", false),
                key("ShiftLeft", false),
            ]
        );
        // What a US keyboard can't type is left out.
        assert!(us_keys_for_text("é").is_empty());
    }
}
