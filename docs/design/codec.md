# Codec pipeline

Status: draft
Last updated: 2026-11-28

The codec turns a block of raw bytes into a compressed block and back. All
modes share the same block framing, so an archive can mix modes per block.

## 1. Modes

| Mode | Id | Ratio target | Encode speed | Decode speed | Memory |
| --- | --- | --- | --- | --- | --- |
| store | 0 | 1.0 | very high | very high | none |
| fast | 1 | zstd -1 class | 400 MB/s or more | 800 MB/s or more | 16 MiB |
| balanced | 2 | zstd -19 class | 5-20 MB/s | 50-100 MB/s | 256 MiB |
| max | 3 | 10-20% better than RAR5 | 0.5-2 MB/s | 5-20 MB/s | 1 GiB |

Memory figures are per worker and are documented in the CLI help. The max
mode budget is a ceiling, not a goal.

## 2. Pipeline

Encoding a block:

1. Detect content type and choose a filter, or none.
2. Apply the filter to the raw bytes.
3. Estimate compressibility. If the estimated gain is under 0.5%, store raw.
4. Compress with the selected mode.
5. If the result is not smaller than raw, store raw.
6. Write the block header with codec, filter, lengths, and CRC32C.

Decoding reverses the steps: verify AEAD tag if encrypted, decompress,
verify CRC32C, inverse filter.

## 3. Filters

| Id | Filter | Applied to |
| --- | --- | --- |
| 0 | none | everything |
| 1 | x86 BCJ | x86 and x86_64 executables |
| 2 | delta | structured binary records, some images |

Detection uses file magic and a short entropy and byte pattern sample. A
filter is applied only when confidence is high, because a wrong filter hurts
ratio. Filters must be exactly invertible and are covered by round trip
tests on every corpus file.

Additional filters are a format level decision, since the id space is part
of the spec.

## 4. Fast mode

- 4 byte hash table, single candidate match, greedy parse with a small lazy
  step.
- 4 MiB window.
- Literals and matches coded with a simple adaptive range coder or a static
  Huffman table, whichever wins per block.
- Target: zstd -1 ratio and speed class, useful for everyday archives.

## 5. Balanced mode

The workhorse. It must be within 2% of zstd -19 ratio per block while
decoding at 50 MB/s or more.

- 64 MiB window, binary tree match finder keyed on four byte hashes and
  capped at 128 comparisons per position. The window cannot outlive the
  block, so match history resets at each block boundary.
- Optimal parsing with dynamic programming over an 8 KiB lookahead window.
  Prices come from the entropy model and are refreshed at batch boundaries.
- Each parse node keeps its coder state and four recent distances, so a
  match is priced as a rep exactly when the encoder will code it as one. The
  parser also probes those distances itself, because the finder can miss a
  rep that the decoder already knows.
- Binary adaptive range coder, 11 bit probabilities, shift 5.
- Contexts modeled on the LZMA design, which is public domain:
  - is_match per state and position state
  - literal coder with lc and lp parameters, default 3 and 0
  - match length low, mid, and high coders
  - distance slot, direct bits, and align bits
  - four recent distances (rep0 to rep3)
- Optional delta of the distance or length streams is not used; keep the
  model simple and fast.

Balanced mode is expected to match or slightly beat LZMA2 on text and source.

## 6. Max mode

Max mode trades speed for ratio using context mixing on top of the balanced
LZ parse.

- Bit level prediction. Every bit is predicted by several models, mixed
  logistically, and refined by SSE/APM stages.
- Models:
  - order 0 to order 4 byte contexts, hashed
  - sparse contexts (skip grams) for text
  - word model for natural language and source code
  - match model driven by the LZ match finder, strong on repeated data
  - position and record models for structured binary data
- Mixer: online logistic mixing with per context weight sets. A small
  neural mixer, not a deep network.
- The LZ parse supplies candidate matches; the context model codes literals
  and match decisions.
- Speed controls: model set, hash table sizes, and mixer count are selected
  by level so users can trade ratio for time.

Max mode is the only mode allowed to exceed the balanced memory budget, and
it must fail cleanly when the budget cannot be allocated.

## 7. Entropy coding

- Range coder for all modes. It is well understood, patent free in its
  arithmetic form, and fast enough.
- Adaptive binary probabilities with a fixed shift. Optional count based
  adaptation for max mode.
- No ANS in version 1. Revisit only if decode speed becomes the bottleneck
  and patent review is clean.

## 8. Parallelism and determinism

- Blocks are independent. Block boundaries depend only on settings, never on
  thread count or scheduling.
- Encoding distributes blocks across workers and writes them in order.
- Decoding uses an ordered pipeline: N workers decode ahead, one writer
  consumes in order.
- `--reproducible` zeroes timestamps and sorts entries. Combined with fixed
  block boundaries, output is byte identical across runs and thread counts.

## 9. Error handling

- A block that fails CRC or AEAD is a hard error. There is no silent partial
  output for that block.
- A block whose declared lengths exceed limits is rejected before allocation.
- A codec that produces output larger than `raw_len` is a bug and aborts the
  block.
- The decoder never trusts `stored_len`, `raw_len`, or `entry_id` without
  validation.

## 10. Benchmarks

Corpora: Silesia, enwik8, Canterbury, Calgary, and a real world mixed set
(source trees, logs, JSON, executables, PDFs, images, already compressed
archives). Results are reported as ratio, encode MB/s, decode MB/s, and peak
memory, with the exact command line and hardware.

Acceptance targets:

- fast: within 10% of zstd -1 ratio at comparable speed
- balanced, per block: within 2% of zstd -19 ratio (default 8 MiB blocks),
  decode 50 MB/s or more
- balanced, whole file: within 2% of zstd -19 ratio; independent blocks
  reset match history, so this needs cross-block history or larger blocks
- max: 10-20% better than RAR5 on text, source, and logs
- store: zero expansion beyond the fixed block header

Ratios compare compressed payload bytes, not archive headers or indexes. Each
result states whether match history crosses block boundaries, because zstd
keeps its window across blocks and padhet does not.

## 11. Patents and provenance

- Range coding and arithmetic coding: expired patents, safe.
- LZMA design and SDK: public domain, used as a reference for balanced mode.
- Context mixing and PAQ family: published techniques, clean room
  implementation.
- BCJ filters: public domain via the LZMA SDK.
- Legal review before 1.0. Do not copy code from GPL or unknown licensed
  projects.

## 12. Open questions

- How many models can max mode afford before decode drops below 5 MB/s?
- Is a static dictionary for small files worth the format complexity?
- Should balanced mode offer an optional large window (256 MiB) for archival?
- Do we need a separate "text" filter for source code, or does the word model
  cover it?
