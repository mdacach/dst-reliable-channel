mod common;

use common::{channel_with_faults, send};
use proptest::prelude::*;
use proptest::property_test;
use reliable_channel::simulator::FaultConfig;
use std::collections::HashSet;

/// Under faults, exact ordered delivery will not hold: messages can be
/// dropped, duplicated, or reordered.
#[ignore = "expected failure: drops, duplicates, and reordering break exact ordered delivery"]
#[property_test]
fn complete_ordered_delivery(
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

    for payload in &payloads {
        send(&mut sim, payload.clone());
    }

    sim.run();

    let received = received.borrow();
    prop_assert_eq!(received.payloads(), &payloads[..]);
    Ok(())
}

/// Under faults, the prefix invariant will not hold: reordering means
/// received payloads at any step are not necessarily a prefix of sent.
#[ignore = "expected failure: reordering breaks prefix invariant"]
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

    for payload in &payloads {
        send(&mut sim, payload.clone());
    }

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
        send(&mut sim, payload.clone());
    }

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
