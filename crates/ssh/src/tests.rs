//! Against the fake server: learning and pinning the host key, both logins, and a shell's whole life.

use super::*;
use crate::fake;

const SIZE: Size = Size { cols: 100, rows: 30 };

fn target(fake: &fake::Fake, login: Login, fingerprint: Option<String>) -> Target {
    Target { host: fake.address.ip().to_string(), port: fake.address.port(), user: fake::USER.to_owned(), login, fingerprint }
}

/// Everything the shell prints until `wanted` shows up.
async fn read_until(reader: &mut Reader, wanted: &str) -> String {
    let mut seen = String::new();
    while !seen.contains(wanted) {
        match reader.next().await {
            Output::Data(bytes) => seen.push_str(&String::from_utf8_lossy(&bytes)),
            Output::Closed(_) => break,
        }
    }
    seen
}

#[tokio::test]
async fn a_probe_learns_the_host_key_and_a_pin_must_match() -> Result<(), Box<dyn std::error::Error>> {
    let fake = fake::start(None).await?;
    let password = Login::Password(fake::PASSWORD.to_owned());
    assert_eq!(probe(&target(&fake, password.clone(), None)).await?, fake.fingerprint);
    assert_eq!(probe(&target(&fake, password.clone(), Some(fake.fingerprint.clone()))).await?, fake.fingerprint);
    let wrong = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_owned();
    assert!(matches!(probe(&target(&fake, password, Some(wrong))).await, Err(SshError::HostKeyChanged { .. })));
    assert!(matches!(probe(&target(&fake, Login::Password("nope".to_owned()), None)).await, Err(SshError::Refused { .. })));
    Ok(())
}

#[tokio::test]
async fn a_made_key_logs_in_once_its_public_half_is_allowed() -> Result<(), Box<dyn std::error::Error>> {
    let pair = new_key("hestia@test")?;
    assert!(pair.public.starts_with("ssh-ed25519 ") && pair.public.ends_with(" hestia@test"));
    assert_eq!(public_key(&pair.private)?, pair.public);
    let allowed = russh::keys::parse_public_key_base64(pair.public.split(' ').nth(1).unwrap_or_default())?;
    let fake = fake::start(Some(allowed)).await?;
    assert_eq!(probe(&target(&fake, Login::Key(pair.private.clone()), None)).await?, fake.fingerprint);
    let stranger = new_key("someone")?;
    assert!(matches!(probe(&target(&fake, Login::Key(stranger.private), None)).await, Err(SshError::Refused { .. })));
    assert!(matches!(probe(&target(&fake, Login::Key("not a key".to_owned()), None)).await, Err(SshError::BadKey(_))));
    Ok(())
}

#[tokio::test]
async fn a_shell_starts_at_its_size_takes_keys_resizes_and_ends() -> Result<(), Box<dyn std::error::Error>> {
    let fake = fake::start(None).await?;
    let shell = open(&target(&fake, Login::Password(fake::PASSWORD.to_owned()), Some(fake.fingerprint.clone())), SIZE).await?;
    let (mut reader, writer) = shell.split();
    assert!(read_until(&mut reader, fake::GREETING).await.contains("pty xterm-256color 100x30"));
    writer.send(b"ls\r").await?;
    assert!(read_until(&mut reader, "you typed ls").await.contains("you typed ls"));
    writer.resize(Size { cols: 80, rows: 24 }).await?;
    assert!(read_until(&mut reader, "size 80x24").await.contains("size 80x24"));
    writer.send(b"exit\r").await?;
    let mut end = reader.next().await;
    while let Output::Data(_) = end {
        end = reader.next().await;
    }
    assert_eq!(end, Output::Closed(Some(0)));
    writer.close().await;
    Ok(())
}

#[tokio::test]
async fn a_command_runs_and_its_output_is_cut_at_the_limit() -> Result<(), Box<dyn std::error::Error>> {
    let fake = fake::start(None).await?;
    let password = Login::Password(fake::PASSWORD.to_owned());
    let ran = run(&target(&fake, password.clone(), Some(fake.fingerprint.clone())), "uptime", 1024).await?;
    assert_eq!((ran.output.as_str(), ran.fingerprint.as_str()), ("ran uptime\n", fake.fingerprint.as_str()));
    assert_eq!(run(&target(&fake, password, None), "uptime", 3).await?.output, "ran");
    Ok(())
}

#[test]
fn fingerprints_compare_with_or_without_their_prefix() {
    assert!(same_fingerprint("SHA256:abc", " abc "));
    assert!(!same_fingerprint("SHA256:abc", "SHA256:abd"));
}

#[tokio::test]
async fn a_tunnel_carries_connections_to_the_far_side() -> Result<(), Box<dyn std::error::Error>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    // The service on the far side: answers each connection with what it was sent, upper-cased.
    let service = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let service_port = service.local_addr()?.port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = service.accept().await {
            tokio::spawn(async move {
                let mut buffer = [0u8; 64];
                if let Ok(read) = stream.read(&mut buffer).await {
                    let _ = stream.write_all(&buffer[..read].to_ascii_uppercase()).await;
                }
            });
        }
    });
    let fake = fake::start(None).await?;
    let pinned = target(&fake, Login::Password(fake::PASSWORD.to_owned()), Some(fake.fingerprint.clone()));
    let tunnel = forward(pinned, "127.0.0.1".to_owned(), service_port)?;
    // Two connections: the second reuses the kept login.
    for word in ["ping", "again"] {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", tunnel.port)).await?;
        stream.write_all(word.as_bytes()).await?;
        let mut answer = vec![0u8; word.len()];
        stream.read_exact(&mut answer).await?;
        assert_eq!(answer, word.to_ascii_uppercase().into_bytes());
    }
    Ok(())
}
