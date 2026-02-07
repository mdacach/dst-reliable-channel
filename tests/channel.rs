mod common;

use common::{channel, send};
use reliable_channel::simulator::{Event, Simulator};
use reliable_channel::{Message, StateMachine};

#[test]
fn single_payload_delivery() {
    let (received, mut sim) = channel();
    send(&mut sim, vec![1, 2, 3]);
    sim.run();

    let received = received.borrow();
    assert_eq!(received.payloads(), &[vec![1, 2, 3]]);
}

#[test]
fn multiple_payloads_in_order() {
    let (received, mut sim) = channel();
    send(&mut sim, vec![10]);
    send(&mut sim, vec![20]);
    send(&mut sim, vec![30]);
    sim.run();

    let received = received.borrow();
    assert_eq!(received.payloads(), &[vec![10], vec![20], vec![30]]);
}

#[test]
fn missing_target_skips_without_panic() {
    let mut sim = Simulator::new();
    sim.enqueue(Event::SendMessage {
        to: "nonexistent".into(),
        msg: Message::SendRequest { payload: vec![1] },
    });

    assert!(sim.step());
    assert!(!sim.step());
}

#[test]
fn error_continues_processing() {
    struct Failing;

    impl StateMachine for Failing {
        fn on_message(&mut self, _msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
            anyhow::bail!("something went wrong")
        }
    }

    let (received, mut sim) = channel();
    sim.register("failing", Box::new(Failing));

    sim.enqueue(Event::SendMessage {
        to: "failing".into(),
        msg: Message::SendRequest { payload: vec![99] },
    });
    send(&mut sim, vec![42]);

    sim.run();

    let received = received.borrow();
    assert_eq!(received.payloads(), &[vec![42]]);
}

#[test]
fn empty_queue_returns_false() {
    let mut sim = Simulator::new();
    assert!(!sim.step());
}
