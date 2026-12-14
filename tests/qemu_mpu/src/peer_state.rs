// Large zero-valid state for isolation, boot and RPC fixtures in domain zero.
pub struct PeerPrivate {
    pub bytes: [u8; 16 * 1024],
    pub sequence: u32,
}
