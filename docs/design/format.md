# The .pdh container format

Status: draft, format version 0.1
Last updated: 2026-11-28

This document is the normative reference for the `.pdh` container. A third
party must be able to write a compatible reader from this document alone.

## 1. Design principles

- Streaming: an archive can be written and read sequentially without seeking.
- Block based: independent blocks allow parallelism, random access, and
  forward compatible codecs.
- Extensible: unknown optional data is skipped, unknown critical data is
  rejected.
- Safe: every length and offset is validated before use.
- Deterministic: identical input, settings, and version produce identical
  bytes, independent of thread count.
- Self describing: codec, filter, metadata encoding, and encryption
  parameters are stored in the archive.

## 2. Primitives

- All fixed width integers are little endian.
- `u8`, `u16`, `u32`, `u64`, `i64` are unsigned and signed integers.
- Timestamps are `i64` milliseconds since the Unix epoch, UTC. Values before
  1970 are negative.
- CRC32C (Castagnoli) is used for fast integrity. The optional manifest uses
  SHA-256.
- Strings are byte strings. Portable archives store paths as UTF-8 in NFC
  normalization. Non UTF-8 names are allowed only with the `raw_paths` flag
  and are preserved only on platforms that support them.
- Reserved fields are written as zero and ignored by readers.

## 3. File layout

```text
+-------------------------------+
| Preamble            32 bytes  |
+-------------------------------+
| Archive header    variable    |
+-------------------------------+
| Block 0                       |
| Block 1                       |
| ...                           |
+-------------------------------+
| Entry index       variable    |
+-------------------------------+
| Footer              40 bytes  |
+-------------------------------+
```

The preamble is always plaintext. The archive header is plaintext unless the
`header_encrypted` flag is set. The index is plaintext unless the
`index_encrypted` flag is set. The footer is always plaintext.

## 4. Preamble

| Offset | Size | Field | Value |
| --- | --- | --- | --- |
| 0 | 8 | magic | `50 44 48 89 0D 0A 1A 0A` (`PDH` plus binary marker) |
| 8 | 2 | format_major | 0 |
| 10 | 2 | format_minor | 1 |
| 12 | 8 | flags | feature bits, see below |
| 20 | 4 | header_len | stored header length in bytes |
| 24 | 4 | header_crc32c | CRC32C of the stored header bytes |
| 28 | 4 | reserved | zero |

Flags:

| Bit | Name | Meaning |
| --- | --- | --- |
| 0 | header_encrypted | archive header is an AEAD message |
| 1 | index_encrypted | entry index is an AEAD message |
| 2 | has_manifest | SHA-256 manifest present in the index |
| 3 | raw_paths | archive contains non UTF-8 path bytes |
| 4 | reproducible | created timestamp and ordering are canonical |
| 5-63 | reserved | must be zero in version 0.1 |

If `header_encrypted` is set, `header_crc32c` still covers the stored
(ciphertext) bytes, so a reader can detect transport corruption before
attempting decryption.

## 5. Archive header

Plaintext fields:

| Size | Field | Notes |
| --- | --- | --- |
| 16 | archive_id | random UUIDv4 bytes |
| 8 | created_unix_ms | zero when `reproducible` |
| 4 | block_size | uncompressed target, default 8 MiB |
| 1 | default_codec | codec id, see section 6 |
| 1 | default_filter | filter id, see section 6 |
| 1 | default_level | mode specific level |
| 1 | metadata_version | metadata schema version |
| 1 | index_codec | codec id used for the index |
| 3 | reserved | zero |

If `header_encrypted`, the plaintext fields above are the AEAD plaintext and
the stored header is the ciphertext plus tag.

Encryption header, appended when any encryption flag is set:

| Size | Field | Notes |
| --- | --- | --- |
| 1 | kdf_id | 1 = Argon2id |
| 4 | kdf_mem_kib | memory cost, default 65536 |
| 4 | kdf_iters | time cost, default 3 |
| 1 | kdf_parallelism | default 1 |
| 16 | salt | random |
| 16 | nonce_prefix | random per archive |
| 16 | key_check | truncated SHA-256 of key and context string |

