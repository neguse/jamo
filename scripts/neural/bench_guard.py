"""List the benchmark texts that training rows must not overlap.

usage: python3 bench_guard.py <AJIMEE evaluation_items.json> <ime-bench-v1-1000.jsonl> <out guard.json> [extra.txt ...]

Writes {"answers": [...], "windows": [...]}, both after NFKC: every accepted answer, and every
12-character window of the answers and the left contexts. prep_data.py drops a training row that
equals an answer or contains a window. Each line of an extra file is one more text to keep out.
"""
import json
import sys
import unicodedata

WINDOW = 12


def nfkc(s):
    return unicodedata.normalize("NFKC", s)


def main(ajimee_path, imebench_path, out_path, *extra_paths):
    answers, contexts = [], []
    for item in json.load(open(ajimee_path, encoding="utf-8")):
        answers += item["expected_output"]
        contexts.append(item.get("context_text") or "")
    for line in open(imebench_path, encoding="utf-8"):
        item = json.loads(line)
        answers += [item["expected"], *item["acceptable"]]
        contexts.append(item["left_context"] or "")
    for path in extra_paths:
        answers += [line.rstrip("\n") for line in open(path, encoding="utf-8")]
    windows = set()
    for text in answers + contexts:
        text = nfkc(text)
        windows.update(text[j:j + WINDOW] for j in range(len(text) - WINDOW + 1))
    guard = dict(answers=sorted({nfkc(a) for a in answers}), windows=sorted(windows))
    json.dump(guard, open(out_path, "w", encoding="utf-8"), ensure_ascii=False)
    print(len(guard["answers"]), "answers,", len(guard["windows"]), "windows")


if __name__ == "__main__":
    main(*sys.argv[1:])
