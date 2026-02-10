use std::cell::RefCell;
use std::rc::Rc;

use crate::{Message, StateMachine, xor_checksum};

/// Log of payloads received by a [`Receiver`].
///
/// This is effectively a `Vec<Vec<u8>>` but is named for readability. It is
/// held inside an `Rc<RefCell<>>` so that tests can retain a shared handle to
/// observe state inside of the `Box<dyn StateMachine>` owned by the Simulator.
pub struct ReceivedData(Vec<Vec<u8>>);

impl Default for ReceivedData {
    fn default() -> Self {
        Self::new()
    }
}

impl ReceivedData {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn insert(&mut self, new_payload: Vec<u8>) {
        self.0.push(new_payload);
    }

    pub fn payloads(&self) -> &[Vec<u8>] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Collects [`Message::Data`] payloads into [`ReceivedData`], with
/// deduplication and in-order delivery.
///
/// Tracks the next expected sequence id. Duplicate messages (id < expected) are
/// acknowledged (in case our previous ACK has been lost) but not stored.
/// Out-of-order messages (id > expected) are rejected with an error.
pub struct Receiver {
    sender_name: String,
    received: Rc<RefCell<ReceivedData>>,
    next_expected_id: u64,
}

impl Receiver {
    /// Returns a shared handle to the received data and the Receiver itself.
    pub fn new(sender_name: impl Into<String>) -> (Rc<RefCell<ReceivedData>>, Self) {
        let received = Rc::new(RefCell::new(ReceivedData::new()));
        let handle = received.clone();
        (
            handle,
            Self {
                sender_name: sender_name.into(),
                received,
                next_expected_id: 0,
            },
        )
    }
}

impl StateMachine for Receiver {
    fn on_message(
        &mut self,
        msg: Message,
        _at_time: u64,
    ) -> anyhow::Result<Vec<(String, Message)>> {
        match msg {
            Message::Data { id, payload, checksum } => {
                if checksum != xor_checksum(&payload) {
                    // Corrupted message — silently drop. The sender will
                    // retransmit after its timeout expires.
                    return Ok(vec![]);
                }
                if id == self.next_expected_id {
                    self.received.borrow_mut().insert(payload);
                    self.next_expected_id += 1;
                    Ok(vec![(self.sender_name.clone(), Message::Ack { id })])
                } else if id < self.next_expected_id {
                    // Duplicate — already received. Re-ACK but don't store.
                    Ok(vec![(self.sender_name.clone(), Message::Ack { id })])
                } else {
                    anyhow::bail!(
                        "unexpected message id: got {id}, expected {}",
                        self.next_expected_id
                    )
                }
            }
            _ => Ok(vec![]),
        }
    }

    // The passage of time [`StateMachine::tick()`] doesn't matter for the
    // receiver — this guy only cares about receiving stuff.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message;

    fn data_msg(id: u64, payload: Vec<u8>) -> Message {
        let checksum = xor_checksum(&payload);
        Message::Data { id, payload, checksum }
    }

    #[test]
    fn duplicate_data_deduplication() {
        let (received, mut receiver) = Receiver::new("sender");

        // First delivery of id=0.
        let outgoing = receiver
            .on_message(data_msg(0, vec![10]), 0)
            .unwrap();
        assert_eq!(outgoing, vec![("sender".into(), Message::Ack { id: 0 })]);

        // Duplicate delivery of id=0 — re-ACKs but does not store.
        let outgoing = receiver
            .on_message(data_msg(0, vec![10]), 1)
            .unwrap();
        assert_eq!(outgoing, vec![("sender".into(), Message::Ack { id: 0 })]);

        let received = received.borrow();
        assert_eq!(received.len(), 1);
        assert_eq!(received.payloads(), &[vec![10]]);
    }

    #[test]
    fn corrupted_data_silently_dropped() {
        let (received, mut receiver) = Receiver::new("sender");

        let payload = vec![10, 20, 30];
        let bad_checksum = xor_checksum(&payload) ^ 0xFF;
        let outgoing = receiver
            .on_message(
                Message::Data { id: 0, payload, checksum: bad_checksum },
                0,
            )
            .unwrap();

        assert!(outgoing.is_empty());
        assert!(received.borrow().is_empty());
    }

    #[test]
    fn valid_data_accepted_after_corruption() {
        let (received, mut receiver) = Receiver::new("sender");

        // Corrupted message for id=0.
        let payload = vec![42];
        let outgoing = receiver
            .on_message(
                Message::Data {
                    id: 0,
                    payload: payload.clone(),
                    checksum: xor_checksum(&payload) ^ 1,
                },
                0,
            )
            .unwrap();
        assert!(outgoing.is_empty());

        // Correct retransmission for id=0.
        let outgoing = receiver
            .on_message(data_msg(0, payload), 1)
            .unwrap();
        assert_eq!(outgoing, vec![("sender".into(), Message::Ack { id: 0 })]);
        assert_eq!(received.borrow().payloads(), &[vec![42]]);
    }
}
