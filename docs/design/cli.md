# CLI specification

Status: draft
Last updated: 2026-11-30

Binary name: `pdh`.

## 1. Principles

- Safe by default. Never overwrite, never follow unsafe links, never write
  outside the target directory.
- Scriptable. Stable exit codes, machine readable output, no interactive
  prompts unless a terminal is attached.
- Predictable. One command does one thing. No hidden behavior based on file
  extensions.
- Quiet. Progress goes to stderr. Results and listings go to stdout.

## 2. Commands

| Command | Alias | Purpose |
| --- | --- | --- |
| `pdh create <archive> <paths...>` | `c`, `a` | create a new archive |
| `pdh extract <archive> [paths...]` | `x` | extract entries |
| `pdh list <archive>` | `l` | list entries |
| `pdh test <archive>` | `t` | verify archive integrity |
| `pdh info <archive>` | | show archive header and statistics |
| `pdh append <archive> <paths...>` | | add entries to an existing archive |
| `pdh bench` | | hidden, development only |

Version 1 commands: create, extract, list, test, info. Append is the first
post 1.0 feature.

## 3. Examples

```sh
pdh create backup.pdh ~/projects
pdh create -o src.pdh --mode max src/
pdh extract backup.pdh
pdh extract backup.pdh -C /tmp/out --include '*.rs'
pdh list backup.pdh --json
pdh test backup.pdh
```

## 4. Common options

| Option | Meaning |
| --- | --- |
| `-v`, `--verbose` | more detail on stderr |
| `-q`, `--quiet` | errors only |
| `--json` | machine readable output on stdout |
| `--no-progress` | disable progress output |
| `--color auto\|always\|never` | color policy, default auto |
| `-T`, `--threads <n>` | worker count, 0 means auto |
| `--mem-limit <size>` | memory ceiling, for example `512MiB` |
| `--password-file <path>` | read password from a file |
| `--no-password` | fail instead of prompting when a password is required |

## 5. create

| Option | Meaning |
| --- | --- |
| `-o`, `--output <path>` | output archive, alternative to positional |
| `--mode store\|fast\|balanced\|max` | codec mode, default balanced |
| `--block-size <size>` | uncompressed block target, default `8MiB`, max `64MiB` |
| `--force` | replace an existing archive |
| `-l`, `--level <1-9>` | mode specific tuning |
| `--solid` / `--no-solid` | group small files into shared blocks |
| `--solid-size <size>` | solid group target, default 8 MiB |
| `--filter auto\|none\|x86\|delta` | preprocessing filter |
| `--exclude <glob>` | skip matching paths, repeatable |
| `--follow-symlinks` | store targets instead of links |
| `--reproducible` | zero timestamps, sort entries |
| `--store-paths` | store absolute paths instead of relative |
| `--encrypt` | prompt for a password and encrypt |
| `--max-ratio <n>` | expansion guard for extraction metadata |

`--block-size` accepts bytes or binary suffixes such as `512KiB` and `4MiB`.
It sets the format's uncompressed block target. `--solid-size` is a separate
setting for grouping entries and does not change the block size.

Defaults: balanced mode, solid enabled, filters auto, symlinks stored as
links, paths relative to the current directory or the common parent.

## 6. extract

| Option | Meaning |
| --- | --- |
| `-C`, `--directory <path>` | extraction root, default current directory |
| `--overwrite never\|always\|ask` | default never |
| `--preserve all\|mode\|none` | default all on Unix, mode on Windows |
| `--strip-components <n>` | drop leading path components |
| `--include <glob>` / `--exclude <glob>` | selection |
| `--stdout` | write a single entry to stdout |
| `--safe-links` | reject links escaping the root, default on |
| `--allow-devices` | extract device nodes, off by default |
| `--max-ratio <n>` | per entry expansion guard, default 1000 |

Extraction refuses absolute paths, `..` components, and links that resolve
outside the root. Existing files are skipped with a warning by default.
`--overwrite always` replaces files and links but never removes directories.
`--overwrite ask` prompts only when standard input is a terminal; otherwise it
skips like `never`. Setuid and setgid bits are stripped for every preserve
mode. Partial extraction cleans up incomplete files.

## 7. list

Columns: mode, size, modified time in UTC, path. Directories end with `/`;
links show ` -> target`. Control characters and newlines are escaped.

`--json` emits one object per entry on stdout, one line per entry. Fields are
`schema` (currently 1), `path`, `type`, `size`, `mode`, `mtime`, `uid`, `gid`,
and `link_target`. `type` is one of `file`, `directory`, `symlink`, `hardlink`,
`fifo`, `socket`, `block_device`, or `char_device`. `mtime` is UTC RFC 3339
with milliseconds. Unknown owners and non-link entries are `null`.

`--long` is planned and will add uid, gid, CRC, and method.

## 8. info

Prints the archive header fields, entry count, and total logical size. The
archive id is a canonical lowercase UUID. Timestamps are UTC RFC 3339 with
milliseconds. Codec, filter, and index codec ids print stable names, with
`unknown` for ids this build does not recognize.

Info reads the header and index only. Data blocks are not verified; use
`pdh test` for that.

## 9. test

Reads every entry and verifies the header, footer, index, and block CRC32C
values, and reports the first failure with block and entry context. Prints
nothing on success. Exit code 3 on integrity failure.

## 10. Exit codes

| Code | Meaning |
| --- | --- |
| 0 | success |
| 1 | general error |
| 2 | usage error |
| 3 | integrity failure |
| 4 | password or key error |
| 5 | I/O error |
| 6 | unsupported format or feature |
| 7 | safety limit exceeded |

## 11. Password handling

- Prompt on the controlling terminal, with no echo.
- Never accept a password as a command line argument, since it leaks through
  the process list.
- `--password-file` reads the first line and strips the trailing newline.
- No password in environment variables.
- Wrong password and tampered header both report code 4, with distinct
  messages.

## 12. Output

Human output is stable enough to read but not to parse. `--json` is the
contract for automation: one JSON object per line, documented fields, and a
`schema` version. Progress is written to stderr only, never mixed with
stdout data.

## 13. Compatibility

- Command names and flags are stable within a major version.
- Deprecated flags warn for one minor release before removal.
- JSON field names are stable; new fields may be added.
- Exit codes are stable.
- `pdh --version` prints both the crate version and the supported format
  version.

## 14. Open questions

- Should `create` default to the current directory or require an explicit
  path list?
- Should `append` be in 1.0 after all, given that it is just new blocks and a
  new index?
- Is a `pdh repair` command worth having before the recovery record exists?
- Should size arguments accept decimal units or binary units by default?
