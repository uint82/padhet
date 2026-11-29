# Testing strategy

Status: draft
Last updated: 2026-11-29

Correctness and safety matter more than ratio. A compressor that loses data
or writes outside the extraction root is worse than useless. This document
defines how every change is verified.

## 1. Test layers

| Layer | Tool | Scope |
| --- | --- | --- |
| unit | `cargo test` | one function or module |
| property | `proptest` | arbitrary inputs, round trips, parsers |
| golden | fixtures in `tests/golden` | byte exact format stability |
| integration | `cargo test` with temp dirs | archive lifecycle through the library |
| CLI | `assert_cmd` and `predicates` | arguments, exit codes, stdout and stderr |
| fuzz | `cargo-fuzz` | hostile input to every parser |
| differential | reference decoder | optimized decoder vs simple decoder |
| benchmark | `criterion`, `hyperfine` | ratio, speed, memory |

## 2. Required tests per change

- New behavior: unit tests plus at least one integration test.
- Bug fix: a regression test that fails before the fix.
- Format change: spec update, golden fixture update, and a reader test for
  the previous format version.
- Parser change: fuzz smoke run of at least 60 seconds in CI.
- Codec change: round trip on the full corpus plus benchmark numbers.
- CLI change: exit code and output tests.

## 3. Round trip properties

Property tests must cover:

- arbitrary byte strings from 0 bytes to 1 MiB
- random lengths, random content, and random compression modes
- block boundaries: size minus one, size, size plus one
- archives with 0, 1, and many entries
- entries with 0, 1, and many extents
- every metadata field present, absent, and at its limit
- encode, decode, re-encode equality for reproducible mode

The decoder must return exactly the input bytes or a typed error. It must
never panic, hang, or allocate unbounded memory.

## 4. Edge case matrix

Every row needs a test or a documented decision. Empty cells are open work.

### 4.1 Data

| Case | Expected |
| --- | --- |
| empty archive | valid, lists nothing, extracts nothing |
| empty file | stored, round trips, size 0 |
| one byte | round trips in every mode |
| all zeros | high ratio, no special case bugs |
| random data | stored, no expansion beyond header |
| already compressed data | stored, no expansion |
| text and source | round trips, ratio target met |
| block size minus one, equal, plus one | no boundary bugs |
| file larger than 4 GiB | round trips, sizes correct |
| sparse file | holes preserved where supported, zeros elsewhere |
| many small files | solid grouping correct, extents correct |

### 4.2 Paths

| Case | Expected |
| --- | --- |
| empty path | rejected |
| `.` and `..` components | rejected |
| absolute path | rejected |
| drive letter and UNC path | rejected on all platforms |
| trailing slash on a file | rejected or normalized |
| duplicate names | rejected on create, conflict policy on extract |
| case only difference | detected on case insensitive filesystems |
| 4096 byte path | accepted at limit, rejected above |
| non UTF-8 name | allowed only with raw_paths, preserved on Unix |
| control characters and newlines | stored, escaped in human output |
| Unicode NFC and NFD | normalized on portable archives |
| emoji and RTL text | round trips |
| Windows reserved names | rejected or escaped on Windows |
| trailing dots and spaces on Windows | rejected |

### 4.3 Entry types

| Case | Expected |
| --- | --- |
| directory | metadata preserved, empty directories kept |
| symlink relative | recreated, target preserved |
| symlink absolute | recreated or rejected per safe-links |
| symlink loop | detected, no infinite traversal |
| symlink escaping root | rejected on extract |
| hardlink | recreated as link, target exists |
| broken hardlink target | typed error, no partial state |
| fifo, socket, device | skipped by default, opt in for devices |
| sparse extents | holes and data extents correct |

### 4.4 Metadata

| Case | Expected |
| --- | --- |
| mode bits and setuid | preserved or stripped per flag |
| timestamps before 1970 | negative i64 round trips |
| timestamps in the future | round trips |
| xattrs and ACLs | preserved on Linux where permitted |
| Windows alternate data streams | preserved on NTFS |
| macOS resource forks and flags | preserved where supported |
| unknown metadata TLV | skipped |
| metadata at size limit | accepted, above limit rejected |

### 4.5 Corruption and malformed input

