#!/bin/sh
# Fetch the training text: eight 128 MiB ranges from each of the two files of zenz-v2.5-dataset.
# usage: fetch_corpus.sh <out dir>
# A range starts and ends in the middle of a line. prep_data.py skips the two broken lines.
set -eu
out=$1
rev=7d9c9ea36347b638a627c1d264da48ebc7eb38aa
base=https://huggingface.co/datasets/Miwa-Keita/zenz-v2.5-dataset/resolve/$rev
mkdir -p "$out"

piece() {  # <name> <file> <offset in MiB>
    start=$(($3 * 1048576))
    end=$((start + 128 * 1048576 - 1))
    curl -fsSL --retry 3 -r "$start-$end" -o "$out/$1.jsonl" "$base/$2"
}

for k in 0 1 2 3 4 5 6 7; do
    piece "wiki$k" train_wikipedia.jsonl $((k * 512))
    piece "web$k" train_llm-jp-corpus-v3.jsonl $((k * 4000))
done
