pub mod receiver;
pub mod sender;
pub mod simulator;

pub use receiver::{ReceivedData, Receiver};
pub use sender::Sender;

/// A `Message` is the way of interacting with state machines, specifically
/// through [`StateMachine::on_message()`] that processes messages and
/// optionally produces new ones.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Message {
    /// Simulator → Sender: trigger for the [`Sender`] to send this payload to [`Receiver`].
    ///
    /// In the real world, this request could have come from an user API call.
    // TODO: Unclear to me whether this should be a `Message` (and thus general
    // over all state machines), or something that the simulator handles
    // explicitly by knowing that it's talking to a `Sender` implementation of
    // `StateMachine`.
    SendRequest { payload: Vec<u8> },
    /// Sender → Receiver: data in transit, tagged with a sequence id.
    ///
    /// The sequence id is used in conjunction with [`Message::Ack`] for reliable
    /// delivery. The [`checksum`](xor_checksum) allows the receiver to detect
    /// payload corruption in transit.
    Data { id: u64, payload: Vec<u8>, checksum: u8 },
    /// Receiver → Sender: acknowledgement that a message with the given id was
    /// received.
    Ack { id: u64 },
}

/// XOR-fold checksum: XOR all bytes of the payload into a single `u8`.
#[must_use]
pub fn xor_checksum(payload: &[u8]) -> u8 {
    payload.iter().fold(0u8, |acc, &b| acc ^ b)
}

/// Core abstraction for components in the simulation. Implementations react
/// to messages and the passage of time, producing outgoing messages routed
/// by the [`Simulator`](crate::simulator::Simulator).
pub trait StateMachine {
    /// Process an incoming message. The simulator transfers ownership of the
    /// message, avoiding unnecessary clones in implementations that need to
    /// store or forward the payload.
    fn on_message(&mut self, msg: Message, at_time: u64)
    -> anyhow::Result<Vec<(String, Message)>>;

    /// State machines optionally generate new messages triggered by the passing
    /// of time.
    ///
    /// An example is [`Sender`], which periodically retransmits messages that
    /// haven't been ACK'd yet.
    fn tick(&mut self, _at_time: u64) -> anyhow::Result<Vec<(String, Message)>> {
        Ok(vec![])
    }
}