| Case | Expected |
| --- | --- |
| truncated at every field boundary | typed error, no panic |
| bit flip in preamble | clear format error |
| bit flip in block payload | CRC error, no partial write |
| bit flip in index | index error, sequential fallback |
| bad magic | format error |
| bad CRC | integrity error, exit code 3 |
| length fields at u32 max | rejected before allocation |
| negative or overflowing offsets | rejected |
| overlapping extents | rejected |
| entry count above limit | rejected |
| unknown codec or filter | unsupported error, exit code 6 |
| unknown critical flag | rejected |
| unknown minor version | accepted with warning when safe |
| unknown optional TLV | skipped |
| index offset outside file | rejected |
| footer missing or corrupt | sequential scan fallback |
| zip bomb ratio | extraction stopped at limit |
| nested archive | not auto extracted |

### 4.6 Encryption

| Case | Expected |
| --- | --- |
| correct password | round trips |
| wrong password | exit code 4, no output |
| empty password | rejected by policy |
| tampered header | key check fails, exit code 4 |
| tampered ciphertext | AEAD failure, exit code 3 |
| truncated tag | AEAD failure |
| nonce prefix reuse in tests | writer refuses |
| KDF parameters at limits | accepted or clear error |

### 4.7 I/O and environment

| Case | Expected |
| --- | --- |
| destination disk full | typed error, partial file removed |
| permission denied | typed error, no panic |
| read only destination | typed error |
| interrupted extraction | cleanup, no corrupt file left |
| stdout closed early | no panic, exit code reflects EPIPE |
| stdin archive stream | works when index is present |
| concurrent extraction to same dir | conflicts detected |
| locale and timezone changes | output unchanged |
| paths with spaces and quotes | handled everywhere |

### 4.8 CLI

| Case | Expected |
| --- | --- |
| no arguments | usage on stderr, exit code 2 |
| unknown flag | usage error, exit code 2 |
| conflicting flags | rejected before work starts |
| missing archive | exit code 5 |
| existing output | never overwrite unless asked |
| `--json` output | valid JSON, stable schema |
| exit codes | match the table in cli.md |

### 4.9 Determinism

| Case | Expected |
| --- | --- |
| same input twice | byte identical output |
| thread count 1 vs 8 | byte identical output |
| reproducible flag | timestamps zero, entries sorted |
| platform differences | portable archives identical |

## 5. Fuzzing

Targets:

- preamble and header parser
- block header and payload decoder
- index parser and extent resolution
- metadata TLV parser
- full archive open and extract on a scratch directory
- encryption header and AEAD verification

Rules:

- Every fuzz target starts from a valid seed corpus checked into `fuzz/seeds`.
- Crashes and timeouts are bugs, including memory growth beyond the limit.
- CI runs a 60 second smoke per target on parser changes, and a longer
  nightly run.
- A found crash becomes a regression test before the fix is merged.

## 6. Differential testing

A simple, slow reference decoder lives in `padhet-core` behind a feature
flag. Property tests decode every generated archive with both decoders and
compare output. This catches optimizations that diverge from the spec.

## 7. Golden fixtures

Small archives with known bytes lock the format:

- empty archive
- one file, store mode
- one file, balanced mode
- directory plus file plus symlink
- encrypted archive with a fixed test password, once encryption lands
- archive with unknown optional TLV

The fixtures use a fixed archive id, creation time, block size, and codec, so
the bytes do not depend on the clock. The unknown TLV fixture is a generated
archive with one optional TLV injected into its index record.

Regenerate all fixtures with:

```sh
cargo test -p padhet-core --lib regenerate_golden_fixtures -- --ignored
```

Review the byte diff before committing. CI never regenerates fixtures. Update
them only when the format version changes, in a dedicated pull request with a
spec update.

## 8. Benchmarks and regression

- `criterion` benchmarks for codec modes and format parsing.
- `hyperfine` for end to end CLI runs.
- A pinned corpus manifest with checksums, downloaded by `xtask`.
- CI stores results and fails a pull request that regresses decode speed by
  more than 10% or ratio by more than 1% on the benchmark corpus, unless the
  pull request is labeled `bench-ok`.

## 9. CI matrix

| Job | Platforms | Contents |
| --- | --- | --- |
| fmt | Linux | `cargo fmt --check` |
| clippy | Linux, macOS, Windows | `-D warnings` |
| test | Linux, macOS, Windows | unit, property, integration, CLI |
| msrv | Linux | build and test on minimum Rust |
| fuzz-smoke | Linux | 60 seconds per target |
| bench | Linux | ratio and speed report on main |
| docs | Linux | `cargo doc` with warnings denied |

All jobs must pass before merge. Cache cargo registry and target directories.

## 10. Acceptance criteria

Before 1.0:

- every row in the edge case matrix has a test or a documented decision
- no panics on arbitrary input after 24 hours of fuzzing
- full corpus round trip in every mode
- corrupt archive handling produces typed errors and correct exit codes
- benchmarks published with methodology and hardware
