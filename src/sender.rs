use std::collections::VecDeque;

use crate::{Message, StateMachine, xor_checksum};

enum State {
    Idle,
    WaitingAck {
        /// The id we expect to receive an [`Message::Ack`] for.
        id: u64,
        /// The payload of the last sent message. The payload is stored to allow
        /// for retransmissions.
        payload: Vec<u8>,
        /// The logical timestamp when [`Sender`] has sent its last message.
        /// Used to determine whether retransmission is needed.
        last_sent_at: u64,
    },
}

/// Sends data to the [`Receiver`](crate::Receiver) using a stop-and-wait
/// protocol with an unbounded send buffer.
///
/// On receiving a [`Message::SendRequest`], if the sender is idle, it assigns
/// a sequential id and forwards the payload as [`Message::Data`] to the
/// receiver. If a message is already in-flight, the payload is buffered. When
/// an ACK arrives for the in-flight message, the next buffered payload (if any)
/// is assigned an id and sent immediately.
///
/// On [`tick`](StateMachine::tick), retransmits the in-flight message if
/// `retransmit_timeout` logical time units have elapsed since the last send.
pub struct Sender {
    receiver_name: String,
    /// How many logical time units to wait before retransmitting an
    /// unacknowledged message.
    retransmit_timeout: u64,
    state: State,
    next_message_id: u64,
    message_buffer: VecDeque<Vec<u8>>,
}

impl Sender {
    pub fn new(receiver_name: impl Into<String>, retransmit_timeout: u64) -> Self {
        Self {
            receiver_name: receiver_name.into(),
            retransmit_timeout,
            state: State::Idle,
            next_message_id: 0,
            message_buffer: VecDeque::new(),
        }
    }
}

impl StateMachine for Sender {
    fn on_message(&mut self, msg: Message, at_time: u64) -> anyhow::Result<Vec<(String, Message)>> {
        match (&self.state, msg) {
            (State::Idle, Message::SendRequest { payload }) => {
                let id = self.next_message_id;
                self.next_message_id += 1;
                let checksum = xor_checksum(&payload);
                let outgoing_payload = payload.clone();
                self.state = State::WaitingAck {
                    id,
                    payload,
                    last_sent_at: at_time,
                };
                Ok(vec![(
                    self.receiver_name.clone(),
                    Message::Data {
                        id,
                        payload: outgoing_payload,
                        checksum,
                    },
                )])
            }
            (State::Idle, Message::Ack { id }) => {
                anyhow::bail!("unexpected ack: received id={id}, but no message is in flight")
            }
            (State::WaitingAck { .. }, Message::SendRequest { payload }) => {
                self.message_buffer.push_back(payload);
                Ok(vec![])
            }
            (State::WaitingAck { id: in_flight, .. }, Message::Ack { id }) if id == *in_flight => {
                // After receiving the expected ACK, we're free to send the next message in our buffer.
                if let Some(payload) = self.message_buffer.pop_front() {
                    let id = self.next_message_id;
                    self.next_message_id += 1;
                    let checksum = xor_checksum(&payload);
                    let outgoing_payload = payload.clone();
                    self.state = State::WaitingAck {
                        id,
                        payload,
                        last_sent_at: at_time,
                    };
                    Ok(vec![(
                        self.receiver_name.clone(),
                        Message::Data {
                            id,
                            payload: outgoing_payload,
                            checksum,
                        },
                    )])
                } else {
                    self.state = State::Idle;
                    Ok(vec![])
                }
            }
            // Stale ACK (id doesn't match in-flight message). This can happen
            // when a duplicate ACK arrives after we've already advanced to the
            // next message. Silently ignored rather than treated as an error,
            // since it's a normal consequence of duplicate/reordered delivery.
            _ => Ok(vec![]),
        }
    }

    fn tick(&mut self, at_time: u64) -> anyhow::Result<Vec<(String, Message)>> {
        match &mut self.state {
            State::WaitingAck {
                id,
                payload,
                last_sent_at,
            } if at_time.saturating_sub(*last_sent_at) >= self.retransmit_timeout => {
                // If enough time has passed without receiving an ACK, chances
                // are the message (or the ACK) has been dropped by the
                // unreliable network. In this case, we retransmit the message
                // and hope it finds home peacefully this time.
                let outgoing = vec![(
                    self.receiver_name.clone(),
                    Message::Data {
                        id: *id,
                        checksum: xor_checksum(payload),
                        payload: payload.clone(),
                    },
                )];
                *last_sent_at = at_time;
                Ok(outgoing)
            }
            _ => {
                // If we're ready, the passing of time doesn't urge us to do
                // anything.
                // If we're waiting for an ACK, but it hasn't been long enough,
                // let's just wait a bit more.
                Ok(vec![])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Message;

    #[test]
    fn send_request_buffered_while_waiting_ack() {
        let mut sender = Sender::new("receiver", 20);

        // First SendRequest succeeds — sender transitions to WaitingAck.
        let outgoing = sender
            .on_message(Message::SendRequest { payload: vec![1] }, 0)
            .unwrap();
        assert_eq!(outgoing.len(), 1);
        assert!(matches!(&outgoing[0].1, Message::Data { id: 0, .. }));

        // Second SendRequest is buffered (no outgoing messages).
        let outgoing = sender
            .on_message(Message::SendRequest { payload: vec![2] }, 0)
            .unwrap();
        assert!(outgoing.is_empty());

        // ACK for first message triggers auto-send of the buffered message.
        let outgoing = sender.on_message(Message::Ack { id: 0 }, 1).unwrap();
        assert_eq!(outgoing.len(), 1);
        assert!(matches!(&outgoing[0].1, Message::Data { id: 1, payload, .. } if payload == &[2]));

        // ACK for second message — nothing buffered, back to Ready.
        let outgoing = sender.on_message(Message::Ack { id: 1 }, 2).unwrap();
        assert!(outgoing.is_empty());
    }

    #[test]
    fn stale_ack_ignored() {
        let mut sender = Sender::new("receiver", 20);
        // Send msg 0.
        let outgoing = sender
            .on_message(Message::SendRequest { payload: vec![10] }, 0)
            .unwrap();
        assert_eq!(outgoing.len(), 1);

        // Ack msg 0 — sender returns to Ready.
        let outgoing = sender.on_message(Message::Ack { id: 0 }, 1).unwrap();
        assert!(outgoing.is_empty());

        // Send msg 1.
        let outgoing = sender
            .on_message(Message::SendRequest { payload: vec![20] }, 2)
            .unwrap();
        assert_eq!(outgoing.len(), 1);

        // Stale Ack{id:0} while waiting for id=1 — silently ignored.
        let outgoing = sender.on_message(Message::Ack { id: 0 }, 3).unwrap();
        assert!(outgoing.is_empty());

        // Correct Ack{id:1} completes the cycle.
        let outgoing = sender.on_message(Message::Ack { id: 1 }, 4).unwrap();
        assert!(outgoing.is_empty());
    }
}
