#!/bin/bash -eu

cd "$SRC/matchador"

cargo fuzz build -O --debug-assertions

cp fuzz/target/x86_64-unknown-linux-gnu/release/compare "$OUT/"
zip -j "$OUT/compare_seed_corpus.zip" fuzz/corpus/compare/*
