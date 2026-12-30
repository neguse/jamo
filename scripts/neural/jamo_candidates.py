"""Ask jamo for the clause candidates of a stream of readings.

usage: python3 jamo_candidates.py <jamo-cli> <dict> <workers> < readings.txt > candidates.jsonl

One output line per input line, in the same order: a JSON list of
[number of reading characters in the clause, [up to 4 candidates, jamo's choice first]],
or null when there are no candidates to use. That is the case for an empty reading, for a reading
that starts with a hyphen (jamo-cli would take it for an option), and when jamo's clauses do not
rejoin to the reading (jamo rewrites some ASCII punctuation).
"""
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

RANKS = 4
BATCH = 2000


def hiragana(s):
    return "".join(chr(ord(c) - 0x60) if 0x30A1 <= ord(c) <= 0x30F6 else c for c in s)


def usable(reading):
    return bool(reading) and not reading.startswith("-")


def ask(jamo, dic, readings):
    """The output lines for one batch of readings."""
    asked = [hiragana(x) for x in readings if usable(x)]
    answers = []
    if asked:
        p = subprocess.run([jamo, "candidates", "--dict", dic, "-n", str(RANKS)] + asked, capture_output=True, text=True, encoding="utf-8")
        answers = [line for line in p.stdout.splitlines() if line.strip()]
        if len(answers) != len(asked):
            answers = [None] * len(asked)
    out, k = [], 0
    for reading in readings:
        if not usable(reading):
            out.append("null")
            continue
        answer, k = answers[k], k + 1
        try:
            clauses = json.loads(answer)["clauses"]
            assert "".join(c["yomi"] for c in clauses) == hiragana(reading)
            out.append(json.dumps([[len(c["yomi"]), list(dict.fromkeys(c["candidates"]))[:RANKS]] for c in clauses],
                                  ensure_ascii=False, separators=(",", ":")))
        except Exception:
            out.append("null")
    return out


def stream(jamo, dic, workers, readings):
    """Yield one output line per reading, in order, running `workers` jamo processes at a time."""
    def batches():
        batch = []
        for reading in readings:
            batch.append(reading)
            if len(batch) == BATCH:
                yield batch
                batch = []
        if batch:
            yield batch

    with ThreadPoolExecutor(workers) as pool:
        pending = []
        for batch in batches():
            pending.append(pool.submit(ask, jamo, dic, batch))
            while len(pending) >= workers * 3:
                yield from pending.pop(0).result()
        for future in pending:
            yield from future.result()


if __name__ == "__main__":
    jamo, dic, workers = sys.argv[1], sys.argv[2], int(sys.argv[3])
    for line in stream(jamo, dic, workers, (x.rstrip("\n") for x in sys.stdin)):
        sys.stdout.write(line + "\n")
