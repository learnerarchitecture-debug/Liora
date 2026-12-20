# Liora CI

Placeholder for build, test, fuzz, SBOM, signing, and release workflow definitions
(doc 12 §5). Workflows land here during Phase 0/CI setup:

- PR/main checks: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  unit/integration tests, fuzz corpus replay, `cargo deny`/`cargo audit`, dependency allowlist, SBOM check.
- Release tags (`v*`) in the protected environment: full matrix build → tests → SBOM → sign → verify →
  draft GitHub Release → manual approval → publish (doc 12 §5.2).

No workflow may run with signing credentials outside the protected release environment (doc 12 §5.4).
