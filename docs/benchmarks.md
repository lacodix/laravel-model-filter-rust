# Benchmarks

Run `cargo run --locked --release --example benchmark` from this repository. Run several times on an idle machine with a pinned toolchain and record CPU, build profile, framework version, database version and dataset size. The runnable harness requires no external server and is not a CI performance threshold.

- **Parse:** PHP-style compact listing and 1,000 encoded pairs. Includes allocation and normalization, no SQL.
- **Prepare:** one numeric comparison versus a named OR group with range, relation, term search and sort. Input/catalog are built before timing. No database or query execution.
- **Apply + compile:** reuse the prepared plan and compile against the actual SQLite dialect, without sending SQL to the database.
- **SQLite:** an indexed in-memory deterministic 20,000 parent / 20,000 child fixture; limit results to 50. Times include typed builder, SQL generation, execution, decoding and allocation. The base and filtered queries have different workloads and are not directly comparable as overhead. Setup and warm-up are excluded.

No speedup vs PHP is claimed. A meaningful language comparison needs the same dataset, result IDs, indexes, SQLite versions and separately timed setup, compilation and execution. Do not compare CLI startup to the steady-state loops.

## Local sample

One run on an AMD Ryzen AI Max+ Pro 395 (Linux x86-64, `nightly-2026-12-03`, Laravel for Rust `0.1.5`, bundled SQLite from `libsqlite3-sys 0.40.0`) in release mode with LTO and incremental compilation disabled. These are sample means, not latency percentiles or a regression threshold.

| Workload | Time/op | Iterations |
| --- | ---: | ---: |
| Parse compact query | 1.51 µs | 20,000 |
| Parse 1,000 pairs | 474.74 µs | 300 |
| Prepare one numeric predicate | 0.22 µs | 20,000 |
| Prepare group with relation, search and sort | 2.26 µs | 20,000 |
| Apply + compile | 2.29 µs | 10,000 |
| SQLite caller query | 25.7 µs | 100 |
| SQLite caller query with prepared listing | 258.5 µs | 100 |
