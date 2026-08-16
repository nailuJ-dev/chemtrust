# ChemTrust

[![CI](https://github.com/nailuJ-dev/chemtrust/actions/workflows/ci.yml/badge.svg)](https://github.com/nailuJ-dev/chemtrust/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-1.85%2B-orange)
![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)
![Domain](https://img.shields.io/badge/domain-molecular%20uncertainty-805ad5)

**Turn molecular point predictions into calibrated intervals, distribution-shift diagnostics, and explicit abstention.**

ChemTrust is a Rust trust layer for molecular property predictors. It takes an externally generated point prediction plus a calibration set, computes a finite-sample conformal interval, estimates local support in feature space, inflates uncertainty under distribution shift, and explicitly abstains when the query is too far from the calibration distribution.

The project is built around a simple but important idea: a predictor should not only answer **“what do I predict?”** — it should also answer **“how much evidence do I have for this prediction?”**

> **Design principle:** uncertainty and abstention are product features, not post-processing decorations.

## Why this matters

Molecular models are often evaluated on held-out samples from distributions similar to training data, then deployed on generated, optimized, or novel chemistry that may be substantially different.

That creates a dangerous interface:

```text
novel molecule -> confident point prediction -> downstream decision
```

ChemTrust inserts a trust boundary:

```text
point prediction
      +
calibration residuals
      +
query support in feature space
      │
      ▼
conformal interval + OOD ratio + abstention
```

The result is model-agnostic: ChemTrust does not need to know whether the upstream prediction came from a graph neural network, fingerprint model, transformer, ensemble, or classical regressor.

## What is implemented

The current core provides:

- calibration sets from 10 to 4,096 points;
- numeric feature vectors up to 256 dimensions;
- strict shared-dimension validation;
- unique non-empty identifiers;
- finite-value validation;
- absolute residual calibration;
- finite-sample conformal quantile selection;
- k-nearest-neighbor query support distance;
- reference density scale estimated from calibration anchors;
- normalized out-of-distribution ratio;
- configurable shift-based interval inflation;
- configurable abstention threshold;
- explicit warnings and target marginal coverage;
- CLI demo and JSON assessment;
- HTTP trust-assessment service;
- optional bearer API key;
- bounded body size, concurrency, and execution time;
- health, readiness, metrics, request IDs, structured logging, and graceful shutdown;
- hardened container/Kubernetes deployment assets.

## Trust assessment flow

```text
calibration points
      │
      ├── absolute residuals ──> conformal radius
      │
      └── local distances ─────> reference density scale

query features ────────────────> query kNN distance
                                      │
                                      ▼
                                 OOD ratio
                                      │
                    ┌─────────────────┴───────────────┐
                    ▼                                 ▼
              interval inflation                 abstention
                    └─────────────────┬───────────────┘
                                      ▼
                                trust assessment
```

## Conformal layer

Given calibration residuals:

```text
|observed - predicted|
```

ChemTrust selects the finite-sample conformal quantile associated with `alpha` and forms a symmetric interval around the query prediction.

For example:

```text
alpha = 0.1  -> target marginal coverage = 0.9
```

The core then adjusts that radius when the query has weaker local support than a typical calibration point.

## Distribution-shift layer

ChemTrust computes normalized Euclidean distances in the supplied feature space.

Two quantities are compared:

```text
query_knn_distance
reference_knn_distance
```

Their ratio becomes the OOD score:

```text
ood_ratio = query_knn_distance / reference_knn_distance
```

When `ood_ratio > 1`, the interval can be inflated according to `shift_inflation`. When it exceeds `abstain_ood_ratio`, the output explicitly asks the caller to abstain and require expert review.

This is deliberately transparent. The feature representation remains the responsibility of the integrating application.

## Architecture

```text
chemtrust/
├── crates/
│   ├── chemtrust-core/       # conformal calibration, density diagnostics, abstention
│   ├── chemtrust-cli/        # demo and JSON trust assessment
│   └── chemtrust-service/    # bounded Axum API
├── examples/request.json
├── scripts/
├── deploy/kubernetes/
├── .github/workflows/
├── Dockerfile
├── docker-compose.yml
├── SECURITY.md
├── THREAT_MODEL.md
└── REPRODUCIBILITY.md
```

The core accepts numeric representations only. It deliberately does not deserialize executable model formats or run user-supplied model code.

## Quick start

```bash
cargo generate-lockfile
make verify
cargo run -p chemtrust-cli --
```

Run the included request:

```bash
cargo run -p chemtrust-cli -- --input examples/request.json
```

The request contains a calibration set, a query, and trust configuration:

```json
{
  "query": {
    "id": "query-001",
    "features": [0.48, 0.2304, 0.8305],
    "predicted": 0.97
  },
  "config": {
    "alpha": 0.1,
    "neighbors": 3,
    "abstain_ood_ratio": 3.0,
    "shift_inflation": 0.75
  }
}
```

The response includes:

```text
point_prediction
lower / upper
conformal_radius
query_knn_distance
reference_knn_distance
ood_ratio
abstain
calibration_size
target_coverage
warnings
```

## HTTP service

```bash
cargo run -p chemtrust-service
```

```text
GET  /healthz
GET  /readyz
GET  /metrics
POST /v1/assess
```

Optional bearer authentication:

```bash
export APP_API_KEY='replace-me'
```

## Security and reliability

ChemTrust is designed as a **trust wrapper**, not a model-execution sandbox.

Important boundaries:

- no executable model deserialization;
- no pickle-like formats;
- forbidden unsafe code in the core;
- strict dimensional and finite-value checks;
- bounded calibration-set and feature sizes;
- unique identifiers;
- request timeouts and concurrency limits;
- optional API authentication;
- non-root containers;
- hardened Kubernetes settings.

The output is statistical decision support, not a clinical, toxicological, or laboratory safety certification.

See [`SECURITY.md`](SECURITY.md) and [`THREAT_MODEL.md`](THREAT_MODEL.md).

## Where it can create value

Potential applications include:

- molecular property prediction platforms;
- virtual screening;
- materials-property prediction;
- generative-chemistry filtering;
- active-learning loops;
- model monitoring for medicinal chemistry teams;
- internal validation layers around vendor models;
- decision-support systems where abstention is preferable to false confidence.

## Productization paths

The current architecture can grow into a broader reliability layer through:

1. RDKit/fingerprint adapters outside the trusted core;
2. graph-embedding adapters;
3. class-conditional or Mondrian conformal methods;
4. covariate-shift weighting;
5. learned density estimators;
6. calibration dashboards and coverage monitoring;
7. batch assessment APIs;
8. drift monitoring over time;
9. model-version and dataset provenance;
10. policy rules that route abstained predictions to expert review.

## Project status

ChemTrust is a **production-oriented trust-layer reference implementation**. It provides a working conformal/OOD/abstention contract with deliberately simple density estimation. The mathematical validity of any interval still depends on the calibration process, exchangeability assumptions, feature representation, and upstream model quality.

That limitation is surfaced in the output rather than hidden.

## Runtime configuration

| Variable | Default | Bounds / purpose |
|---|---:|---|
| `APP_BIND` | `0.0.0.0:8080` | HTTP bind address |
| `APP_MAX_BODY_BYTES` | `1048576` | `1..=16777216` |
| `APP_MAX_CONCURRENCY` | `32` | `1..=1024` |
| `APP_REQUEST_TIMEOUT_SECONDS` | `30` | `1..=300` |
| `APP_API_KEY` | unset | optional bearer token, `1..=256` bytes |
| `RUST_LOG` | `info` | tracing filter |

## Deployment

```bash
docker compose up --build
kubectl apply -f deploy/kubernetes/deployment.yaml
```

## Verification

```bash
make verify
make smoke
cargo audit
cargo deny check
```

## License

MIT OR Apache-2.0.
