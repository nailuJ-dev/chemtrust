#![forbid(unsafe_code)]
//! Distribution-shift-aware conformal uncertainty for molecular predictors.
//!
//! Inputs are numeric molecular representations and externally supplied point
//! predictions. This crate does not deserialize executable model formats and
//! does not claim clinical or laboratory validity.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const MAX_CALIBRATION_POINTS: usize = 4_096;
const MAX_FEATURES: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CalibrationPoint {
    pub id: String,
    pub features: Vec<f64>,
    pub observed: f64,
    pub predicted: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MolecularQuery {
    pub id: String,
    pub features: Vec<f64>,
    pub predicted: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TrustConfig {
    /// Miscoverage probability. For example, 0.1 targets 90% marginal coverage.
    pub alpha: f64,
    pub neighbors: usize,
    /// Maximum accepted query-to-calibration density ratio before abstention.
    pub abstain_ood_ratio: f64,
    /// Multiplicative sensitivity applied to distribution shift.
    pub shift_inflation: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TrustRequest {
    pub calibration: Vec<CalibrationPoint>,
    pub query: MolecularQuery,
    pub config: TrustConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrustAssessment {
    pub query_id: String,
    pub point_prediction: f64,
    pub lower: f64,
    pub upper: f64,
    pub conformal_radius: f64,
    pub query_knn_distance: f64,
    pub reference_knn_distance: f64,
    pub ood_ratio: f64,
    pub abstain: bool,
    pub calibration_size: usize,
    pub target_coverage: f64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Error, PartialEq)]
pub enum ChemTrustError {
    #[error("calibration set must contain 10..={MAX_CALIBRATION_POINTS} points")]
    InvalidCalibrationSize,
    #[error("feature vectors must share a dimension in 1..={MAX_FEATURES}")]
    InvalidFeatureDimension,
    #[error("identifiers must be unique and non-empty")]
    InvalidIdentifier,
    #[error("numeric inputs must be finite")]
    NonFiniteInput,
    #[error("alpha must be in the open interval (0, 1)")]
    InvalidAlpha,
    #[error("neighbors must be in 1..calibration_size")]
    InvalidNeighborCount,
    #[error("OOD controls must be finite and strictly positive")]
    InvalidOodConfiguration,
}

/// Produces a finite-sample conformal interval with a deterministic density
/// shift inflation and an explicit abstention decision.
pub fn assess_trust(request: &TrustRequest) -> Result<TrustAssessment, ChemTrustError> {
    validate_request(request)?;

    let mut residuals = request
        .calibration
        .iter()
        .map(|point| (point.observed - point.predicted).abs())
        .collect::<Vec<_>>();
    residuals.sort_by(f64::total_cmp);
    let radius = conformal_quantile(&residuals, request.config.alpha);

    let mut query_distances = request
        .calibration
        .iter()
        .map(|point| normalized_distance(&request.query.features, &point.features))
        .collect::<Vec<_>>();
    query_distances.sort_by(f64::total_cmp);
    let query_knn_distance = mean_prefix(&query_distances, request.config.neighbors);

    let reference_knn_distance = reference_density_scale(
        &request.calibration,
        request.config.neighbors,
    );
    let denominator = reference_knn_distance.max(f64::EPSILON);
    let ood_ratio = query_knn_distance / denominator;
    let inflation = 1.0
        + request.config.shift_inflation * (ood_ratio - 1.0).max(0.0);
    let conformal_radius = radius * inflation;
    let abstain = ood_ratio > request.config.abstain_ood_ratio;

    let mut warnings = Vec::new();
    if ood_ratio > 1.0 {
        warnings.push("query is less supported than a typical calibration point".to_owned());
    }
    if abstain {
        warnings.push("abstention threshold exceeded; prediction requires expert review".to_owned());
    }
    warnings.push("coverage is marginal and depends on calibration exchangeability".to_owned());

    Ok(TrustAssessment {
        query_id: request.query.id.clone(),
        point_prediction: request.query.predicted,
        lower: request.query.predicted - conformal_radius,
        upper: request.query.predicted + conformal_radius,
        conformal_radius,
        query_knn_distance,
        reference_knn_distance,
        ood_ratio,
        abstain,
        calibration_size: request.calibration.len(),
        target_coverage: 1.0 - request.config.alpha,
        warnings,
    })
}

fn validate_request(request: &TrustRequest) -> Result<(), ChemTrustError> {
    if request.calibration.len() < 10 || request.calibration.len() > MAX_CALIBRATION_POINTS {
        return Err(ChemTrustError::InvalidCalibrationSize);
    }
    let mut identifiers = HashSet::with_capacity(request.calibration.len());
    if request.query.id.trim().is_empty()
        || request.calibration.iter().any(|point| {
            point.id.trim().is_empty() || !identifiers.insert(point.id.as_str())
        })
    {
        return Err(ChemTrustError::InvalidIdentifier);
    }

    let dimension = request.query.features.len();
    if dimension == 0 || dimension > MAX_FEATURES {
        return Err(ChemTrustError::InvalidFeatureDimension);
    }
    if request
        .calibration
        .iter()
        .any(|point| point.features.len() != dimension)
    {
        return Err(ChemTrustError::InvalidFeatureDimension);
    }

    let query_is_finite = request.query.predicted.is_finite()
        && request.query.features.iter().all(|value| value.is_finite());
    let calibration_is_finite = request.calibration.iter().all(|point| {
        point.observed.is_finite()
            && point.predicted.is_finite()
            && point.features.iter().all(|value| value.is_finite())
    });
    if !query_is_finite || !calibration_is_finite {
        return Err(ChemTrustError::NonFiniteInput);
    }
    if !request.config.alpha.is_finite()
        || request.config.alpha <= 0.0
        || request.config.alpha >= 1.0
    {
        return Err(ChemTrustError::InvalidAlpha);
    }
    if request.config.neighbors == 0
        || request.config.neighbors >= request.calibration.len()
    {
        return Err(ChemTrustError::InvalidNeighborCount);
    }
    if !request.config.abstain_ood_ratio.is_finite()
        || request.config.abstain_ood_ratio <= 0.0
        || !request.config.shift_inflation.is_finite()
        || request.config.shift_inflation <= 0.0
    {
        return Err(ChemTrustError::InvalidOodConfiguration);
    }
    Ok(())
}

fn conformal_quantile(sorted_residuals: &[f64], alpha: f64) -> f64 {
    let sample_count = sorted_residuals.len();
    let rank = (((sample_count + 1) as f64) * (1.0 - alpha)).ceil() as usize;
    let index = rank.saturating_sub(1).min(sample_count - 1);
    sorted_residuals[index]
}

fn reference_density_scale(points: &[CalibrationPoint], neighbors: usize) -> f64 {
    let anchor_count = points.len().min(64);
    let mut scales = Vec::with_capacity(anchor_count);
    for anchor_index in 0..anchor_count {
        let mut distances = points
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != anchor_index)
            .map(|(_, point)| normalized_distance(&points[anchor_index].features, &point.features))
            .collect::<Vec<_>>();
        distances.sort_by(f64::total_cmp);
        scales.push(mean_prefix(&distances, neighbors));
    }
    scales.sort_by(f64::total_cmp);
    median(&scales)
}

fn mean_prefix(values: &[f64], count: usize) -> f64 {
    values.iter().take(count).sum::<f64>() / count as f64
}

fn normalized_distance(left: &[f64], right: &[f64]) -> f64 {
    let squared = left
        .iter()
        .zip(right)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>();
    (squared / left.len() as f64).sqrt()
}

fn median(sorted_values: &[f64]) -> f64 {
    let midpoint = sorted_values.len() / 2;
    if sorted_values.len() % 2 == 0 {
        (sorted_values[midpoint - 1] + sorted_values[midpoint]) / 2.0
    } else {
        sorted_values[midpoint]
    }
}

#[must_use]
pub fn demo_request() -> TrustRequest {
    let calibration = (0..40)
        .map(|index| {
            let x = index as f64 / 20.0;
            let predicted = 1.5 * x + 0.25;
            let residual = ((index % 5) as f64 - 2.0) * 0.025;
            CalibrationPoint {
                id: format!("cal-{index:02}"),
                features: vec![x, x * x, (x + 0.5).sin()],
                observed: predicted + residual,
                predicted,
            }
        })
        .collect();

    TrustRequest {
        calibration,
        query: MolecularQuery {
            id: "query-001".to_owned(),
            features: vec![0.95, 0.9025, 1.45_f64.sin()],
            predicted: 1.675,
        },
        config: TrustConfig {
            alpha: 0.1,
            neighbors: 5,
            abstain_ood_ratio: 3.0,
            shift_inflation: 0.75,
        },
    }
}
