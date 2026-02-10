#![cfg(test)]

use super::*;
use crate::{Message, ReceivedData, Receiver, Sender, StateMachine};
use std::cell::RefCell;
use std::rc::Rc;

fn channel() -> (Rc<RefCell<ReceivedData>>, Simulator) {
    let (received_data, receiver_machine) = Receiver::new("sender");
    let mut sim = Simulator::no_faults();
    sim.register("sender", Box::new(Sender::new("receiver")));
    sim.register("receiver", Box::new(receiver_machine));
    (received_data, sim)
}

fn channel_with_faults(config: FaultConfig) -> (Rc<RefCell<ReceivedData>>, Simulator) {
    let (received_data, receiver_machine) = Receiver::new("sender");
    let mut sim = Simulator::with_faults(config);
    sim.register("sender", Box::new(Sender::new("receiver")));
    sim.register("receiver", Box::new(receiver_machine));
    (received_data, sim)
}

fn send_request(sim: &mut Simulator, payload: Vec<u8>) {
    sim.enqueue_external(
        ExternalEvent::Deliver {
            to: "sender".into(),
            msg: Message::SendRequest { payload },
        },
        0,
    );
}

fn enqueue_sender_ticks(sim: &mut Simulator, start: u64, count: u64) {
    for t in start..(start + count) {
        sim.enqueue_external(
            ExternalEvent::Tick {
                to: "sender".into(),
            },
            t,
        );
    }
}

// -- Simulator mechanics ------------------------------------------------------

#[test]
fn missing_target_skips_without_panic() {
    let mut sim = Simulator::no_faults();
    sim.enqueue_external(
        ExternalEvent::Deliver {
            to: "nonexistent".into(),
            msg: Message::SendRequest { payload: vec![1] },
        },
        1,
    );
    assert!(sim.step());
    assert!(!sim.step());
}

#[test]
fn error_continues_processing() {
    struct Failing;

    impl StateMachine for Failing {
        fn on_message(
            &mut self,
            _msg: Message,
            _at_time: u64,
        ) -> anyhow::Result<Vec<(String, Message)>> {
            anyhow::bail!("something went wrong")
        }
    }

    let (received, mut sim) = channel();
    sim.register("failing", Box::new(Failing));
    sim.enqueue_external(
        ExternalEvent::Deliver {
            to: "failing".into(),
            msg: Message::SendRequest { payload: vec![99] },
        },
        0,
    );
    send_request(&mut sim, vec![42]);
    sim.run();

    let received = received.borrow();
    assert_eq!(received.payloads(), &[vec![42]]);
}

// -- Fault injection ----------------------------------------------------------

#[test]
fn drop_all_messages() {
    let config = FaultConfig {
        seed: 42,
        drop_probability: 1.0,
        duplicate_probability: 0.0,
        delay_message_delivery: false,
    };
    let (received, mut sim) = channel_with_faults(config);
    send_request(&mut sim, vec![1, 2, 3]);
    send_request(&mut sim, vec![4, 5, 6]);
    // No tick events → no retransmission → messages stay dropped.
    sim.run();

    let received = received.borrow();
    assert!(received.is_empty(), "all messages should be dropped");
}

#[test]
fn deterministic_replay() {
    let run = |seed: u64| -> Vec<Vec<u8>> {
        let config = FaultConfig {
            seed,
            drop_probability: 0.3,
            duplicate_probability: 0.2,
            delay_message_delivery: true,
        };
        let (received, mut sim) = channel_with_faults(config);
        for i in 0..10u8 {
            sim.enqueue_external(
                ExternalEvent::Deliver {
                    to: "sender".into(),
                    msg: Message::SendRequest { payload: vec![i] },
                },
                i as u64,
            );
        }
        enqueue_sender_ticks(&mut sim, 0, 500);
        sim.run();
        received.borrow().payloads().to_vec()
    };

    let first = run(123);
    let second = run(123);
    assert_eq!(first, second, "same seed must produce identical results");
}

#[test]
fn no_fault_config_preserves_fifo() {
    let (received, mut sim) = channel();
    // Sequential timestamps guarantee the event queue delivers SendRequests
    // in order, so the sender buffers them in FIFO order.
    for i in 0..5u8 {
        sim.enqueue_external(
            ExternalEvent::Deliver {
                to: "sender".into(),
                msg: Message::SendRequest { payload: vec![i] },
            },
            i as u64,
        );
    }
    sim.run();

    let received = received.borrow();
    let expected: Vec<Vec<u8>> = (0..5u8).map(|i| vec![i]).collect();
    assert_eq!(received.payloads(), &expected[..]);
}

// -- Reliable delivery (end-to-end through simulator) -------------------------

#[test]
fn ack_with_faults_retransmits() {
    // High drop probability — both Data and ACK can be dropped.
    // Tick events drive retransmission.
    let config = FaultConfig {
        seed: 42,
        drop_probability: 0.5,
        duplicate_probability: 0.0,
        delay_message_delivery: false,
    };
    let (received, mut sim) = channel_with_faults(config);
    send_request(&mut sim, vec![99]);
    // Generous ticks to eventually get through.
    enqueue_sender_ticks(&mut sim, 0, 500);
    sim.run();

    let received = received.borrow();
    assert_eq!(received.payloads(), &[vec![99]]);
}

#[test]
fn dead_air_recovery() {
    // Very high drop rate — most messages are lost. But with enough ticks
    // the sender keeps retransmitting until one gets through.
    let config = FaultConfig {
        seed: 0,
        drop_probability: 0.9,
        duplicate_probability: 0.0,
        delay_message_delivery: true,
    };
    let (received, mut sim) = channel_with_faults(config);
    send_request(&mut sim, vec![1]);
    enqueue_sender_ticks(&mut sim, 0, 2000);
    sim.run();

    let received = received.borrow();
    assert_eq!(received.payloads(), &[vec![1]]);
}
