mod common;

use common::{channel, channel_with_faults, send};
use reliable_channel::simulator::FaultConfig;

#[test]
fn drop_all_messages() {
    let config = FaultConfig {
        seed: 42,
        drop_probability: 1.0,
        duplicate_probability: 0.0,
        delay_message_delivery: false,
    };
    let (received, mut sim) = channel_with_faults(config);
    send(&mut sim, vec![1, 2, 3]);
    send(&mut sim, vec![4, 5, 6]);
    sim.run();

    let received = received.borrow();
    assert!(received.is_empty(), "all messages should be dropped");
}

#[test]
fn duplicate_all_messages() {
    let config = FaultConfig {
        seed: 42,
        drop_probability: 0.0,
        // Note that repeated duplication is allowed, but this isn't an infinite
        // loop because of `MAX_DUPLICATES`.
        duplicate_probability: 1.0,
        delay_message_delivery: false,
    };
    let (received, mut sim) = channel_with_faults(config);
    send(&mut sim, vec![10]);
    sim.run();

    let received = received.borrow();
    assert!(
        received.len() > 1,
        "expected duplicates, got {} payloads",
        received.len()
    );
    // All copies should be identical to the original.
    for payload in received.payloads() {
        assert_eq!(payload, &[10]);
    }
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
            send(&mut sim, vec![i]);
        }
        sim.run();
        received.borrow().payloads().to_vec()
    };

    let first = run(123);
    let second = run(123);
    assert_eq!(first, second, "same seed must produce identical results");

    // Different seed should (very likely) produce different results.
    let third = run(456);
    // Not guaranteed to differ, but with 10 messages, drops, duplicates, and
    // reordering, it's unlikely to match.
    assert_ne!(first, third, "different seeds should produce different results");
}

#[test]
fn no_fault_config_preserves_fifo() {
    let (received, mut sim) = channel();
    for i in 0..5u8 {
        send(&mut sim, vec![i]);
    }
    sim.run();

    let received = received.borrow();
    let expected: Vec<Vec<u8>> = (0..5u8).map(|i| vec![i]).collect();
    assert_eq!(received.payloads(), &expected[..]);
}

#[test]
fn reordering_occurs() {
    // With delay enabled and enough messages, at least one run out of several
    // seeds should produce out-of-order delivery.
    let mut found_reorder = false;
    for seed in 0..20u64 {
        let config = FaultConfig {
            seed,
            drop_probability: 0.0,
            duplicate_probability: 0.0,
            delay_message_delivery: true,
        };
        let (received, mut sim) = channel_with_faults(config);
        for i in 0..10u8 {
            send(&mut sim, vec![i]);
        }
        sim.run();

        let received = received.borrow();
        let in_order: Vec<Vec<u8>> = (0..10u8).map(|i| vec![i]).collect();
        if received.payloads() != &in_order[..] {
            found_reorder = true;
            break;
        }
    }
    assert!(found_reorder, "expected at least one seed to produce reordering");
}

#[test]
fn delay_false_preserves_order() {
    let config = FaultConfig {
        seed: 42,
        drop_probability: 0.0,
        duplicate_probability: 0.0,
        delay_message_delivery: false,
    };
    let (received, mut sim) = channel_with_faults(config);
    for i in 0..10u8 {
        send(&mut sim, vec![i]);
    }
    sim.run();

    let received = received.borrow();
    let expected: Vec<Vec<u8>> = (0..10u8).map(|i| vec![i]).collect();
    assert_eq!(received.payloads(), &expected[..]);
}
