//! The live Pro DJ Link listener: binds the three link ports and folds every
//! datagram into a shared deck state. Best-effort throughout — a port already
//! taken (another link app, or no network) leaves that feed off instead of
//! failing the window, so `deadsh0w` opens with or without decks on the wire.

use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::deck::ProDJLink;

/// Start listening and return the deck state it feeds. The returned handle is
/// the same one the window's deck source reads; the listener lives as long as
/// the process.
pub fn spawn() -> Arc<Mutex<ProDJLink>> {
    let deck = Arc::new(Mutex::new(ProDJLink::new()));

    // Announce: keep-alive every 2s so the players address their status to us.
    if let Some(announce) = bind(50000) {
        let _ = announce.set_broadcast(true);
        let keep_alive = crate::prodjlink::keep_alive(4, "deadsh0w");
        std::thread::spawn(move || loop {
            let _ = announce.send_to(&keep_alive, "255.255.255.255:50000");
            std::thread::sleep(Duration::from_secs(2));
        });
    }

    // Beat + status: fold every datagram into the deck state.
    for port in [50001_u16, 50002] {
        let Some(sock) = bind(port) else { continue };
        let deck = Arc::clone(&deck);
        std::thread::spawn(move || read_forever(sock, deck));
    }

    deck
}

/// Bind a UDP port for reading, best-effort.
fn bind(port: u16) -> Option<UdpSocket> {
    UdpSocket::bind(("0.0.0.0", port)).ok()
}

/// Read datagrams and fold them into the deck state until the socket errors.
fn read_forever(sock: UdpSocket, deck: Arc<Mutex<ProDJLink>>) {
    let mut buf = [0u8; 2048];
    while let Ok(n) = sock.recv(&mut buf) {
        if let Ok(mut d) = deck.lock() {
            d.take_packet(&buf[..n]);
        }
    }
}

#[cfg(test)]
mod tests {

    use crate::prodjlink;

    #[test]
    fn keep_alive_is_a_link_packet_the_parser_reads_back() {
        let packet = prodjlink::keep_alive(4, "deadsh0w");
        let ka = prodjlink::parse_keep_alive(&packet).expect("parses");
        assert_eq!(ka.number, 4);
        assert_eq!(ka.name, "deadsh0w");
        assert_eq!(ka.kind(), prodjlink::Kind::Computer);
    }
}
