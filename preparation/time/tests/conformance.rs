use std::time::{Duration, Instant, UNIX_EPOCH};

use ag_prepared_time::{
    Confidence, Provider, ProviderClass, Registry, Rejection, TimeEngine, TimeObservation,
    TimeScale,
};

fn registry() -> Registry {
    Registry::new(
        ["one", "two"]
            .into_iter()
            .map(|id| Provider {
                provider_id: id.into(),
                operator_id: id.into(),
                class: ProviderClass::Nts,
                timescale: TimeScale::UnsmearedUtc,
            })
            .collect(),
    )
    .unwrap()
}

fn observation(id: &str, received_at: Instant) -> TimeObservation {
    TimeObservation {
        provider_id: id.into(),
        operator_id: id.into(),
        timescale: TimeScale::UnsmearedUtc,
        authenticated: true,
        estimated_utc: UNIX_EPOCH + Duration::from_secs(2_000_000_000),
        uncertainty: Duration::from_millis(10),
        rtt: Duration::from_millis(20),
        monotonic_received_at: received_at,
    }
}

#[test]
fn only_new_receipts_can_refresh_consensus_even_inside_the_age_window() {
    let now = Instant::now();
    let original = [observation("one", now), observation("two", now)];
    let mut engine = TimeEngine::new(registry());
    let verified = engine.accept_observations(&original, now).unwrap();
    assert_eq!(verified.confidence, Confidence::Verified);
    let original_anchor = verified.estimate.unwrap();

    let next = now + Duration::from_secs(1);
    engine.on_reconnect();
    let replayed = engine.accept_observations(&original, next).unwrap();
    assert_eq!(replayed.confidence, Confidence::LocalOnly);
    assert!(replayed.estimate.is_none());
    assert_eq!(replayed.rejected.len(), 2);
    assert!(
        engine
            .read(original_anchor.utc, next, Duration::ZERO, false)
            .unwrap()
            .query_due
    );

    let mixed = engine
        .accept_observations(&[observation("one", now), observation("two", next)], next)
        .unwrap();
    assert!(mixed.estimate.is_none());
    assert_eq!(mixed.rejected.len(), 1);

    let final_receipt = next + Duration::from_secs(1);
    let reading = engine
        .read(original_anchor.utc, final_receipt, Duration::ZERO, false)
        .unwrap();
    assert_eq!(reading.utc, original_anchor.utc + Duration::from_secs(2));
    assert!(reading.uncertainty > original_anchor.uncertainty);

    let fresh = [
        observation("one", final_receipt),
        observation("two", final_receipt),
    ];
    let refreshed = engine.accept_observations(&fresh, final_receipt).unwrap();
    assert_eq!(refreshed.confidence, Confidence::Verified);
    assert_eq!(refreshed.estimate.unwrap().monotonic_at, final_receipt);
}

#[test]
fn resume_requires_receipts_after_the_evidence_was_invalidated() {
    let before = Instant::now() - Duration::from_secs(1);
    let mut engine = TimeEngine::new(registry());
    engine
        .accept_observations(&[observation("one", before)], before)
        .unwrap();

    engine.on_resume();
    let after = Instant::now() + Duration::from_secs(1);
    let stale = engine
        .accept_observations(
            &[observation("one", before), observation("two", before)],
            after,
        )
        .unwrap();
    assert!(stale.estimate.is_none());
    assert_eq!(stale.rejected.len(), 2);
    assert!(stale.rejected.iter().all(|o| o.reason == Rejection::Stale));

    let fresh = engine
        .accept_observations(
            &[observation("one", after), observation("two", after)],
            after,
        )
        .unwrap();
    assert_eq!(fresh.confidence, Confidence::Verified);
}

#[test]
fn evidence_window_accepts_the_edge_and_rejects_stale_or_future_receipts() {
    let now = Instant::now() + Duration::from_secs(16);
    let edge = now - Duration::from_secs(15);
    let registry = registry();
    let report = registry
        .evaluate(&[observation("one", edge), observation("two", edge)], now)
        .unwrap();
    assert_eq!(report.confidence, Confidence::Verified);
    // Windows rounds Instant offsets below its clock resolution.
    let step = Duration::from_millis(1);
    for outside in [edge - step, now + step] {
        let report = registry
            .evaluate(
                &[observation("one", edge), observation("two", outside)],
                now,
            )
            .unwrap();
        assert_eq!(report.confidence, Confidence::LocalOnly);
        assert!(report.estimate.is_none());
        assert_eq!(report.rejected.len(), 1);
        assert_eq!(report.rejected[0].reason, Rejection::Stale);
    }
}
