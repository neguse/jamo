"""Turn corpus rows (kana reading, text, left context) into training arrays for a character-level model.

usage: python3 prep_data.py <guard.json> <out dir> <min char count | vocab=vocab.json> <corpus.jsonl>...

One example is  <ctx> left-context <in> reading <out> text <eos>.  A row is dropped when its reading
still has kanji in it (the reading failed), when it is too long, or when guard.json (from
bench_guard.py) says it overlaps a benchmark text. Characters seen fewer than <min char count>
times become <unk>. With vocab=<file> the character table of an earlier run is reused, so a model
trained on those arrays can continue on the new ones.

Writes vocab.json, tokens.bin, lens.bin and outpos.bin (uint16: all examples end to end, the
length of each, the index of <out> in each), meta.json, and readings.txt with the reading of
every kept row, one per line, in the order of the arrays.
"""
import array
import collections
import json
import os
import re
import sys
import unicodedata

SPECIALS = ["<pad>", "<eos>", "<ctx>", "<in>", "<out>", "<unk>"]
KANJI = re.compile(r"[\u3400-\u4dbf\u4e00-\u9fff]")
CTX_CHARS = 40
WINDOW = 12


def nfkc(s):
    return unicodedata.normalize("NFKC", s)


def read_rows(files, guard, stats):
    """(left context, reading, text) of every kept row, and the number kept from each file."""
    answers, windows = set(guard["answers"]), set(guard["windows"])
    rows, kept_by_file = [], {}
    for path in files:
        before = len(rows)
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                stats["read"] += 1
                try:
                    r = json.loads(line)
                    reading, text = r["input"], r["output"].strip()
                    ctx = (r.get("left_context") or "")[-CTX_CHARS:]
                except Exception:
                    stats["bad_json"] += 1
                    continue
                if (not 2 <= len(reading) <= 125 or not 1 <= len(text) <= 100 or KANJI.search(reading)
                        or "\n" in text or "\n" in reading or "\n" in ctx):
                    stats["filtered"] += 1
                    continue
                t = nfkc(ctx + text)
                if nfkc(text) in answers or any(t[j:j + WINDOW] in windows for j in range(max(1, len(t) - WINDOW + 1))):
                    stats["guarded"] += 1
                    continue
                rows.append((ctx, reading, text))
        kept_by_file[os.path.basename(path)] = len(rows) - before
    return rows, kept_by_file


def main(guard_path, out_dir, vocab_arg, *files):
    os.makedirs(out_dir, exist_ok=True)
    stats = collections.Counter()
    rows, kept_by_file = read_rows(files, json.load(open(guard_path, encoding="utf-8")), stats)
    counts = collections.Counter()
    for ctx, reading, text in rows:
        counts.update(ctx)
        counts.update(reading)
        counts.update(text)
    if vocab_arg.startswith("vocab="):
        vocab = json.load(open(vocab_arg[6:], encoding="utf-8"))
        assert vocab[:6] == SPECIALS
    else:
        vocab = SPECIALS + sorted(ch for ch, n in counts.items() if n >= int(vocab_arg))
    assert len(vocab) < 65535
    ix = {ch: k for k, ch in enumerate(vocab)}
    unk = ix["<unk>"]

    def ids(s):
        return [ix.get(ch, unk) for ch in s]

    tokens, lens, outpos = array.array("H"), array.array("H"), array.array("H")
    text_chars = text_unk = 0
    for ctx, reading, text in rows:
        prompt = [ix["<ctx>"]] + ids(ctx) + [ix["<in>"]] + ids(reading) + [ix["<out>"]]
        t = ids(text)
        text_chars += len(t)
        text_unk += t.count(unk)
        outpos.append(len(prompt) - 1)
        lens.append(len(prompt) + len(t) + 1)
        tokens.extend(prompt + t + [ix["<eos>"]])
    for name, a in (("tokens", tokens), ("lens", lens), ("outpos", outpos)):
        with open(f"{out_dir}/{name}.bin", "wb") as f:
            a.tofile(f)
    with open(f"{out_dir}/readings.txt", "w", encoding="utf-8") as f:
        for _, reading, _ in rows:
            f.write(reading + "\n")
    json.dump(vocab, open(f"{out_dir}/vocab.json", "w", encoding="utf-8"), ensure_ascii=False)
    meta = dict(examples=len(rows), tokens=len(tokens), vocab=len(vocab), distinct_chars=len(counts), vocab_from=vocab_arg,
                ctx_chars=CTX_CHARS, output_chars=text_chars, output_chars_unk=text_unk, stats=dict(stats), kept_by_file=kept_by_file)
    json.dump(meta, open(f"{out_dir}/meta.json", "w"))
    print(json.dumps(meta))


if __name__ == "__main__":
    main(*sys.argv[1:])
