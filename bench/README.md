# Benchmarks

The harness runs Padhet's own `pdh` binary and established tools on the fixed
corpus. `pdh` is built in release mode when selected, so the same report shows
where the codec stands against the reference tools. The corpus and the
measurement method stay fixed while the implementation changes.

The runner lives in `xtask`:

```sh
cargo xtask corpus list
cargo xtask corpus fetch
cargo xtask bench
cargo xtask gap
```

## Corpus

`corpus.toml` pins every download by URL, SHA-256, and size. Fetched files live
under `bench/corpus/` and are not committed. `cargo xtask corpus fetch` downloads
missing files, checks the digest, and extracts archives safely. `cargo xtask
corpus verify` rechecks the files on disk without downloading.

The corpus covers classic compression benchmarks and a few files from everyday
use:

| Name | Contents | License |
| --- | --- | --- |
| calgary | Calgary Corpus, small text and binary files | Unknown, not redistributed |
| canterbury | Canterbury Corpus, small text and binary files | Unknown, not redistributed |
| enwik8 | First 100 MB of the English Wikipedia XML dump | CC BY-SA 3.0 |
| silesia | Silesia Corpus, mixed real-world data | Unknown, not redistributed |
| apache-logs | Apache access logs from the Elastic examples | Apache-2.0 |
| json-large-file | Large JSON document from json-iterator test data | MIT |
| rfc9110 | HTTP Semantics RFC as PDF | IETF Trust |
| earth-apollo17 | The Earth seen from Apollo 17, JPEG | Public domain (NASA) |
| rust-iterator | Rust core iterator trait source | MIT OR Apache-2.0 |
| tokio-crate | Compressed tokio crate archive | MIT |

Corpora with an `archive` entry are extracted into `bench/corpus/<name>/`; the
archive file itself is not benchmarked. Corpora with explicit `files` entries
benchmark those files directly.

## Running

```sh
cargo xtask bench --corpus calgary --tool pdh --runs 3 --warmup 1
cargo xtask bench --corpus calgary --tool zstd-1 --runs 3 --warmup 1
cargo xtask bench --json bench/results/local.json
```

`--corpus` and `--tool` accept repeated values. With neither flag, every corpus
and tool runs. Defaults are 3 timed runs and 1 warmup run. Results go to stdout
as Markdown; `--json` also writes the same data as JSON.

The gap report is a focused run of `pdh` at 8, 32, and 64 MiB block sizes
on Silesia and enwik8. It defaults to one timed run with no warmup because the
full run is slow:

```sh
cargo xtask gap --json bench/results/gap.json
cargo xtask gap --corpus enwik8 --runs 3 --warmup 1
```

`--corpus`, `--runs`, `--warmup`, and `--json` behave as they do for `bench`.
The report measures stored block payload bytes, excluding block headers,
metadata, and the index. It records aggregate payload ratio, worst file,
encode and decode throughput, peak RSS, block count, and block boundaries.
Boundaries are blocks minus one per file: a file that fits in one block
exercises no block boundary. Peak RSS comes from `wait4` on Linux; other
platforms report `n/a`.

`pdh` is built automatically with
`cargo build --release --locked -p padhet-cli` when it is selected. The other
tools must be installed and on `PATH`:

| Tool | Command |
| --- | --- |
| pdh | `pdh create --mode balanced`, `pdh extract -C` |
| zstd-1 | `zstd -1` |
| zstd-19 | `zstd -19 -T1` |
| gzip-9 | `gzip -9` |
| xz-9e | `xz -9e -T1` |
| 7z-9 | `7z a -t7z -mx=9 -mmt=1` |

The report records the version string each tool prints, because results from
different versions are not comparable. It also records the block size and
history behavior for each tool. `pdh` uses balanced mode and its default 8 MiB
block size. Its archive includes the header, metadata, and index, so the ratio
is for the whole archive, not payload bytes alone.

## Method

For each file and tool the runner:

