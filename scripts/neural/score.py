"""Score conversions of the two benchmarks.

usage: python3 score.py ids <vocab.json> <ids.bin> <AJIMEE evaluation_items.json> <ime-bench-v1-1000.jsonl> [out outputs.json]
       python3 score.py jamo <bench-candidates.json> <AJIMEE evaluation_items.json> <ime-bench-v1-1000.jsonl>

`ids` scores what infer.c generated for the prompts of export.py, and with a last argument saves
the decoded outputs as JSON. `jamo` scores jamo alone: the first candidate of every clause in the
output of bench_candidates.py, joined.

AJIMEE counts NFKC exact matches with an accepted answer. IME-bench rejects an output that
contains a forbidden spelling, then counts matches with the expected or an acceptable answer,
ignoring spaces at both ends.
"""
import collections
import json
import struct
import sys
import unicodedata

UNK = 5


def nfkc(s):
    return unicodedata.normalize("NFKC", s)


def clean(s):
    return s.replace("\r", "").replace("\n", "").strip(" \t\u3000")


def read_ids(vocab, ids_path):
    b = open(ids_path, "rb").read()
    n = struct.unpack_from("<i", b, 0)[0]
    at, outs = 4, []
    for _ in range(n):
        g = struct.unpack_from("<i", b, at)[0]
        at += 4
        outs.append("".join(vocab[t] for t in struct.unpack_from(f"<{g}H", b, at) if t > UNK))
        at += 2 * g
    return outs


def score(aj_out, ib_out, ajimee, imebench):
    assert len(aj_out) == len(ajimee) and len(ib_out) == len(imebench), (len(aj_out), len(ib_out))
    print("ajimee", sum(nfkc(o) in {nfkc(e) for e in it["expected_output"]} for o, it in zip(aj_out, ajimee)), "of", len(ajimee))
    strata = collections.defaultdict(lambda: [0, 0])
    for o, it in zip(ib_out, imebench):
        o = clean(o)
        ok = not any(clean(f) in o for f in it["forbidden"] if clean(f)) and (o == clean(it["expected"]) or o in {clean(x) for x in it["acceptable"]})
        strata[it["stratum"]][0] += ok
        strata[it["stratum"]][1] += 1
    print("imebench", sum(a for a, _ in strata.values()), "of", len(imebench), {k: f"{a}/{b}" for k, (a, b) in sorted(strata.items())})


def main(kind, *args):
    if kind == "jamo":
        candidates_path, ajimee_path, imebench_path = args
    elif kind == "ids":
        vocab_path, ids_path, ajimee_path, imebench_path, *out_path = args
    else:
        sys.exit(__doc__)
    ajimee = json.load(open(ajimee_path, encoding="utf-8"))
    imebench = [json.loads(line) for line in open(imebench_path, encoding="utf-8")]
    if kind == "jamo":
        candidates = json.load(open(candidates_path, encoding="utf-8"))
        aj_out, ib_out = (["".join(c[0] for _, c in clauses) for clauses in candidates[name]] for name in ("ajimee", "imebench"))
    else:
        outs = read_ids(json.load(open(vocab_path, encoding="utf-8")), ids_path)
        aj_out, ib_out = outs[:len(ajimee)], outs[len(ajimee):]
        if out_path:
            json.dump(dict(ajimee=aj_out, imebench=ib_out), open(out_path[0], "w", encoding="utf-8"), ensure_ascii=False)
    score(aj_out, ib_out, ajimee, imebench)


if __name__ == "__main__":
    main(*sys.argv[1:])
