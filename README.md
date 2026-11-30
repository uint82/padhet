# Padhet

Padhet is an open source, cross-platform command line archiver and Rust
library. It ships its own container format, `.pdh`, designed for strong
compression, safe extraction, and long term archival.

Status: alpha. `pdh` can create, list, inspect, verify, and extract `.pdh`
archives on Linux, macOS, and Windows. The format and CLI may change before
1.0. Encryption, append, recovery, threading, and max mode are not implemented.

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

## CLI (alpha)

Build the binary from the workspace:

```sh
cargo build --release
target/release/pdh --help
```

Or install it from this checkout:

```sh
cargo install --path crates/padhet-cli
```

| Command | Purpose |
| --- | --- |
| `pdh create <archive> <paths...>` | Create an archive from files and directories. |
| `pdh extract <archive>` | Extract every entry. |
| `pdh list [--json] <archive>` | List entries as text or JSON lines. |
| `pdh info <archive>` | Show header fields and totals. |
| `pdh test <archive>` | Verify entry data and CRCs. |

```sh
pdh create backup.pdh projects/ notes.txt
pdh list backup.pdh
pdh test backup.pdh
pdh extract backup.pdh -C /tmp/backup
```

`create` uses balanced compression by default. Use `--mode store`, `--mode
fast`, or `--mode balanced` to choose another mode, and `--force` to replace an
existing archive.

`extract` defaults to the current directory. Existing paths are skipped unless
`--overwrite always` is set. `--overwrite ask` prompts only when stdin is a
terminal and otherwise skips like `never`. `--preserve all|mode|none` controls
mode and mtime restoration. Absolute paths, `..` components, and links that
resolve outside the extraction root are rejected.

Results go to stdout and diagnostics go to stderr. Exit codes are stable; see
the [CLI specification](docs/design/cli.md) for the full list. Run `pdh
<command> --help` for every option supported by this build.

Selected-entry extraction, max mode, encryption, append, recovery, and
threading are not implemented yet.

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

Run the whole-file gap report with `cargo xtask gap`. See
[bench/README.md](bench/README.md) for details.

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
- [x] Path safety and resource limits
- [x] Golden format fixtures

### Phase 2.5: CLI and safe extraction

Ship a usable `pdh` before performance work. Each code step is one focused
pull request.

- [x] Open an issue to approve the CLI and test dependencies (`clap`,
  `assert_cmd`, `predicates`, `tempfile`).
- [x] Add the CLI skeleton: subcommands, `--help`, `--version`, stdout for
  data, stderr for diagnostics, TTY-aware color and progress, one error type,
  and the exit codes from `docs/design/cli.md`.
- [x] Add CLI integration tests that run the real binary in temporary
  directories and assert stdout, stderr, and exit codes.
- [x] Add streaming file input to `padhet-core` so `create` does not read whole
  files into memory.
- [x] Add `pdh create`: walk paths, normalize stored paths to NFC, record mode,
  mtime, uid and gid where available, and link targets, handle directories,
  files, symlinks, and hardlinks, sort entries, default to balanced mode and
  defer solid and filters until the writer supports them, refuse to replace an
  existing archive without an explicit flag, and publish with a temporary file
  in the destination directory, sync it, and rename.
- [x] Add `pdh list`: readable human output and `--json` with stable field
  names.
- [x] Add `pdh info`: header fields, entry count, and total size.
- [x] Add `pdh test`: read every entry, verify CRCs, and exit 3 on integrity
  failure.
- [x] Add extraction planning: resolve the extraction root, validate every
  name and link target, require hardlink targets to name extracted entries,
  enforce entry count, size, and ratio limits, reject device, FIFO, and socket
  entries, and check collisions before writing.
- [x] Add extraction writes: create directories first, open files with
  no-follow semantics, create hardlinks after files and symlinks last, publish
  each file with a temporary file in the target directory plus rename, clean up
  on failure, and apply mode and mtime with setuid and setgid stripped by
  default.
- [x] Add `pdh extract`: `-C`, `--overwrite never|always|ask`, and `--preserve`.
  Default to never overwriting.
- [x] Add edge case tests: empty archive, spaces and Unicode, absolute and
  Windows-reserved paths, traversal, symlink and hardlink escape, duplicate
  entries, overwrite refusal, truncated archive, permissions, partial
  extraction cleanup, JSON output, TTY-aware progress, stdout/stderr
  separation, and exit codes.
- [x] Document the alpha CLI in the README and mark this phase complete.

Acceptance: `pdh create`, `list`, `extract`, `test`, and `info` work on Linux,
macOS, and Windows; no path escapes; no silent overwrite; exit codes match
`docs/design/cli.md`. Encryption, max mode, append, recovery, and threads stay
out of this phase.

### Phase 3: performance

Measure the gap before deciding how to close it, and settle ratio before
speed. Each code change is one pull request.

- [x] Balanced mode within 2% of zstd -19 per block (default 8 MiB)
- [x] Incompressible data guard: store a block when compression does not
  shrink it.
- [x] Benchmark harness: add `pdh` create and extract end to end; report
  block size and history semantics; add per-corpus aggregate ratio,
  per-file geometric mean, and worst file; record command line, versions,
  and hardware.
- [x] `pdh create --block-size`: expose the existing header field (default
  8 MiB, max 64 MiB). Do not reuse `--solid-size`; it is a different setting.
- [x] Whole-file gap report at 8, 32, and 64 MiB on Silesia and enwik8.
  Record payload ratio, worst file, encode and decode speed, peak memory,
  and the number of block boundaries exercised.
- [ ] Decide the history strategy in `docs/design/codec.md` and `format.md`:
  larger default block, bounded cross-block carry, or both. No behavior
  change before this lands.
- [ ] Balanced mode within 2% of zstd -19 across whole files, at 50 MB/s or
  more decode. Define it as payload bytes per file, aggregated per corpus.
- [ ] Add ZIP and RAR5 to the benchmark tools and capture the pre-max
  baseline.
- [ ] Max mode with context mixing, 10-20% better than RAR5 on text, source,
  and logs, at 5 MB/s or more decode.
- [ ] SIMD match finder, with no ratio regression.
- [ ] Final benchmarks vs ZIP, RAR5, 7z, zstd, including peak memory, exact
  commands, hardware, and tool versions.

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