After the encryption header, zero or more TLVs may follow. Unknown TLVs are
skipped. `header_len` in the preamble covers all header bytes as stored.

TLV layout: `tag u16`, `flags u8`, `os u8`, `len u32`, payload.

## 6. Blocks

Each block starts with a 24 byte header, followed by the stored payload.

| Size | Field | Notes |
| --- | --- | --- |
| 1 | block_type | 0 data, 1 padding, 2 recovery (reserved) |
| 1 | codec_id | 0 store, 1 fast, 2 balanced, 3 max |
| 1 | filter_id | 0 none, 1 x86 BCJ, 2 delta |
| 1 | flags | bit 0 encrypted, bit 1 last block of entry |
| 4 | entry_id | entry this block belongs to, 0 for padding |
| 4 | raw_len | uncompressed length after inverse filter |
| 4 | stored_len | payload length as stored |
| 4 | payload_crc32c | CRC32C of the filtered bytes before compression |
| 4 | reserved | zero |
| 16 | auth_tag | present only when encrypted |

Decoding order: read header, read payload, verify AEAD tag if encrypted,
decompress, verify CRC32C, apply inverse filter. The CRC covers the bytes
between decompression and inverse filtering, so it catches transport and
codec errors cheaply. The optional manifest covers final file bytes.

Solid groups are formed by assigning several entries to the same block. In
that case each entry's index record lists extents into the shared block. A
block never mixes encrypted and unencrypted content.

Filters are applied before compression. A filter that cannot be applied
safely is skipped and the filter id is 0.

## 7. Entry index

The index is written after the last block. It may be compressed with
`index_codec`.

Index header:

| Size | Field | Notes |
| --- | --- | --- |
| 4 | magic | `PDHI` |
| 2 | index_version | 0 |
| 2 | flags | bit 0 = has manifest |
| 8 | entry_count | number of entry records |
| 8 | records_len | byte length of the record region |
| 8 | strings_len | byte length of the string table |

Entry records are variable length and reference the string table by offset
and length.

Entry record fixed part:

| Size | Field | Notes |
| --- | --- | --- |
| 4 | entry_id | unique, referenced by blocks |
| 1 | entry_type | 0 file, 1 dir, 2 symlink, 3 hardlink, 4 fifo, 5 socket, 6 block device, 7 char device |
| 1 | flags | bit 0 = sparse, bit 1 = has manifest hash |
| 4 | mode | POSIX mode bits, or Windows attributes |
| 4 | uid | 0xFFFFFFFF when unknown |
| 4 | gid | 0xFFFFFFFF when unknown |
| 8 | mtime_ms | UTC milliseconds |
| 8 | size | logical file size |
| 4 | path_off | offset into string table |
| 4 | path_len | byte length |
| 4 | link_off | symlink target or hardlink target path, 0 when unused |
| 4 | link_len | byte length, 0 when unused |
| 4 | extent_count | number of extents |
| 4 | xattr_count | number of metadata TLVs |

Extents, repeated `extent_count` times:

| Size | Field | Notes |
| --- | --- | --- |
| 4 | block_id | ordinal of the block in the archive |
| 4 | offset | offset inside the uncompressed block |
| 4 | len | byte length in the block |

Metadata TLVs, repeated `xattr_count` times, use the TLV layout from section
5. The `os` field is 0 portable, 1 Linux, 2 macOS, 3 Windows.

If `has_manifest`, each file record carries a 32 byte SHA-256 hash of its
final bytes, and a manifest TLV lists archive level hashes.

The string table is a byte blob. Offsets are relative to its start. Strings
are not NUL terminated. Duplicate strings may be shared.

Symlink and hardlink records have size 0 and no extents. Their `link_off` and
`link_len` fields name a UTF-8 target in the string table. A hardlink target
names another entry; resolving it is an extraction concern.

