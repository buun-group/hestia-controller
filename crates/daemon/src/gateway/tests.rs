//! The gateway's refusals: which first byte opens which handshake, a link code spent by wrong guesses or by use, and a
//! stream that opens only on a link the hub holds.

use std::time::Instant;

use hestia_proto::gateway::{MODE_LINKED, MODE_LINKING, MODE_PAIRED, MODE_PAIRING};
use tokio::sync::mpsc::unbounded_channel;

use super::admit::Mode;
use super::{CODE_LIFE, CODE_TRIES, Gateway, Pending};

/// The connection a test link code links.
const DESK: &str = "desk";

fn with_link_code(gateway: &Gateway) {
    let pending = Pending { code: "ABCD1234".to_owned(), until: Instant::now() + CODE_LIFE, tries: 0 };
    gateway.with(|inner| inner.link_code = Some((pending, DESK.to_owned())));
}

#[test]
fn no_code_in_force_means_no_pairing_and_no_linking() {
    let gateway = Gateway::default();
    assert!(Mode::of(MODE_PAIRING, &gateway).is_none());
    assert!(Mode::of(MODE_LINKING, &gateway).is_none());
    assert!(Mode::of(0xff, &gateway).is_none(), "a byte that names no mode is refused");
    assert!(matches!(Mode::of(MODE_PAIRED, &gateway), Some((Mode::Paired, None))));
    assert!(matches!(Mode::of(MODE_LINKED, &gateway), Some((Mode::Linked, None))));
}

#[test]
fn a_link_code_links_only_the_machine_it_was_made_for() {
    let gateway = Gateway::default();
    with_link_code(&gateway);
    let mode = Mode::of(MODE_LINKING, &gateway);
    assert!(matches!(&mode, Some((Mode::Linking(connection), Some(code))) if connection == DESK && code == "ABCD1234"));
    assert!(Mode::of(MODE_PAIRING, &gateway).is_none(), "a link code is not a pairing code");
}

#[test]
fn wrong_guesses_spend_a_link_code() {
    let gateway = Gateway::default();
    with_link_code(&gateway);
    for _ in 0..CODE_TRIES {
        assert!(gateway.link_code().is_some());
        Mode::Linking(DESK.to_owned()).failed(&gateway);
    }
    assert!(gateway.link_code().is_none(), "after {CODE_TRIES} wrong handshakes the code is spent");
}

#[test]
fn a_link_code_works_once() {
    let gateway = Gateway::default();
    with_link_code(&gateway);
    gateway.link_code_used();
    assert!(Mode::of(MODE_LINKING, &gateway).is_none());
}

#[test]
fn an_expired_link_code_is_refused() {
    let gateway = Gateway::default();
    let pending = Pending { code: "ABCD1234".to_owned(), until: Instant::now(), tries: 0 };
    gateway.with(|inner| inner.link_code = Some((pending, DESK.to_owned())));
    assert!(gateway.link_code().is_none());
}

#[tokio::test]
async fn a_stream_opens_only_while_the_hub_holds_the_link() {
    let gateway = Gateway::default();
    assert!(gateway.open_link(DESK).is_none(), "no link, no stream");
    let (hub, mut opened) = unbounded_channel();
    gateway.link_up(DESK.to_owned(), 7, hub);
    assert!(gateway.link_online(DESK));
    assert!(gateway.open_link("another").is_none(), "a link reaches only its own machine");
    assert!(gateway.open_link(DESK).is_some());
    assert!(matches!(opened.recv().await, Some((7, _))), "the hub is handed the stream on the link's channel");
    gateway.link_down(7);
    assert!(gateway.open_link(DESK).is_none(), "once the link is down, nothing opens");
    gateway.link_up(DESK.to_owned(), 8, unbounded_channel().0);
    gateway.links_down();
    assert!(!gateway.link_online(DESK), "the socket going away closes every link");
}
