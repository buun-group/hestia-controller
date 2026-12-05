//! Moves one stream's bytes between a local connection and the frames of a session: what the connection says goes out
//! as data frames, and data frames for the stream are written to it. The app pumps its local TCP connections; the
//! daemon pumps the in-memory pipe its API serves.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::mux::{Frame, Kind, MAX_DATA};

/// A frame to send, and the gateway channel it goes on (the app has one; the daemon one per app).
pub type Outgoing = (u32, Frame);

/// Where a stream's incoming bytes go: each message is written to the connection; an empty one closes it for
/// writing.
pub type Inlet = UnboundedSender<Vec<u8>>;

/// Starts pumping `io` as stream `stream` on channel `channel`, sending what it reads to `out`, and answers where to
/// put what arrives for it. The tasks end when both directions have closed.
pub fn pump<S>(io: S, channel: u32, stream: u32, out: UnboundedSender<Outgoing>) -> Inlet
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (mut reader, writer) = tokio::io::split(io);
    let (inlet, arrivals) = unbounded_channel();
    tokio::spawn(async move {
        let mut buffer = vec![0_u8; MAX_DATA];
        loop {
            let read = reader.read(&mut buffer).await.unwrap_or(0);
            if read == 0 {
                let _ = out.send((channel, Frame { stream, kind: Kind::Close, data: Vec::new() }));
                return;
            }
            if out.send((channel, Frame { stream, kind: Kind::Data, data: buffer[..read].to_vec() })).is_err() {
                return;
            }
        }
    });
    tokio::spawn(write_all(writer, arrivals));
    inlet
}

/// Writes each arrival to `writer` until an empty one, or the sender goes, then closes it for writing.
async fn write_all<W: AsyncWrite + Unpin>(mut writer: W, mut arrivals: UnboundedReceiver<Vec<u8>>) {
    while let Some(bytes) = arrivals.recv().await {
        if bytes.is_empty() || writer.write_all(&bytes).await.is_err() {
            break;
        }
    }
    let _ = writer.shutdown().await;
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::mpsc::unbounded_channel;

    use super::pump;
    use crate::mux::Kind;

    #[tokio::test]
    async fn bytes_cross_both_ways() -> Result<(), std::io::Error> {
        let (local, mut far) = tokio::io::duplex(1024);
        let (out, mut sent) = unbounded_channel();
        let inlet = pump(local, 9, 3, out);
        far.write_all(b"ping").await?;
        let Some((channel, frame)) = sent.recv().await else { return Err(std::io::Error::other("nothing was sent")) };
        assert_eq!((channel, frame.stream, frame.kind, frame.data.as_slice()), (9, 3, Kind::Data, b"ping".as_slice()));
        let _ = inlet.send(b"pong".to_vec());
        let mut back = [0_u8; 4];
        far.read_exact(&mut back).await?;
        assert_eq!(&back, b"pong");
        drop(far);
        let Some((_, frame)) = sent.recv().await else { return Err(std::io::Error::other("no close was sent")) };
        assert_eq!(frame.kind, Kind::Close);
        Ok(())
    }
}
