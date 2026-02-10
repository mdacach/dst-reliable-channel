use crate::{Message, StateMachine};

/// Retransmission timeout in logical time units. If [`Sender`] has not received
/// an ACK within this many time units of its last send, it retransmits the
/// in-flight message.
const RETRANSMIT_TIMEOUT: u64 = 20;

enum State {
    Ready,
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
/// protocol.
///
/// On receiving a [`Message::SendRequest`], assigns a sequential id and
/// forwards the payload as [`Message::Data`] to the receiver. Only one
/// message may be in-flight at a time; subsequent [`Message::SendRequest`]s
/// while waiting for an ACK are rejected with an error.
///
/// On [`tick`](StateMachine::tick), retransmits the in-flight message if
/// [`RETRANSMIT_TIMEOUT`] logical time units have elapsed since the last send.
pub struct Sender {
    receiver_name: String,
    state: State,
    next_message_id: u64,
}

impl Sender {
    pub fn new(receiver_name: impl Into<String>) -> Self {
        Self {
            receiver_name: receiver_name.into(),
            state: State::Ready,
            next_message_id: 0,
        }
    }
}

impl StateMachine for Sender {
    fn on_message(
        &mut self,
        msg: Message,
        at_time: u64,
    ) -> anyhow::Result<Vec<(String, Message)>> {
        match (&self.state, &msg) {
            (State::Ready, Message::SendRequest { .. }) => {
                let Message::SendRequest { payload } = msg else {
                    unreachable!()
                };
                let id = self.next_message_id;
                self.next_message_id += 1;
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
                    },
                )])
            }
            (State::Ready, Message::Ack { id }) => {
                anyhow::bail!(
                    "unexpected ack: received id={id}, but no message is in flight"
                )
            }
            (State::WaitingAck { id: in_flight, .. }, Message::SendRequest { .. }) => {
                anyhow::bail!(
                    "sender busy: in-flight message id={in_flight}"
                )
            }
            (State::WaitingAck { id: in_flight, .. }, Message::Ack { id })
                if id == in_flight =>
            {
                // MAYBE: We could measure the round-trip time for this message
                // and do some interesting measurements. Out of scope, though.
                self.state = State::Ready;
                Ok(vec![])
            }
            _ => Ok(vec![]),
        }
    }

    fn tick(&mut self, at_time: u64) -> anyhow::Result<Vec<(String, Message)>> {
        match &mut self.state {
            State::WaitingAck {
                id,
                payload,
                last_sent_at,
            } if at_time.saturating_sub(*last_sent_at) >= RETRANSMIT_TIMEOUT => {
                // If enough time has passed without receiving an ACK, chances
                // are the message (or the ACK) has been droped by the
                // unreliable network. In this case, we retransmit the message
                // and hope it finds home peacefully this time.
                let outgoing = vec![(
                    self.receiver_name.clone(),
                    Message::Data {
                        id: *id,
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
    fn send_request_fails_if_waiting_ack() {
        let mut sender = Sender::new("receiver");
        // First SendRequest succeeds — sender transitions to WaitingAck.
        let result = sender.on_message(Message::SendRequest { payload: vec![1] }, 0);
        assert!(result.is_ok());
        // Second SendRequest is rejected because sender is still WaitingAck.
        let result = sender.on_message(Message::SendRequest { payload: vec![2] }, 0);
        assert!(result.is_err());
    }

    #[test]
    fn stale_ack_ignored() {
        let mut sender = Sender::new("receiver");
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
