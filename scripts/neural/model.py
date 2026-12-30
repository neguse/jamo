"""The conversion model and its text encoding. Training and export both import this."""
import json

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

SPECIALS = ["<pad>", "<eos>", "<ctx>", "<in>", "<out>", "<unk>"]
PAD, EOS, CTX, IN, OUT, UNK = range(6)
RANKS = 4       # candidates of a clause that the model sees
NGRAM_DIM = 32  # width of one row of the n-gram table


class Block(nn.Module):
    def __init__(s, d, heads, ratio):
        super().__init__()
        s.h = heads
        s.n1 = nn.LayerNorm(d)
        s.qkv = nn.Linear(d, 3 * d, bias=False)
        s.o = nn.Linear(d, d, bias=False)
        s.n2 = nn.LayerNorm(d)
        s.f1 = nn.Linear(d, ratio * d)
        s.f2 = nn.Linear(ratio * d, d)

    def forward(s, x):
        B, T, D = x.shape
        q, k, v = s.qkv(s.n1(x)).view(B, T, 3, s.h, D // s.h).permute(2, 0, 3, 1, 4)
        y = F.scaled_dot_product_attention(q, k, v, is_causal=True)
        x = x + s.o(y.transpose(1, 2).reshape(B, T, D))
        return x + s.f2(F.gelu(s.f1(s.n2(x))))


class Model(nn.Module):
    """A decoder: token and position tables, pre-norm blocks, output table tied to the token table.

    Two more inputs add knowledge to the prompt at little cost. The candidates of jamo are laid
    over the reading (see overlay): a candidate character is read from the same token table as
    every other character and passed through one d x d matrix per rank, so what the model learns
    about a character serves it as input, as candidate and as output. With `ngram` rows, a hashed
    table of character n-grams (see ngram_ids) is summed and projected.
    """

    def __init__(s, vocab, d, layers, heads, ratio, max_len, ngram=0):
        super().__init__()
        s.tok = nn.Embedding(vocab, d)
        s.pos = nn.Embedding(max_len, d)
        s.blocks = nn.ModuleList(Block(d, heads, ratio) for _ in range(layers))
        s.norm = nn.LayerNorm(d)
        nn.init.normal_(s.tok.weight, std=0.02)
        nn.init.normal_(s.pos.weight, std=0.02)
        s.cand = nn.ModuleList(nn.Linear(d, d, bias=False) for _ in range(RANKS))
        s.seg = nn.Embedding(3, d, padding_idx=0)
        s.ngram = ngram
        tables = [s.seg]
        if ngram:
            s.ng = nn.Embedding(ngram, NGRAM_DIM, padding_idx=0)
            s.ngp = nn.Linear(NGRAM_DIM, d, bias=False)
            tables.append(s.ng)
        with torch.no_grad():
            for t in tables:
                t.weight.normal_(std=0.02)
                t.weight[0].zero_()

    def hidden(s, x, cand, seg, ng=None):
        """x: ids [B, T]. cand: candidate ids [RANKS, B, T]. seg: clause marks [B, T]. ng: table rows [B, T, 4]."""
        h = s.tok(x) + s.pos(torch.arange(x.shape[1], device=x.device))
        for r, proj in enumerate(s.cand):
            h = h + proj(s.tok(cand[r])) * (cand[r] != PAD).unsqueeze(-1)
        h = h + s.seg(seg)
        if s.ngram:
            h = h + s.ngp(s.ng(ng).sum(2))
        for b in s.blocks:
            h = b(h)
        return s.norm(h)

    def logits(s, h):
        """Call it only on the positions that need it."""
        return h @ s.tok.weight.T


class Codec:
    """Characters to ids, with the prompt layout  <ctx> left-context <in> reading <out>."""

    def __init__(s, data_dir):
        s.vocab = json.load(open(f"{data_dir}/vocab.json", encoding="utf-8"))
        assert s.vocab[:6] == SPECIALS
        s.ix = {c: k for k, c in enumerate(s.vocab)}
        s.ctx_chars = json.load(open(f"{data_dir}/meta.json"))["ctx_chars"]

    def ids(s, text):
        return [s.ix.get(c, UNK) for c in text]

    def prompt(s, ctx, reading):
        return [CTX] + s.ids((ctx or "")[-s.ctx_chars:]) + [IN] + s.ids(reading) + [OUT]

    def text(s, ids):
        return "".join(s.vocab[t] for t in ids if t > UNK)


def overlay(codec, reading, clauses):
    """Lay jamo's candidates over the reading.

    clauses is one line of jamo_candidates.py. For each reading character this gives the
    character, at the proportional position, of each of the first RANKS candidates of the clause
    it belongs to, and a mark (1 at the first character of a clause, 2 inside). Returns
    (cand, seg): RANKS id lists and one mark list, each as long as the reading. Without clauses
    all are zero, which means "no information".
    """
    n = len(reading)
    cand = [[0] * n for _ in range(RANKS)]
    seg = [0] * n
    if clauses and sum(m for m, _ in clauses) == n:
        start = 0
        for m, candidates in clauses:
            for k in range(m):
                seg[start + k] = 1 if k == 0 else 2
                for r, c in enumerate(candidates[:RANKS]):
                    if c:
                        cand[r][start + k] = codec.ix.get(c[k * len(c) // m], UNK)
            start += m
    return cand, seg


def prompt_with_candidates(codec, ctx, reading, clauses):
    """Prompt ids, and the overlaid candidates and marks placed on the reading positions of the prompt."""
    p = codec.prompt(ctx, reading)
    before = len(p) - 1 - len(reading)
    cand, seg = overlay(codec, reading, clauses)
    return p, [[0] * before + c + [0] for c in cand], [0] * before + seg + [0]


def ngram_ids(x, outpos, rows):
    """Rows of the hashed table for four character n-grams at every position of a batch (int64 [B, T, 4]).

    They are the 2- and 3-grams ending at the position, and the 2- and 3-grams starting at it.
    The starting ones are given only inside the prompt (before <out>, whose index is outpos[b]),
    where the following characters are known before generation begins. Row 0 means no n-gram.
    """
    a = x.astype(np.int64)
    t = np.arange(a.shape[1])[None, :]
    op = np.asarray(outpos)[:, None]
    p1 = np.zeros_like(a)
    p1[:, 1:] = a[:, :-1]
    p2 = np.zeros_like(a)
    p2[:, 2:] = a[:, :-2]
    n1 = np.zeros_like(a)
    n1[:, :-1] = a[:, 1:]
    n2 = np.zeros_like(a)
    n2[:, :-2] = a[:, 2:]

    def row(salt, *ids):
        v = np.full(a.shape, salt, dtype=np.int64)
        for q in ids:
            v = (v * 1000003 + q) % 2147483647
        return v % (rows - 1) + 1

    out = np.stack([np.where(t >= 1, row(1, p1, a), 0), np.where(t >= 2, row(2, p2, p1, a), 0),
                    np.where(t + 1 < op, row(3, a, n1), 0), np.where(t + 2 < op, row(4, a, n1, n2), 0)], -1)
    out[a == PAD] = 0
    return out
