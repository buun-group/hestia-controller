//! A pretend SSH server for trying Hestia's terminal without a machine. Prints where it listens and its host key,
//! then serves until stopped. User `hestia`, password `secret`; never for real use.

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let fake = hestia_ssh::fake::start(None).await?;
    eprintln!("fake sshd on {} as {} / {}, host key {}", fake.address, hestia_ssh::fake::USER, hestia_ssh::fake::PASSWORD, fake.fingerprint);
    tokio::signal::ctrl_c().await
}
