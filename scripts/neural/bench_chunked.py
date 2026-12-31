"""Solve the two benchmarks the way a person types into an IME: a few clauses, convert, accept, go on.

usage: python3 bench_chunked.py <jamo-cli> <dict> <model or -> <AJIMEE evaluation_items.json> <ime-bench-v1-1000.jsonl> <bench-session.json> <clauses per chunk> <out.json> [workers]

The reading of an item is cut at the clause boundaries of its whole-reading conversion (the output
of bench_session.py), every <clauses per chunk> clauses. Each chunk runs `jamo-cli candidates`; its
left context is the item's left context followed by the first candidates of the chunks before it,
which is what is on the screen when every conversion is accepted as it comes. `-` in place of the
model converts without one. The output has the form of bench_candidates.py, so
`score.py jamo <out.json> ...` scores the first candidates of all chunks joined.
"""
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

from jamo_candidates import RANKS, hiragana, usable


def chunks(reading, lengths, n):
    """The reading cut after every n-th clause. A piece that jamo-cli would take for an option joins the one before."""
    out, start, end = [], 0, 0
    for i, length in enumerate(lengths):
        end += length
        if (i + 1) % n == 0 or i + 1 == len(lengths):
            piece = reading[start:end]
            if out and not usable(piece):
                out[-1] += piece
            else:
                out.append(piece)
            start = end
    return out


def convert(jamo, dic, model, context, reading, lengths, n):
    """[[reading characters of the clause, candidates], ...] over all chunks, or [] when a chunk fails."""
    reading = hiragana(reading)
    if not lengths or sum(lengths) != len(reading) or not usable(reading):
        return []
    clauses, left = [], context
    for piece in chunks(reading, lengths, n):
        with_model = ["--model", model, "--context", left] if model != "-" else []
        p = subprocess.run([jamo, "candidates", "--dict", dic, *with_model, "-n", str(RANKS), piece],
                           capture_output=True, text=True, encoding="utf-8")
        try:
            got = json.loads(p.stdout)["clauses"]
            assert "".join(c["yomi"] for c in got) == piece
        except Exception:
            return []
        clauses += [[len(c["yomi"]), list(dict.fromkeys(c["candidates"]))[:RANKS]] for c in got]
        left += "".join(c["candidates"][0] for c in got)
    return clauses


if __name__ == "__main__":
    jamo, dic, model, ajimee_path, imebench_path, session_path, n, out_path = sys.argv[1:9]
    workers = int(sys.argv[9]) if len(sys.argv) > 9 else 4
    ajimee = json.load(open(ajimee_path, encoding="utf-8"))
    imebench = [json.loads(line) for line in open(imebench_path, encoding="utf-8")]
    session = json.load(open(session_path, encoding="utf-8"))
    out = {}
    with ThreadPoolExecutor(workers) as pool:
        for name, items, key in (("ajimee", ajimee, "context_text"), ("imebench", imebench, "left_context")):
            lengths = [[length for length, _ in row] if row else None for row in session[name]]
            out[name] = list(pool.map(lambda a: convert(jamo, dic, model, a[0].get(key) or "", a[0]["input"], a[1], int(n)), zip(items, lengths)))
    json.dump(out, open(out_path, "w", encoding="utf-8"), ensure_ascii=False)
    for name, rows in out.items():
        print(name, sum(bool(r) for r in rows), "of", len(rows), "items converted")
