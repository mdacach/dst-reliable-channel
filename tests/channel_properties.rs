mod common;

use common::{channel, send};
use proptest::prelude::*;
use proptest::property_test;

/// All payloads arrive at the receiver in the exact order they were sent,
/// with no missing, extra, or corrupted entries.
#[property_test]
fn complete_ordered_delivery(
    #[strategy = prop::collection::vec(prop::collection::vec(any::<u8>(), 0..100), 0..50)]
    payloads: Vec<Vec<u8>>,
) -> Result<(), TestCaseError> {
    let (received, mut sim) = channel();

    for payload in &payloads {
        send(&mut sim, payload.clone());
    }

    sim.run();

    let received = received.borrow();
    prop_assert_eq!(received.payloads(), &payloads[..]);
    Ok(())
}

/// At every intermediate step of the simulation, the payloads received
/// so far are a prefix of the payloads that were sent. This is a stronger
/// invariant than just checking the final state — it ensures ordering holds
/// at every point during execution.
#[property_test]
fn step_by_step_prefix_invariant(
    #[strategy = prop::collection::vec(prop::collection::vec(any::<u8>(), 0..100), 1..30)]
    payloads: Vec<Vec<u8>>,
) -> Result<(), TestCaseError> {
    let (received, mut sim) = channel();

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

/// Each received payload is byte-for-byte identical to the corresponding
/// sent payload.
#[property_test]
fn payload_integrity(
    #[strategy = prop::collection::vec(prop::collection::vec(any::<u8>(), 1..100), 1..50)]
    payloads: Vec<Vec<u8>>,
) -> Result<(), TestCaseError> {
    let (received, mut sim) = channel();

    for payload in &payloads {
        send(&mut sim, payload.clone());
    }

    sim.run();

    let received = received.borrow();
    prop_assert_eq!(
        received.len(),
        payloads.len(),
        "payload count mismatch"
    );
    for (i, (got, expected)) in received.payloads().iter().zip(&payloads).enumerate() {
        prop_assert_eq!(got, expected, "payload mismatch at index {}", i);
    }
    Ok(())
}