1. Compresses the file in a temporary directory and times the whole process.
2. Decompresses the archive and times the whole process.
3. Compares the decompressed bytes with the input and fails on a mismatch.

Warmup runs are discarded; the fastest remaining run is reported. Best-of-N
estimates the tool's own cost: on a busy machine the fastest run is the one
least disturbed by scheduling and page-cache noise. Timings are wall-clock and
include process startup, so small files are dominated by overhead. Throughput
uses the uncompressed input size divided by the elapsed time, in decimal
megabytes per second. Compression ratio is input bytes divided by compressed
bytes; an empty input reports 1.0.

Each run uses a fresh temporary directory. Tools run with the input file's
directory as their working directory and receive a bare file name, so archives
do not record absolute paths. Tools that read stdin or write stdout get a file
handle instead of a pipe, which keeps the I/O in the measured process and avoids
a deadlock when a pipe buffer fills. Tools that write to a directory, such as
`pdh extract`, get a fresh extraction directory before each run.

History behavior is reported per tool. `pdh` resets history at each block, zstd
carries history across blocks, and gzip, xz, and 7z are single streams.

## Summary metrics

The report groups results by corpus and tool:

- Aggregate ratio is total input bytes divided by total compressed bytes. A
  large file can dominate it.
- Geometric mean is `exp(mean(ln(per-file ratio)))`. Every file gets the same
  weight, so many small files cannot be hidden by one large file.
- Worst file is the lowest per-file ratio. Ties break by file name.

Use both ratios. Aggregate ratio answers how many bytes a corpus needs;
geometric mean answers how consistently the tool does across files. The worst
file shows where it falls short.

## Run context

The report records the command line, CPU, available logical cores, memory,
kernel, OS, architecture, and each tool version. It reads hardware details from
`/proc` on Linux and from `sysctl` on macOS. Windows uses the processor
identifier and `wmic` when available. Missing fields are null. Compare runs only
when the command line, hardware, tool versions, and settings match.

## JSON output

```json
{
  "schema": 1,
  "generated_at_unix": 1795903852,
  "os": "linux",
  "arch": "x86_64",
  "command_line": "target/debug/xtask bench --corpus calgary",
  "hardware": {
    "cpu": "AMD Ryzen 7 5800X 8-Core Processor",
    "logical_cores": 16,
    "memory_bytes": 17179869184,
    "kernel": "6.10.0"
  },
  "runs": 3,
  "warmup": 1,
  "tools": [
    {
      "name": "pdh",
      "version": "pdh 0.1.0 (format 0.1)",
      "block_size": 8388608,
      "history": "resets_per_block",
      "compress": "pdh create --mode balanced {out} {in}",
      "decompress": "pdh extract -C {out} {in}"
    }
  ],
  "results": [
    {
      "corpus": "calgary",
      "file": "BOOK1",
      "tool": "pdh",
      "input_bytes": 768771,
      "compressed_bytes": 261000,
      "ratio": 2.95,
      "compress_mbps": 0.8,
      "decompress_mbps": 15.6
    }
  ],
  "summaries": [
    {
      "corpus": "calgary",
      "tool": "pdh",
      "files": 14,
      "input_bytes": 3145728,
      "compressed_bytes": 864512,
      "aggregate_ratio": 3.63,
      "geometric_mean": 3.60,
      "worst_file": "GEO",
      "worst_ratio": 1.70
    }
  ]
}
```

The schema is versioned. Adding fields is backwards compatible; renaming or
removing one requires a new version.

## Limits

- The bench report measures wall-clock time only. The gap report also records
  peak RSS; CPU time and instruction counts are not measured.
- `pdh` ratio uses the whole archive, including container metadata. The gap
  report measures payload bytes separately.
- Reference tools are single-threaded here so the numbers compare fairly.
- The corpus is small by modern standards. It is meant to catch regressions and
  guide design, not to predict performance on every workload.
- Results depend on the machine, the filesystem, the tool versions, and the
  command line. Keep those fixed when comparing runs. On Linux, pin the process
  to one core and use the performance governor when a run needs to be stable.
