#![allow(clippy::expect_used, clippy::unwrap_used)]

use chemtrust_core::{ChemTrustError, assess_trust, demo_request};

#[test]
fn in_distribution_query_receives_a_finite_interval() {
    let assessment = assess_trust(&demo_request()).unwrap();
    assert!(assessment.lower < assessment.point_prediction);
    assert!(assessment.upper > assessment.point_prediction);
    assert!(!assessment.abstain);
    assert!((assessment.target_coverage - 0.9).abs() < 1.0e-12);
}

#[test]
fn far_query_triggers_abstention_and_wider_interval() {
    let baseline = assess_trust(&demo_request()).unwrap();
    let mut request = demo_request();
    request.query.features = vec![20.0, 400.0, -10.0];
    let shifted = assess_trust(&request).unwrap();
    assert!(shifted.abstain);
    assert!(shifted.conformal_radius > baseline.conformal_radius);
    assert!(shifted.ood_ratio > request.config.abstain_ood_ratio);
}

#[test]
fn invalid_neighbor_count_is_rejected() {
    let mut request = demo_request();
    request.config.neighbors = request.calibration.len();
    assert_eq!(
        assess_trust(&request),
        Err(ChemTrustError::InvalidNeighborCount)
    );
}

#[test]
fn non_finite_features_are_rejected() {
    let mut request = demo_request();
    request.query.features[0] = f64::NAN;
    assert_eq!(assess_trust(&request), Err(ChemTrustError::NonFiniteInput));
}

#[test]
fn bundled_example_is_executable() {
    let request: chemtrust_core::TrustRequest = serde_json::from_str(include_str!(
        "../../../examples/request.json"
    ))
    .unwrap();
    assert!(chemtrust_core::assess_trust(&request).is_ok());
}
