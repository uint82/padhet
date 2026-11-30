# Padhet design overview

Status: draft
Last updated: 2026-11-28

## 1. Problem

Existing archivers force a tradeoff. ZIP is universal but weak. RAR is strong
but proprietary. 7z is strong but its format, metadata model, and CLI feel
dated. None of them combine strong ratio, a safe modern format, a clean
library, and a scriptable CLI in one open source tool.

Padhet is a CLI archiver and Rust library with a new container format,
`.pdh`. It competes on ratio against ZIP and RAR5, on safety against every
archive parser that has ever been exploited, and on simplicity against
formats that accumulated thirty years of flags.

## 2. Goals

Version 1 goals:

- Beat ZIP (deflate) by 30% or more on text, source, logs, and executables.
- Beat RAR5 max mode by 10-20% on the same classes of data.
- Never expand incompressible data beyond fixed header overhead.
- Decode balanced mode at 100 MB/s target, 50 MB/s minimum.
- Provide max mode with context mixing, decoding at 5 MB/s or more.
- Preserve the metadata users actually rely on: paths, permissions,
  timestamps, symlinks, hardlinks, sparse files, and platform extensions.
- Reject hostile archives safely: no path traversal, no symlink escape, no
  silent overwrite, bounded memory and output.
- One codebase for Linux, macOS, and Windows, on x86_64 and ARM64.
- A documented format with an independent reference decoder.

## 3. Non-goals

Not planned for version 1:

- GUI or desktop integration. The product is a CLI and a library.
- Windows Explorer, Finder, or Linux file manager extensions.
- In-place archive update. Version 1 supports append only.
- Content defined deduplication. Space is reserved in the format.
- Mobile or WASM targets.
- Compatibility with RAR or ZIP containers. Import and export may come later.
- Recovery records. Reserved in the format, implemented after 1.0.

## 4. Constraints

- Language: Rust, stable toolchain. MSRV to be decided and pinned in CI.
- No `unsafe` outside small, documented modules.
- Permissive dependencies only: MIT, Apache-2.0, BSD, ISC, Zlib. No GPL.
- Minimal dependency tree, especially in the core crate.
- Format must be implementable by a third party from the spec alone.
- All behavior must be deterministic. The same input, settings, and version
  produce the same bytes, independent of thread count.
- No telemetry, no network access at runtime.

## 5. Architecture

Cargo workspace:

| Crate | Responsibility |
| --- | --- |
| `padhet-core` | format, codec, filters, crypto, metadata, safety limits |
| `padhet-cli` | `pdh` binary, argument parsing, progress, exit codes |
| `padhet-capi` | C ABI bindings, after 1.0 |
| `xtask` | benchmarks, corpus download, release checks |

`padhet-core` has no CLI or terminal dependencies. Its modules:

| Module | Responsibility |
| --- | --- |
| `format` | preamble, header, blocks, index, footer, versioning |
| `codec` | LZ77, entropy coder, context mixing, mode selection |
| `filter` | x86 BCJ, delta, content detection |
| `crypto` | AEAD, Argon2id, key handling |
| `meta` | portable metadata plus platform TLVs |
| `safety` | path validation, ratio limits, resource budgets |
| `extract` | extraction planning, collision checks, and writes |
| `io` | streaming reader and writer traits |

The CLI and library share one extraction pipeline. The CLI only adds parsing,
progress, and user facing errors.

## 6. Format

The container is block based with a trailing index. See
[format.md](format.md) for the byte layout. Key properties:

- streaming creation, header first, index last
- per block codec and filter identifiers for forward compatibility
- solid groups for ratio, extents for random access
- encrypted headers and blocks using XChaCha20-Poly1305
- documented metadata matrix across operating systems
- hard limits on paths, block sizes, entry counts, and expansion ratio

## 7. Codec

Four modes share one block format: store, fast, balanced, max. See
[codec.md](codec.md). Summary:

- fast: LZ4 class, 400 MB/s or more, ratio near zstd -1
- balanced: LZ77 with optimal parsing and a range coder, zstd -19 class ratio
- max: context mixing with a match model, RAR5 and beyond
- store: raw fallback selected automatically for incompressible blocks

## 8. CLI

Binary name `pdh`. Commands: create, extract, list, test, info, append, and a
hidden bench command for development. See [cli.md](cli.md). Safety defaults:

- never overwrite without an explicit flag
- reject absolute paths, `..`, and symlink escapes
- strip setuid and setgid unless explicitly preserved
- bound decompression ratio and total output size

## 9. Security model

The parser is treated as hostile input. Every length, offset, count, and
identifier is validated before use. The decoder never allocates based on an
untrusted length without a limit check. Extraction validates the final path
after resolving symlinks. Tests include truncation at every field boundary,
bit flips, and adversarial size fields. Fuzzing runs in CI on every parser
change.

## 10. Milestones

### M0 Foundation

- design docs, contribution guide, CI, workspace scaffolding
- benchmark harness with a pinned corpus manifest
- Acceptance: CI green on Linux, macOS, and Windows; harness produces a
  report for Silesia and the real world corpus.

### M1 Core codec

- range coder, LZ77 match finder, optimal parser, store and fast modes
- Acceptance: byte exact round trip on the full corpus and on random data;
  no expansion on random data; balanced beats gzip -9.

### M2 Container

- reader and writer for `.pdh`, streaming, index, random access, metadata
- Acceptance: metadata round trip on all three platforms; truncated archives
  fail with typed errors, never panics.

### M3 Competitive baseline

- balanced mode tuned
- Acceptance: within 2% of zstd -19 ratio on Silesia at 50 MB/s or more
  decode; 30% better than ZIP on text and source.

### M4 Max mode

- context mixing, match model, mixer, SSE stages
- Acceptance: 10-20% better than RAR5 on text, source, and logs; decode at
  5 MB/s or more; documented memory ceiling.

### M5 Encryption

- XChaCha20-Poly1305, Argon2id, encrypted headers and index
- Acceptance: wrong password and tampered data fail closed; fuzz clean.

### M6 Hardening

- full edge case suite, resource limits, security review
- Acceptance: no panic and no out of bounds read in 24 hours of fuzzing;
  every case in the testing matrix has a test or a documented decision.

### M7 Release 1.0

- packaging, man pages, format freeze, reference decoder
- Acceptance: reproducible builds, signed artifacts, published spec.

## 11. Risks

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Max mode too slow to be usable | low adoption of best ratio | keep balanced mode competitive, document speed |
| Context mixing complexity | schedule and correctness | build on the balanced codec, isolate models, ablate each addition |
| Metadata matrix | platform bugs | explicit matrix, per OS tests, document dropped fields |
| Parser vulnerabilities | security incident | fuzzing, limits, typed errors, security review before 1.0 |
| Scope creep | never shipping | non-goals list, milestones with acceptance criteria |
| Patent exposure | legal risk | use published techniques, legal review before 1.0 |
| Benchmark overfitting | dishonest claims | hold out corpora, publish methodology, run on user data |

## 12. Open questions

- License: MIT, Apache-2.0, or dual MIT OR Apache-2.0.
- MSRV policy: latest stable minus two, or a fixed older baseline.
- Minimum supported OS versions, especially Windows 10 versus 11.
- Default solid group size: 8 MiB is the proposal.
- Whether encryption is opt in only or also offered with a generated
  passphrase.
- Whether the C ABI crate ships with 1.0 or later.
