# Fuzz targets

The fuzz crate is outside the workspace because cargo-fuzz needs nightly.
Install the tool with `cargo install cargo-fuzz`, then run a target:

```sh
mkdir -p fuzz/corpus/block_decode fuzz/corpus/block_round_trip fuzz/corpus/reader fuzz/corpus/random_reader
cargo +nightly fuzz run block_decode fuzz/corpus/block_decode fuzz/seeds/block_decode -- -max_total_time=60 -timeout=10
cargo +nightly fuzz run block_round_trip fuzz/corpus/block_round_trip fuzz/seeds/block_round_trip -- -max_total_time=60 -timeout=10
cargo +nightly fuzz run reader fuzz/corpus/reader fuzz/seeds/reader -- -max_total_time=60 -timeout=10
cargo +nightly fuzz run random_reader fuzz/corpus/random_reader fuzz/seeds/random_reader -- -max_total_time=60 -timeout=10
```

The first corpus directory is writable and the seeds are read-only. Crashes
land in `fuzz/artifacts/<target>/` and become regression tests before the fix.
