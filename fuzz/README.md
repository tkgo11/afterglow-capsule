# Parser fuzzing

The five targets exercise untrusted parser paths and their round-trip invariants.
The prepared encrypted-object parser is unaccepted preparation, not production
phase acceptance. Only public or synthetic inputs belong in this repository.

## Seed provenance

Each `corpus/<target>/initial` file is committed. The header seed is the
synthetic ASCII prefix `AFTERGLOW`; the manifest and workspace seeds are
synthetic empty JSON objects (`{}`); the object table seed is a synthetic empty
JSON array (`[]`). The prepared encrypted-object seed is the `encrypted_object`
hex decoded from the independent public vector in
`preparation/object-crypto/tests/public-vector.json`. These are starting points,
not an exhaustive set of valid documents.

## Smoke and longer campaigns

The CI job uses the repository's stable Rust 1.90.0 for normal checks and the
pinned nightly below for instrumented fuzzing. It copies each committed corpus
into a temporary directory, then runs 1,000 iterations with seed 12345 and the
existing per-input timeout and libFuzzer memory limit. Logs and instrumentation
counts are saved in `fuzz/target/smoke-evidence`. Fixed seeds and iteration
counts make the invocation repeatable; coverage and mutations can still vary
with toolchain or platform. This is a smoke test, not exhaustive hardening.

```sh
rustup toolchain install nightly-2025-09-15 --profile minimal
cargo +nightly-2025-09-15 install cargo-fuzz --version 0.13.2 --locked
python scripts/run_fuzz_smoke.py
```

For longer local campaigns, copy a target's seeds into a writable directory and
run, for example:

```sh
mkdir -p /tmp/afterglow-corpus
cp fuzz/corpus/manifest/* /tmp/afterglow-corpus/
cargo +nightly-2025-09-15 fuzz run manifest /tmp/afterglow-corpus -- -max_len=65536 -max_total_time=3600
```

Replace `manifest` with `capsule_header`, `object_table`, `workspace`, or
`prepared_encrypted_object`. Their smoke input limits are respectively 4096,
65536, 65536, and 1048576 bytes. Keep generated corpus files separate from the
small committed seeds.

## Crash regressions

Minimize any crash with `cargo +nightly-2025-09-15 fuzz tmin TARGET ARTIFACT`,
fix its cause, and commit the minimized bytes under `regressions/TARGET/` with a
descriptive name. The ordinary workspace test reads the four core directories, and the normal
preparation workspace test reads the prepared-object directory, through the same
functions as the fuzz targets. Each directory currently contains an empty
input as a boundary case; these are synthetic examples, not recorded crashes.
Never discard a crash merely because it is hard to reproduce in a smoke run.
