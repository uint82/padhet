# Padhet

Padhet is an open source, cross-platform command line archiver and Rust
library. It ships its own container format, `.pdh`, designed for strong
compression, safe extraction, and long term archival.

Status: pre-alpha, design phase. The codec and CLI are not implemented yet.

## Why another archiver

ZIP is everywhere, but its compression core (deflate) is from 1993. RAR is
strong but proprietary. 7z is good but its format and UX show their age.
Padhet aims for a modern format with:

- ratio that beats ZIP on every compressible input
- ratio competitive with, and often better than, RAR5 at max mode
- predictable, safe behavior on hostile archives
- a clean library API and a scriptable CLI
- one format on Linux, macOS, and Windows, x86_64 and ARM64

## Targets

| Metric | Target |
| --- | --- |
| vs ZIP (deflate) | 30% or more smaller on text, source, logs, executables |
| vs RAR5 max | 10-20% smaller on text, source, logs, executables |
| Incompressible input | no more than 0.1% plus fixed header overhead |
| Balanced mode decode | 100 MB/s target, 50 MB/s minimum |
| Max mode decode | 5 MB/s minimum, documented |
| Safety | no path traversal, no silent overwrite, fuzz clean |

## Planned CLI

```text
pdh create archive.pdh dir/ file.txt
pdh extract archive.pdh
pdh list archive.pdh
pdh test archive.pdh
```

These commands are planned, not implemented.

## Design

- [Design overview](docs/design/overview.md)
- [Container format](docs/design/format.md)
- [Codec pipeline](docs/design/codec.md)
- [CLI specification](docs/design/cli.md)
- [Testing strategy](docs/design/testing.md)

## Building

Requires Rust 1.85 or newer.

```sh
cargo build
cargo test
```

The workspace contains the `padhet-core` and `padhet-cli` crates plus `xtask`,
the development task runner. Fetch the benchmark corpus and run the reference
tools with:

```sh
cargo xtask corpus fetch
cargo xtask bench
```

See [bench/README.md](bench/README.md) for details.

## TODO

Progress tracking. Update this list in the same pull request that changes
status.

### Phase 0: foundation

- [x] Design overview
- [x] Container format draft
- [x] Codec design
- [x] CLI design
- [x] Testing strategy
- [x] Contribution guide
- [x] CI pipeline
- [x] Cargo workspace scaffolding
- [x] Benchmark harness and corpus manifest

### Phase 1: core codec

- [x] Range coder with unit tests
- [x] LZ77 match finder (hash chains)
- [x] Optimal parser
- [x] Balanced block codec with entropy-coded tokens
- [x] Store and fast modes
- [x] Round-trip property tests
- [x] Fuzz targets for block codec

### Phase 2: container

- [x] `.pdh` writer
- [x] `.pdh` reader with streaming
- [x] Entry index and random access
- [x] Metadata: permissions, timestamps, symlinks, hardlinks
- [ ] Path safety and resource limits
- [ ] Golden format fixtures

### Phase 3: performance

- [ ] Balanced mode at zstd -19 parity
- [ ] Max mode with context mixing
- [ ] SIMD match finder
- [ ] Benchmarks vs ZIP, RAR5, 7z, zstd
- [ ] Incompressible data guard

### Phase 4: features

- [ ] Encryption (XChaCha20-Poly1305, Argon2id)
- [ ] Multithreaded encode and decode
- [ ] Append and update
- [ ] Recovery record (optional, post 1.0)

### Phase 5: hardening and release

- [ ] Full edge case suite from the testing matrix
- [ ] Fuzz corpus and CI smoke runs
- [ ] Security review
- [ ] Packaging: cargo, deb, rpm, brew, winget, scoop
- [ ] 1.0 release

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md). Small pull requests, conventional
commits, tests required for behavior changes.

## License

To be decided. Dual MIT OR Apache-2.0 is the current proposal.
