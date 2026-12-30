"""Train the conversion model and score it on both benchmarks as it learns.

usage: python train.py --data DIR --out DIR --d 192 --layers 5 [--heads 4] [--ngram ROWS]
           --total-tokens 150e6 [--batch-tokens 16000] [--lr 1e-3] [--seed 1] [--evals 6]
           [--init model.pt]      (start from weights that an earlier run of the same size saved)
           --ajimee evaluation_items.json --imebench ime-bench-v1-1000.jsonl
           --bench-candidates bench-candidates.json

DIR holds the arrays of prep_data.py and pack_candidates.py. One example is
<ctx> left <in> reading <out> text <eos>, and only the part after <out> is trained on.
--evals times, evenly spaced, the run decodes both benchmarks greedily, appends one JSON line to
OUT/log.jsonl, and saves OUT/model.pt and the outputs, so a stopped run still leaves a curve.
"""
import argparse
import json
import math
import os
import random
import sys
import time
import unicodedata

import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from model import EOS, NGRAM_DIM, PAD, RANKS, UNK, Codec, Model, ngram_ids, prompt_with_candidates

p = argparse.ArgumentParser()
p.add_argument("--data", required=True)
p.add_argument("--out", required=True)
p.add_argument("--d", type=int, required=True)
p.add_argument("--layers", type=int, required=True)
p.add_argument("--heads", type=int, default=4)
p.add_argument("--ratio", type=int, default=4)
p.add_argument("--max-len", type=int, default=272)
p.add_argument("--ngram", type=int, default=0)
p.add_argument("--total-tokens", type=float, default=150e6)
p.add_argument("--batch-tokens", type=int, default=16000)
p.add_argument("--lr", type=float, default=1e-3)
p.add_argument("--seed", type=int, default=1)
p.add_argument("--evals", type=int, default=6)
p.add_argument("--init", default="")
p.add_argument("--ajimee", required=True)
p.add_argument("--imebench", required=True)
p.add_argument("--bench-candidates", required=True)
p.add_argument("--device", default="auto")
a = p.parse_args()
dev = a.device if a.device != "auto" else ("mps" if torch.backends.mps.is_available() else "cpu")
torch.manual_seed(a.seed)
random.seed(a.seed)
rng = np.random.default_rng(a.seed)
os.makedirs(a.out, exist_ok=True)

codec = Codec(a.data)
vocab = codec.vocab
tokens, lens, outpos, reading_lens = (np.fromfile(f"{a.data}/{n}.bin", dtype=np.uint16) for n in ("tokens", "lens", "outpos", "reading_lens"))
lens, outpos, reading_lens = lens.astype(np.int64), outpos.astype(np.int64), reading_lens.astype(np.int64)
starts = np.concatenate([[0], np.cumsum(lens)[:-1]])
reading_starts = np.concatenate([[0], np.cumsum(reading_lens)[:-1]])
candidates = np.fromfile(f"{a.data}/candidates.bin", dtype=np.uint16).reshape(-1, RANKS + 1)   # one line per reading character
assert len(reading_lens) == len(lens) and len(candidates) == reading_lens.sum()
keep = np.nonzero(lens <= a.max_len)[0]


