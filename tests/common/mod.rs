use reliable_channel::simulator::{Event, Simulator};
use reliable_channel::{Message, Receiver, ReceivedData, Sender};
use std::cell::RefCell;
use std::rc::Rc;

/// Set up a simulator with a sender→receiver channel.
pub fn channel() -> (Rc<RefCell<ReceivedData>>, Simulator) {
    let (received_data, receiver_machine) = Receiver::new();
    let mut sim = Simulator::new();
    sim.register("sender", Box::new(Sender::new("receiver")));
    sim.register("receiver", Box::new(receiver_machine));
    (received_data, sim)
}

/// Enqueue a SendRequest for a given payload.
pub fn send(sim: &mut Simulator, payload: Vec<u8>) {
    sim.enqueue(Event::SendMessage {
        to: "sender".into(),
        msg: Message::SendRequest { payload },
    });
}
