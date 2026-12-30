"""Write a trained model and the benchmark prompts as flat binary files for infer.c.

usage: python export.py --model model.pt --data DIR --d 192 --layers 5 [--heads 4] [--ngram ROWS]
           --outputs outputs-150M.json --ajimee evaluation_items.json --imebench ime-bench-v1-1000.jsonl
           --bench-candidates bench-candidates.json --out-model model.bin --out-bench bench.bin

--outputs is what train.py decoded for the same weights. infer.c reports how many of its own
outputs equal it. Only vocab.json and meta.json are read from DIR.

model.bin: int32 magic, vocab, d, layers, heads, ratio, max_len, candidate ranks, n-gram rows,
n-gram width. Then float32 tensors in the order tok, pos, one d x d matrix per candidate rank,
the 3 clause-mark vectors, (the n-gram table, its projection,) per layer
n1.w n1.b qkv o n2.w n2.b f1.w f1.b f2.w f2.b, and norm.w norm.b.
bench.bin: int32 item count, int32 candidate ranks. Per item: int32 prompt length, uint16 prompt
ids, per prompt position the candidate ids of every rank, all clause marks, int32 reference
length, uint16 reference ids.
"""
import argparse
import json
import os
import struct
import sys

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from model import NGRAM_DIM, RANKS, Codec, Model, prompt_with_candidates

MAGIC = 0x4B4B4333

p = argparse.ArgumentParser()
for name in ("model", "data", "outputs", "ajimee", "imebench", "bench-candidates", "out-model", "out-bench"):
    p.add_argument(f"--{name}", required=True)
p.add_argument("--d", type=int, required=True)
p.add_argument("--layers", type=int, required=True)
p.add_argument("--heads", type=int, default=4)
p.add_argument("--ratio", type=int, default=4)
p.add_argument("--max-len", type=int, default=272)
p.add_argument("--ngram", type=int, default=0)
a = p.parse_args()

codec = Codec(a.data)
model = Model(len(codec.vocab), a.d, a.layers, a.heads, a.ratio, a.max_len, ngram=a.ngram)
model.load_state_dict(torch.load(a.model, map_location="cpu", weights_only=True))
sd = model.state_dict()
names = ["tok.weight", "pos.weight"] + [f"cand.{r}.weight" for r in range(RANKS)] + ["seg.weight"]
if a.ngram:
    names += ["ng.weight", "ngp.weight"]
for i in range(a.layers):
    names += [f"blocks.{i}.{k}" for k in ("n1.weight", "n1.bias", "qkv.weight", "o.weight", "n2.weight", "n2.bias",
                                          "f1.weight", "f1.bias", "f2.weight", "f2.bias")]
names += ["norm.weight", "norm.bias"]
assert set(names) == set(sd), set(sd) ^ set(names)
with open(a.out_model, "wb") as f:
    f.write(struct.pack("<10i", MAGIC, len(codec.vocab), a.d, a.layers, a.heads, a.ratio, a.max_len, RANKS, a.ngram, NGRAM_DIM if a.ngram else 0))
    for n in names:
        f.write(sd[n].numpy().astype("<f4").tobytes())

candidates = json.load(open(a.bench_candidates, encoding="utf-8"))
outputs = json.load(open(a.outputs, encoding="utf-8"))
ajimee = json.load(open(a.ajimee, encoding="utf-8"))
imebench = [json.loads(line) for line in open(a.imebench, encoding="utf-8")]
items = []
for name, bench, ctx_key in (("ajimee", ajimee, "context_text"), ("imebench", imebench, "left_context")):
    for k, (it, reference) in enumerate(zip(bench, outputs[name])):
        prompt, cand, seg = prompt_with_candidates(codec, it.get(ctx_key) or "", it["input"], candidates[name][k])
        items.append((prompt, cand, seg, codec.ids(reference)))
with open(a.out_bench, "wb") as f:
    f.write(struct.pack("<2i", len(items), RANKS))
    for prompt, cand, seg, reference in items:
        f.write(struct.pack("<i", len(prompt)))
        f.write(np.array(prompt, dtype="<u2").tobytes())
        f.write(np.array(cand, dtype="<u2").T.tobytes())
        f.write(np.array(seg, dtype="<u2").tobytes())
        f.write(struct.pack("<i", len(reference)))
        f.write(np.array(reference, dtype="<u2").tobytes())
print(a.out_model, os.path.getsize(a.out_model), "bytes;", len(items), "prompts; longest prompt", max(len(x[0]) for x in items))
