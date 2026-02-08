pub mod simulator;

use std::cell::RefCell;
use std::rc::Rc;

/// A `Message` is the way of interacting with state machines, specifically
/// through [`StateMachine::on_message()`] that processes messages and
/// optionally produces new ones..
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Message {
    /// Simulator → Sender: trigger for the [`Sender`] to send this payload to [`Receiver`].
    ///
    /// In production, this request could have come from an user API call.
    SendRequest { payload: Vec<u8> },
    /// Sender → Receiver: data in transit.
    ///
    /// Because there's only a single receiver, no `destination` field is
    /// necessary.
    Data { payload: Vec<u8> },
}

pub trait StateMachine {
    fn on_message(&mut self, msg: &Message) -> anyhow::Result<Vec<(String, Message)>>;
}

/// Log of payloads received by a [`Receiver`].
///
/// This is effectively an `Vec<Vec<u8>>` but is named in order to be easier to
/// understand. It is held inside a `Rc<RefCell<>>` so that tests can retain a
/// shared handle to observe state inside of the `Box<dyn StateMachine>` owned
/// by the Simulator.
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

/// Sends data to the [`Receiver`].
///
/// On receiving a [`Message::SendRequest`], forwards the payload as a
/// [`Message::Data`] to the receiver. The delivery itself is handled by the
/// simulator, though.
pub struct Sender {
    receiver_name: String,
}

impl Sender {
    pub fn new(receiver_name: impl Into<String>) -> Self {
        Self {
            receiver_name: receiver_name.into(),
        }
    }
}

impl StateMachine for Sender {
    fn on_message(&mut self, msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
        match msg {
            Message::SendRequest { payload } => {
                Ok(vec![(
                    // Because there's only a single receiver, we simply wrap it
                    // with the already-known name.
                    self.receiver_name.clone(),
                    Message::Data {
                        payload: payload.clone(),
                    },
                )])
            }
            _ => Ok(vec![]),
        }
    }
}

/// Collects [`Message::Data`] payloads into [`ReceivedData`].
///
/// [`Receiver::received`] is sharing-friendly to allow inspection of received
/// data.
pub struct Receiver {
    received: Rc<RefCell<ReceivedData>>,
}

impl Receiver {
    /// Returns a shared handle to the received data and the Receiver itself.
    pub fn new() -> (Rc<RefCell<ReceivedData>>, Self) {
        let received = Rc::new(RefCell::new(ReceivedData::new()));
        let handle = received.clone();
        (handle, Self { received })
    }
}

impl StateMachine for Receiver {
    fn on_message(&mut self, msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
        match msg {
            Message::Data { payload } => {
                self.received.borrow_mut().insert(payload.clone());
                Ok(vec![])
            }
            _ => Ok(vec![]),
        }
    }
}
