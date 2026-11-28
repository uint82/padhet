# Benchmarks

Padhet has no codec yet, so these benchmarks measure established tools. They
give us a baseline to compare against once our own codec exists, and they keep
the corpus and the measurement method fixed while the implementation changes.

The runner lives in `xtask`:

```sh
cargo xtask corpus list
cargo xtask corpus fetch
cargo xtask bench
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
cargo xtask bench --corpus calgary --tool zstd-1 --runs 3 --warmup 1
cargo xtask bench --json bench/results/local.json
```

`--corpus` and `--tool` accept repeated values. With neither flag, every corpus
and every tool runs. Defaults are 3 timed runs and 1 warmup run. Results go to
stdout as Markdown; `--json` also writes the same data as JSON.

The tools must be installed and on `PATH`:

| Tool | Command |
| --- | --- |
| zstd-1 | `zstd -1` |
| zstd-19 | `zstd -19 -T1` |
| gzip-9 | `gzip -9` |
| xz-9e | `xz -9e -T1` |
| 7z-9 | `7z a -t7z -mx=9 -mmt=1` |

The report records the version string each tool prints, because results from
different versions are not comparable.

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
a deadlock when a pipe buffer fills.

## JSON output

```json
{
  "schema": 1,
  "generated_at_unix": 1795903852,
  "os": "linux",
  "arch": "x86_64",
  "runs": 3,
  "warmup": 1,
  "tools": [
    {
      "name": "zstd-1",
      "version": "*** Zstandard CLI (64-bit) v1.5.7, by Yann Collet ***",
      "compress": "zstd -1 -q -f -o {out} {in}",
      "decompress": "zstd -d -q -f -o {out} {in}"
    }
  ],
  "results": [
    {
      "corpus": "calgary",
      "file": "BOOK1",
      "tool": "zstd-1",
      "input_bytes": 768771,
      "compressed_bytes": 312000,
      "ratio": 2.46,
      "compress_mbps": 400.0,
      "decompress_mbps": 800.0
    }
  ]
}
```

The schema is versioned. Adding fields is backwards compatible; renaming or
removing one requires a new version.

## Limits

- Only wall-clock time is measured. Peak memory, CPU time, and instruction
  counts are not.
- Reference tools are single-threaded here so the numbers compare fairly.
- The corpus is small by modern standards. It is meant to catch regressions and
  guide design, not to predict performance on every workload.
- Results depend on the machine, the filesystem, and the tool versions. Keep
  those fixed when comparing runs.
