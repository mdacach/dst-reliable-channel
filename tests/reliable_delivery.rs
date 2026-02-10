use proptest::prelude::*;
use proptest::property_test;
use reliable_channel::simulator::{ExternalEvent, FaultConfig, Simulator};
use reliable_channel::{Message, ReceivedData, Receiver, Sender};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

fn channel_with_faults(config: FaultConfig) -> (Rc<RefCell<ReceivedData>>, Simulator) {
    let (received_data, receiver_machine) = Receiver::new("sender");
    let mut sim = Simulator::with_faults(config);
    sim.register("sender", Box::new(Sender::new("receiver")));
    sim.register("receiver", Box::new(receiver_machine));
    (received_data, sim)
}

fn enqueue_sends(sim: &mut Simulator, payloads: &[Vec<u8>]) {
    for (i, payload) in payloads.iter().enumerate() {
        sim.enqueue_external(
            ExternalEvent::Deliver {
                to: "sender".into(),
                msg: Message::SendRequest {
                    payload: payload.clone(),
                },
            },
            i as u64,
        );
    }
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

/// With the reliable protocol (ACKs, retransmission, dedup), exact ordered
/// delivery should hold even under faults.
#[property_test]
fn complete_ordered_delivery(
    // TODO: Property tests should be generating sequence of external events instead of bare payloads.
    #[strategy = prop::collection::vec(prop::collection::vec(any::<u8>(), 0..100), 0..50)]
    payloads: Vec<Vec<u8>>,
    #[strategy = any::<u64>()] seed: u64,
) -> Result<(), TestCaseError> {
    let config = FaultConfig {
        seed,
        drop_probability: 0.1,
        duplicate_probability: 0.1,
        delay_message_delivery: true,
    };
    let (received, mut sim) = channel_with_faults(config);
    // TODO: We need to test with messages being enqueued at the same time, too.
    enqueue_sends(&mut sim, &payloads);

    let tick_end = payloads.len() as u64 * 60 + 500;
    enqueue_sender_ticks(&mut sim, 0, tick_end);

    sim.run();

    let received = received.borrow();
    prop_assert_eq!(received.payloads(), &payloads[..]);
    Ok(())
}

/// At any point during the simulation, received payloads should be a prefix
/// of sent payloads — the reliable protocol delivers in order.
#[property_test]
fn step_by_step_prefix_invariant(
    #[strategy = prop::collection::vec(prop::collection::vec(any::<u8>(), 0..100), 1..30)]
    payloads: Vec<Vec<u8>>,
    #[strategy = any::<u64>()] seed: u64,
) -> Result<(), TestCaseError> {
    let config = FaultConfig {
        seed,
        drop_probability: 0.1,
        duplicate_probability: 0.1,
        delay_message_delivery: true,
    };
    let (received, mut sim) = channel_with_faults(config);
    enqueue_sends(&mut sim, &payloads);

    let tick_end = payloads.len() as u64 * 60 + 500;
    enqueue_sender_ticks(&mut sim, 0, tick_end);

    while sim.step() {
        let received = received.borrow();
        let n = received.len();
        prop_assert!(
            n <= payloads.len(),
            "received {} payloads but only sent {}",
            n,
            payloads.len()
        );
        prop_assert_eq!(
            received.payloads(),
            &payloads[..n],
            "received payloads are not a prefix of sent payloads at step with {} received",
            n
        );
    }

    let received = received.borrow();
    prop_assert_eq!(received.len(), payloads.len());
    Ok(())
}

/// Under faults, every received payload must be byte-identical to some sent
/// payload. The simulator should never corrupt data — only drop, duplicate,
/// or reorder it.
// TODO: Eventually we will be adding "bitflip" fault injection, and then data
// _will_ be corrupted — until we add checksums.
#[property_test]
fn payload_integrity(
    #[strategy = prop::collection::vec(prop::collection::vec(any::<u8>(), 1..100), 1..50)]
    payloads: Vec<Vec<u8>>,
    #[strategy = any::<u64>()] seed: u64,
) -> Result<(), TestCaseError> {
    let config = FaultConfig {
        seed,
        drop_probability: 0.1,
        duplicate_probability: 0.1,
        delay_message_delivery: true,
    };
    let (received, mut sim) = channel_with_faults(config);

    for payload in &payloads {
        sim.enqueue_external(
            ExternalEvent::Deliver {
                to: "sender".into(),
                msg: Message::SendRequest {
                    payload: payload.clone(),
                },
            },
            0,
        );
    }

    let tick_end = payloads.len() as u64 * 60 + 500;
    enqueue_sender_ticks(&mut sim, 0, tick_end);

    sim.run();

    let sent_set: HashSet<&[u8]> = payloads.iter().map(|p| p.as_slice()).collect();
    let received = received.borrow();
    for (i, got) in received.payloads().iter().enumerate() {
        prop_assert!(
            sent_set.contains(got.as_slice()),
            "received payload at index {} ({:?}) was never sent",
            i,
            got
        );
    }
    Ok(())
}