def batches():
    """Examples of similar length together (ties in random order), about --batch-tokens padded tokens per batch."""
    perm = rng.permutation(keep)
    order = perm[np.argsort(lens[perm], kind="stable")]
    out, i = [], 0
    while i < len(order):
        n = max(1, a.batch_tokens // int(lens[order[min(i + 64, len(order) - 1)]]))
        out.append(order[i:i + n])
        i += n
    random.shuffle(out)
    return out


def make(idx):
    """Padded ids, candidate ids and clause marks, and the positions trained on with their targets."""
    T = int(lens[idx].max())
    x = np.full((len(idx), T), PAD, dtype=np.int64)
    cand = np.zeros((RANKS, len(idx), T), dtype=np.int64)
    seg = np.zeros((len(idx), T), dtype=np.int64)
    sel, tgt = [], []
    for r, j in enumerate(idx):
        s, n, o = starts[j], lens[j], outpos[j]
        x[r, :n] = tokens[s:s + n]
        rows = candidates[reading_starts[j]:reading_starts[j] + reading_lens[j]]   # the reading sits just before <out>
        cand[:, r, o - reading_lens[j]:o] = rows[:, :RANKS].T
        seg[r, o - reading_lens[j]:o] = rows[:, RANKS]
        sel.append(r * (T - 1) + np.arange(o, n - 1))   # position t predicts token t+1; train from <out> on
        tgt.append(tokens[s + o + 1:s + n])
    return x, cand, seg, np.concatenate(sel), np.concatenate(tgt).astype(np.int64)


def hidden(x, cand, seg, op):
    """The model's states for numpy inputs; op is the index of <out> in each row."""
    ng = torch.from_numpy(ngram_ids(x, op, a.ngram)).to(dev) if a.ngram else None
    to = lambda v: torch.from_numpy(np.ascontiguousarray(v)).to(dev)
    return model.hidden(to(x), to(cand), to(seg), ng)


model = Model(len(vocab), a.d, a.layers, a.heads, a.ratio, a.max_len, ngram=a.ngram)
if a.init:
    model.load_state_dict(torch.load(a.init, map_location="cpu", weights_only=True))
model = model.to(dev)
body = sum(p.numel() for n, p in model.named_parameters() if n.startswith("blocks.") and p.dim() == 2) + (NGRAM_DIM * a.d if a.ngram else 0)
tables = sum(p.numel() for n, p in model.named_parameters() if n.startswith(("tok.", "pos.", "seg.", "ng.")))
info = dict(d=a.d, layers=a.layers, params=sum(p.numel() for p in model.parameters()), table_params=tables, body_macs_per_token=body,
            candidate_macs_per_reading_token=RANKS * a.d * a.d, output_macs_per_generated_token=len(vocab) * a.d,
            vocab=len(vocab), device=dev, init=a.init, seed=a.seed, ngram=a.ngram, data=os.path.basename(os.path.normpath(a.data)),
            examples=int(len(keep)), total_tokens=a.total_tokens, batch_tokens=a.batch_tokens, lr=a.lr)
print(json.dumps(info), flush=True)
opt = torch.optim.AdamW(model.parameters(), lr=a.lr, betas=(0.9, 0.98), weight_decay=0.01)
total_steps = max(1, int(a.total_tokens / a.batch_tokens))
warm = min(1500, total_steps // 10)


def lr_at(step):
    """Linear warm-up, then a cosine down to a tenth of --lr."""
    if step < warm:
        return a.lr * (step + 1) / warm
    return a.lr * (0.1 + 0.9 * 0.5 * (1 + math.cos(math.pi * (step - warm) / max(1, total_steps - warm))))


def greedy(prompts, max_new=100, bs=64):
    """prompts: (ids ending in <out>, candidate ids, clause marks). Returns the decoded strings."""
    model.eval()
    res = [None] * len(prompts)
    order = sorted(range(len(prompts)), key=lambda i: len(prompts[i][0]))
    cut = a.max_len - max_new - 1
    with torch.no_grad():
        for b in range(0, len(order), bs):
            ids = order[b:b + bs]
            seqs = [list(prompts[i][0][-cut:]) for i in ids]
            op = np.array([len(s) - 1 for s in seqs])
            P = max(len(s) for s in seqs)
            pcand = np.zeros((RANKS, len(ids), P), dtype=np.int64)
            pseg = np.zeros((len(ids), P), dtype=np.int64)
            for r, i in enumerate(ids):
                n = len(seqs[r])
                for k in range(RANKS):
                    pcand[k, r, :n] = prompts[i][1][k][-cut:]
                pseg[r, :n] = prompts[i][2][-cut:]
            done = [False] * len(ids)
            outs = [[] for _ in ids]
            for _ in range(max_new):
                T = max(len(s) for s in seqs)
                x = np.full((len(seqs), T), PAD, dtype=np.int64)
                for r, s in enumerate(seqs):
                    x[r, :len(s)] = s
                cand = np.zeros((RANKS, len(seqs), T), dtype=np.int64)   # candidates sit on prompt positions only
                cand[:, :, :P] = pcand
                seg = np.zeros((len(seqs), T), dtype=np.int64)
                seg[:, :P] = pseg
                last = torch.tensor([len(s) - 1 for s in seqs], device=dev)
                h = hidden(x, cand, seg, op)[torch.arange(len(seqs), device=dev), last]
                for r, t in enumerate(model.logits(h).argmax(-1).tolist()):
                    if done[r]:
                        continue
                    if t == EOS or len(seqs[r]) >= a.max_len - 1:
                        done[r] = True
                    else:
                        seqs[r].append(t)
                        outs[r].append(t)
                if all(done):
                    break
            for r, i in enumerate(ids):
                res[i] = "".join(vocab[t] for t in outs[r] if t > UNK)
    model.train()
    return res


bench_candidates = json.load(open(a.bench_candidates, encoding="utf-8"))
ajimee = json.load(open(a.ajimee, encoding="utf-8"))
imebench = [json.loads(line) for line in open(a.imebench, encoding="utf-8")]


def decode(items, ctx_key, name):
    return greedy([prompt_with_candidates(codec, it.get(ctx_key) or "", it["input"], bench_candidates[name][k]) for k, it in enumerate(items)])


def nfkc(s):
    return unicodedata.normalize("NFKC", s)


def clean(s):
    return s.replace("\r", "").replace("\n", "").strip(" \t\u3000")


def evaluate():
    """AJIMEE: NFKC exact match. IME-bench: no forbidden spelling inside, then expected or acceptable."""
    aj_out = decode(ajimee, "context_text", "ajimee")
    ib_out = decode(imebench, "left_context", "imebench")
    aj_ok = sum(nfkc(x) in {nfkc(e) for e in it["expected_output"]} for x, it in zip(aj_out, ajimee))
    ib_ok = 0
    for x, it in zip(ib_out, imebench):
        x = clean(x)
        if any(clean(f) in x for f in it["forbidden"] if clean(f)):
            continue
        ib_ok += x == clean(it["expected"]) or x in {clean(y) for y in it["acceptable"]}
    return aj_ok, ib_ok, dict(ajimee=aj_out, imebench=ib_out)


step = seen = 0
t0 = time.time()
loss_sum = n_loss = 0
next_eval = a.total_tokens / a.evals
model.train()
while seen < a.total_tokens:
    for idx in batches():
        x, cand, seg, sel, tgt = make(idx)
        sel, tgt = torch.from_numpy(sel).to(dev), torch.from_numpy(tgt).to(dev)
        for group in opt.param_groups:
            group["lr"] = lr_at(step)
        h = hidden(x[:, :-1], cand[:, :, :-1], seg[:, :-1], outpos[idx])
        loss = F.cross_entropy(model.logits(h.reshape(-1, h.shape[-1]).index_select(0, sel)), tgt)
        opt.zero_grad(set_to_none=True)
        loss.backward()
        torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
        opt.step()
        step += 1
        seen += x.size
        loss_sum = loss_sum + loss.detach()
        n_loss += 1
        if step % 200 == 0:
            print(json.dumps(dict(step=step, tokens=seen, loss=round(float(loss_sum) / n_loss, 4), tok_s=round(seen / (time.time() - t0)),
                                  lr=round(lr_at(step), 6))), flush=True)
            loss_sum = n_loss = 0
        if seen >= next_eval or seen >= a.total_tokens:
            aj_ok, ib_ok, outputs = evaluate()
            row = dict(info, step=step, tokens=seen, hours=round((time.time() - t0) / 3600, 3), ajimee=aj_ok, imebench=ib_ok)
            with open(f"{a.out}/log.jsonl", "a") as f:
                f.write(json.dumps(row) + "\n")
            json.dump(outputs, open(f"{a.out}/outputs-{int(seen / 1e6)}M.json", "w", encoding="utf-8"), ensure_ascii=False)
            torch.save(model.state_dict(), f"{a.out}/model.pt")
            print(json.dumps(row), flush=True)
            next_eval += a.total_tokens / a.evals
        if seen >= a.total_tokens:
            break
