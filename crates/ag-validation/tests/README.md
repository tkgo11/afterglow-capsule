# Specification conformance

The tests in this directory use public APIs and run with the root workspace.
The portable packaging and release tests run in the separate preparation
workspace. The dev-dependencies of `ag-validation` host the root integration
tests within the existing workspace topology.

## Implemented invariants

| SPEC.md                                    | Invariant                                                                                                                                                                                                                                                                                                                                                                             | Owner and evidence                                                                                                                                    |
| ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| §§11–15, 147                               | Version and minimum reader are explicit, incompatible formats and missing fields fail, and safe optional fields round-trip. Stable IDs are UUIDv4/v7. The authoring workspace and public Viewer manifest are distinct formats.                                                                                                                                                        | `ag-schema`, `ag-project` · `schema_project.rs` and the owning crates' format tests                                                                   |
| §§14, 56–65                                | Content and terminology are declarative. Drafts can be incomplete, reviewed records satisfy the schema, and entries belong to a contributor in the same project. Executable content and unsafe links are rejected. Images and audio supply accessible alternatives.                                                                                                                   | `ag-schema`, `ag-project` · `schema_project.rs`, `declarative.rs`, `documents.rs`                                                                     |
| §§16–19, SEC-I-006                         | Object IDs are unique. Public SHA-256 and private encryption metadata follow the object class. Private nonce prefixes are unique within the object table. Extents are checked against overflow, overlap, and their own store lengths. Capsule v1 uses the fixed little-endian header, reserved bytes, and checked relative offsets. Expert size overrides preserve structural checks. | `ag-schema`, `ag-capsule` · `schema_project.rs`, `capsule.rs`, `header.rs`                                                                            |
| §§25–32, 132, SEC-I-001/004/005            | The first round at or after release is pinned, with the reviewed relay allowlist and scheme and chain parameters. Only the verified beacon for the pinned round can unlock its envelope. The exact-round public beacon can be reacquired after release (§42).                                                                                                                         | `ag-schema` · `schema_project.rs`. Prepared timelock and capsule · public historical vectors, adjacent-round checks, relay tests, Go interoperability |
| §§17–18, 40–42, 138, SEC-I-002/003/006/008 | CEKs are 32 bytes from the OS. Per-object HKDF and chunk AAD bind the project, build, object, format and sequence. Compressed payloads stay bounded, and plaintext is returned only after authentication. Public SHA-256 checks detect corruption.                                                                                                                                    | Prepared object crypto, object store and capsule · independent public vector, tamper tests, assembler-to-reader checks                                |
| §§19, 46, 135–136                          | Portable output binds manifest and stores, checks section and object digests and the exact-round envelope, and scans for supplied private plaintext. The assembler and reader agree on shared schema checks. The reader additionally validates the binary stores, current Viewer version and reviewed network identity.                                                               | Prepared capsule · `preparation/capsule/tests/conformance.rs` and owning crate tests                                                                  |
| §§29, 31, 94–100, 142, SEC-I-001/006/007   | Local or network time grants no release capability. Integrity errors leave the session locked. The private index is authenticated before ceremony, and archive access requires deliberate entry.                                                                                                                                                                                      | Prepared Viewer state · encrypted integration fixtures in `preparation/viewer-state/src/tests.rs`                                                     |
| §§33–39, 140                               | Independent operators and compatible time scales are required for trusted consensus. Future, stale and previously processed receipts cannot refresh the anchor. Resume invalidates in-flight pre-resume samples.                                                                                                                                                                      | Prepared time · `preparation/time/tests/conformance.rs` and owning crate tests                                                                        |

Header seeds enumerate wire offsets, boundary values, and truncation points.
Schema seeds replace one named JSON field at a time. Prepared tests use fixed
synthetic content and historical public beacons. Encryption uses OS randomness
through the normal assembler. Mutation locations and expected decisions are
independent of the ciphertext. Compile-fail doctests cover external construction
of capsule headers and verified beacons, and mutation of parsed object headers.

## Production coverage still gated

- `ag-pe-packager` and `ag-validation` have no production packager or validator
  API on this baseline. The portable tests exercise
  `CapsuleAssembler → LoadedCapsule` and `ag-schema → LoadedCapsule` in
  preparation. Production PE insertion, exact resource readback, final EXE
  leakage scans, signing after mutation, publisher claims and one-file launch
  require the Phase 2 Spike C evidence and the Phase 5 APIs (§§2, 20, 23, 46–49,
  135–142, SEC-I-009/010).
- Production `ag-object-store`, `ag-crypto`, `ag-timelock` and `ag-time` are
  scaffolds. Their isolated implementations provide software evidence.
  Promotion requires Phase 2 acceptance, dependency review and Windows
  integration (§§21–24, 148–153). OS-persistent key handling and recovery
  profiles need later Builder and Viewer APIs.
- `ag-theme`, `ag-motion`, `ag-render` and `ag-windows` are scaffolds. The
  declarative format checks cover existing model behavior. The Builder preset
  directory contains no executable fixtures. Reduced-effects and high-contrast
  fallbacks, keyboard focus, no default telemetry, Viewer build isolation,
  performance and clean-machine accessibility belong to the relevant platform
  and application integration phases (§§55, 73–85, 105–133, 144–158). The
  bootstrap suite already checks the separate app dependency topology.
- `fuzz/` runs the capsule header, manifest, object table, workspace and prepared
  encrypted-object parsers. Network and timelock response-decoder fuzzing
  remains part of production parser adoption and hardening (§143).

```sh
cargo test --locked -p ag-validation --all-targets
cargo test --locked --workspace
cargo test --manifest-path preparation/Cargo.toml --locked --workspace --all-targets
cargo test --manifest-path preparation/Cargo.toml --locked --workspace --doc
```