## 8. Footer

| Size | Field | Notes |
| --- | --- | --- |
| 8 | index_offset | absolute offset of the index |
| 8 | index_len | stored index length |
| 8 | entry_count | duplicate for fast validation |
| 4 | index_crc32c | CRC32C of stored index bytes |
| 4 | footer_crc32c | CRC32C of the first 28 footer bytes |
| 8 | magic | `50 44 48 89 0D 0A 1A 0A` |

A reader may locate the footer from the end of the file. If the footer is
missing or corrupt, a reader may fall back to sequential scanning of blocks
and reconstruct a temporary index.

## 9. Paths and metadata

Extraction rules:

- Paths are relative. A leading `/`, a drive letter, or a UNC prefix is
  rejected, never silently stripped.
- Any `..` component is rejected after normalization.
- Symlink targets may be absolute but are rejected if they resolve outside
  the extraction root, unless the user passes an explicit unsafe flag.
- Reserved Windows device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1` to
  `COM9`, `LPT1` to `LPT9`) are rejected or escaped on Windows.
- Case collisions are detected on case insensitive filesystems before
  extraction.
- Trailing dots and spaces in Windows path components are rejected.

Portable metadata covers mode, uid, gid, mtime, symlink target, hardlink
target, and sparse extents. Platform TLVs carry xattrs and ACLs on Linux,
resource forks and flags on macOS, and alternate data streams and attributes
on Windows. A field that cannot be represented is dropped with a warning, and
the behavior is documented per platform.

Sparse files are stored as extents with holes; a reader that cannot create
sparse files writes zeros.

## 10. Encryption

- Cipher: XChaCha20-Poly1305.
- KDF: Argon2id with stored parameters.
- Key: 32 bytes derived from the password.
- Header nonce: `nonce_prefix || 0x0000000000000000`, big endian counter.
- Block nonce: `nonce_prefix || block_ordinal + 1`, big endian.
- Index nonce: `nonce_prefix || 0xFFFFFFFFFFFFFFFF`.
- AAD: the preamble for the header, the block header without the auth tag
  for blocks, and the index header for the index.
- Key check: first 16 bytes of `SHA-256(key || "padhet key check v1")`.

The nonce prefix is random per archive. A counter never repeats for a key.
A writer must refuse to reuse a prefix. Password change requires re-encrypting
the archive, which version 1 does not support.

## 11. Limits and safety

| Limit | Value |
| --- | --- |
| block_size | default 8 MiB, maximum 64 MiB |
| path length | 4096 bytes |
| entries per archive | 2^32 - 1 |
| file size | 2^63 - 1 bytes |
| expansion ratio | 1000:1 per entry by default, user configurable |
| metadata TLV | 16 MiB each, 65535 per entry |

A reader must validate lengths before allocation, reject integer overflow,
and stop at the first structural error. Extraction checks the ratio guard
before writing each chunk. `RandomAccessReader` applies the entry size and
ratio limits before reading data, and rejects metadata TLV counts or sizes
above the table limits.

## 12. Compatibility and versioning

- A reader refuses a different `format_major`.
- A reader accepts a higher `format_minor` only if no unknown critical flag
  is set, and warns otherwise.
- An unknown codec or filter id is an error for blocks that use it.
- Unknown TLVs are skipped.
- Unknown reserved flag bits are an error.
- Format changes that alter bytes require a spec update, a new golden
  fixture, and a changelog entry.
- The crate version and the format version are independent.

## 13. Reserved for future

- Recovery records using Reed-Solomon, block type 2.
- Content defined deduplication, referenced from extents.
- Multi volume archives.
- Incremental update journals.
- Key wrapping for password change without re-encryption.

## 14. Open questions

- Should the index always be compressed, or only above a size threshold?
- Should `reproducible` also sort entries, or only zero timestamps?
- Is a single AEAD message for the whole index acceptable for very large
  archives, or should the index be chunked?
- Should block payloads be aligned to 16 bytes for SIMD and encryption?
