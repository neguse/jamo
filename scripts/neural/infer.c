// Runs an exported conversion model on one CPU thread, counts its arithmetic and times every conversion.
//
// usage: infer <model.bin> <bench.bin> <out ids.bin> <f32|i8> [max items] [first item]
// model.bin and bench.bin come from export.py. out ids.bin: int32 item count; per item int32
// length, uint16 ids. score.py reads it.
//
// Each conversion is one prompt (left context, reading) followed by greedy generation with a
// key/value cache, one token at a time. Two times are kept apart: the prompt part, which an input
// method can run while the reading is being typed, and the generation part, which is what the
// user waits for after asking for a conversion.
//
// f32 keeps float weights. i8 stores every weight matrix and every table as 8-bit integers with
// one scale per row, and turns each input vector into 8-bit integers with one scale per vector.
//
// Every prompt position carries up to RANKS candidate characters and a clause mark. Each candidate
// character adds its token vector passed through the matrix of its rank. A model with an n-gram
// table also adds, at every position, the projected sum of up to four table rows, picked by the
// 2- and 3-grams ending at the position and, inside the prompt, the 2- and 3-grams starting at it.
#define _GNU_SOURCE
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifdef __ARM_NEON
#include <arm_neon.h>
#endif

enum { EOS = 1, MAX_NEW = 100 };

typedef struct { int rows, cols; const float *w; int8_t *q; float *scale; } Mat;

static int use_i8;
static double macs;          // multiply-accumulates done so far
static int8_t xq[8192];

static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }

static void die(const char *m) { fprintf(stderr, "%s\n", m); exit(1); }

static float dot_f(const float *a, const float *b, int n) {
    float s = 0; for (int i = 0; i < n; i++) s += a[i] * b[i]; return s;
}

static int32_t dot_s8(const int8_t *a, const int8_t *b, int n) {
    int i = 0; int32_t s = 0;
#ifdef __ARM_NEON
    int32x4_t acc = vdupq_n_s32(0);
    for (; i + 16 <= n; i += 16) {
        int8x16_t va = vld1q_s8(a + i), vb = vld1q_s8(b + i);
        acc = vpadalq_s16(acc, vmull_s8(vget_low_s8(va), vget_low_s8(vb)));
        acc = vpadalq_s16(acc, vmull_s8(vget_high_s8(va), vget_high_s8(vb)));
    }
    int32_t r[4]; vst1q_s32(r, acc); s = r[0] + r[1] + r[2] + r[3];
#endif
    for (; i < n; i++) s += a[i] * b[i];
    return s;
}

static void quantize_rows(Mat *m) {
    m->q = malloc((size_t)m->rows * m->cols); m->scale = malloc(sizeof(float) * m->rows);
    if (!m->q || !m->scale) die("out of memory");
    for (int r = 0; r < m->rows; r++) {
        const float *w = m->w + (size_t)r * m->cols; float mx = 1e-12f;
        for (int c = 0; c < m->cols; c++) if (fabsf(w[c]) > mx) mx = fabsf(w[c]);
        m->scale[r] = mx / 127.0f;
        for (int c = 0; c < m->cols; c++) m->q[(size_t)r * m->cols + c] = (int8_t)lrintf(w[c] / m->scale[r]);
    }
}

// y = W x (+ bias)
static void matvec(const Mat *m, const float *x, const float *bias, float *y) {
    macs += (double)m->rows * m->cols;
    if (use_i8) {
        float mx = 1e-12f;
        for (int c = 0; c < m->cols; c++) if (fabsf(x[c]) > mx) mx = fabsf(x[c]);
        float xs = mx / 127.0f;
        for (int c = 0; c < m->cols; c++) xq[c] = (int8_t)lrintf(x[c] / xs);
        for (int r = 0; r < m->rows; r++)
            y[r] = m->scale[r] * xs * (float)dot_s8(m->q + (size_t)r * m->cols, xq, m->cols) + (bias ? bias[r] : 0.0f);
    } else {
        for (int r = 0; r < m->rows; r++) y[r] = dot_f(m->w + (size_t)r * m->cols, x, m->cols) + (bias ? bias[r] : 0.0f);
    }
}

static void layernorm(const float *x, const float *w, const float *b, float *y, int n) {
    float mean = 0, var = 0;
    for (int i = 0; i < n; i++) mean += x[i];
    mean /= n;
    for (int i = 0; i < n; i++) var += (x[i] - mean) * (x[i] - mean);
    float inv = 1.0f / sqrtf(var / n + 1e-5f);
    for (int i = 0; i < n; i++) y[i] = (x[i] - mean) * inv * w[i] + b[i];
}

typedef struct { const float *n1w, *n1b, *n2w, *n2b, *f1b, *f2b; Mat qkv, o, f1, f2; float *kc, *vc; } Layer;

static int V, D, L, H, R, MAXLEN;
static const float *tok, *pos, *normw, *normb, *seg;
static int RANKS, NGROWS, NGDIM;
static Mat candm[8], ngtab, ngproj;
static Mat out;
static float *tv, *ngsum;
static float *h, *a, *qkv, *att, *u, *sc, *logits;

// The token vector of id: the float row, or in i8 mode the 8-bit row times its scale.
static const float *tokvec(int id) {
    if (!use_i8) return tok + (size_t)id * D;
    const int8_t *q = out.q + (size_t)id * D; float sc = out.scale[id];
    for (int i = 0; i < D; i++) tv[i] = sc * q[i];
    return tv;
}

static int64_t ng_hash(int64_t salt, const uint16_t *x, int n) {
    int64_t v = salt;
    for (int i = 0; i < n; i++) v = (v * 1000003 + x[i]) % 2147483647;
    return v % (NGROWS - 1) + 1;
}

// Add the n-gram rows of position t to h. seq holds the ids up to t, and inside the prompt the
// following ones as well; op is the position of the last prompt token.
static void add_ngrams(const uint16_t *seq, int t, int op) {
    int64_t rows[4] = {0, 0, 0, 0};
    if (t >= 1) rows[0] = ng_hash(1, seq + t - 1, 2);
    if (t >= 2) rows[1] = ng_hash(2, seq + t - 2, 3);
    if (t + 1 < op) rows[2] = ng_hash(3, seq + t, 2);
    if (t + 2 < op) rows[3] = ng_hash(4, seq + t, 3);
    memset(ngsum, 0, sizeof(float) * NGDIM);
    for (int k = 0; k < 4; k++) if (rows[k]) {
        if (use_i8) { const int8_t *q = ngtab.q + (size_t)rows[k] * NGDIM; float sc = ngtab.scale[rows[k]]; for (int i = 0; i < NGDIM; i++) ngsum[i] += sc * q[i]; }
        else { const float *w = ngtab.w + (size_t)rows[k] * NGDIM; for (int i = 0; i < NGDIM; i++) ngsum[i] += w[i]; }
    }
    matvec(&ngproj, ngsum, NULL, a);
    for (int i = 0; i < D; i++) h[i] += a[i];
}
static Layer *layers;

// Run one token through the body at position t; h holds the final normalised state afterwards.
// cand points at the RANKS candidate ids of this position (NULL past the prompt); mark is its clause mark.
// seq and op are what add_ngrams needs.
static void step(int id, int t, const uint16_t *cand, int mark, const uint16_t *seq, int op) {
    int dh = D / H; float inv = 1.0f / sqrtf((float)dh);
    const float *e = tokvec(id);
    for (int i = 0; i < D; i++) h[i] = e[i] + pos[(size_t)t * D + i];
    if (cand) {
        for (int r = 0; r < RANKS; r++) if (cand[r]) {
            matvec(&candm[r], tokvec(cand[r]), NULL, a);
            for (int i = 0; i < D; i++) h[i] += a[i];
        }
        if (mark) for (int i = 0; i < D; i++) h[i] += seg[(size_t)mark * D + i];
    }
    if (NGROWS) add_ngrams(seq, t, op);
    for (int l = 0; l < L; l++) {
        Layer *y = &layers[l];
        layernorm(h, y->n1w, y->n1b, a, D);
        matvec(&y->qkv, a, NULL, qkv);
        memcpy(y->kc + (size_t)t * D, qkv + D, sizeof(float) * D);
        memcpy(y->vc + (size_t)t * D, qkv + 2 * D, sizeof(float) * D);
        for (int k = 0; k < H; k++) {
            const float *q = qkv + k * dh; float mx = -1e30f, sum = 0;
            for (int j = 0; j <= t; j++) { sc[j] = dot_f(q, y->kc + (size_t)j * D + k * dh, dh) * inv; if (sc[j] > mx) mx = sc[j]; }
            for (int j = 0; j <= t; j++) { sc[j] = expf(sc[j] - mx); sum += sc[j]; }
            float *o = att + k * dh; memset(o, 0, sizeof(float) * dh);
            for (int j = 0; j <= t; j++) { float p = sc[j] / sum; const float *v = y->vc + (size_t)j * D + k * dh; for (int i = 0; i < dh; i++) o[i] += p * v[i]; }
        }
        macs += 2.0 * (t + 1) * D;
        matvec(&y->o, att, NULL, a);
        for (int i = 0; i < D; i++) h[i] += a[i];
        layernorm(h, y->n2w, y->n2b, a, D);
        matvec(&y->f1, a, y->f1b, u);
        for (int i = 0; i < R * D; i++) u[i] = 0.5f * u[i] * (1.0f + erff(u[i] * 0.70710678f));
        matvec(&y->f2, u, y->f2b, a);
        for (int i = 0; i < D; i++) h[i] += a[i];
    }
    layernorm(h, normw, normb, h, D);
}

static int next_token(void) {
    matvec(&out, h, NULL, logits);
    int best = 0;
    for (int i = 1; i < V; i++) if (logits[i] > logits[best]) best = i;
    return best;
}

static int cmp_d(const void *x, const void *y) { double p = *(const double *)x, q = *(const double *)y; return (p > q) - (p < q); }

static void *slurp(const char *path, size_t *n) {
    FILE *f = fopen(path, "rb"); if (!f) die("cannot open input file");
    fseek(f, 0, SEEK_END); *n = (size_t)ftell(f); fseek(f, 0, SEEK_SET);
    void *b = malloc(*n); if (!b || fread(b, 1, *n, f) != *n) die("cannot read input file");
    fclose(f); return b;
}

int main(int argc, char **argv) {
    if (argc < 5) die("usage: infer <model.bin> <bench.bin> <out ids.bin> <f32|i8> [max items] [first item]");
    use_i8 = strcmp(argv[4], "i8") == 0;
    int limit = argc > 5 ? atoi(argv[5]) : 0, first = argc > 6 ? atoi(argv[6]) : 0;
    size_t msize, bsize;
    const int32_t *hdr = slurp(argv[1], &msize);
    if (hdr[0] != 0x4B4B4333) die("not a model file");
    V = hdr[1]; D = hdr[2]; L = hdr[3]; H = hdr[4]; R = hdr[5]; MAXLEN = hdr[6]; RANKS = hdr[7]; NGROWS = hdr[8]; NGDIM = hdr[9];
    if (RANKS < 1 || RANKS > 8) die("unsupported number of candidate ranks");
    const float *p = (const float *)(hdr + 10);
    tok = p; p += (size_t)V * D; pos = p; p += (size_t)MAXLEN * D;
    for (int r = 0; r < RANKS; r++) { candm[r] = (Mat){D, D, p, 0, 0}; p += (size_t)D * D; if (use_i8) quantize_rows(&candm[r]); }
    seg = p; p += (size_t)3 * D;
    if (NGROWS) {
        ngtab = (Mat){NGROWS, NGDIM, p, 0, 0}; p += (size_t)NGROWS * NGDIM;
        ngproj = (Mat){D, NGDIM, p, 0, 0}; p += (size_t)D * NGDIM;
        if (use_i8) { quantize_rows(&ngtab); quantize_rows(&ngproj); }
        ngsum = malloc(sizeof(float) * NGDIM);
    }
    layers = calloc(L, sizeof(Layer));
    for (int l = 0; l < L; l++) {
        Layer *y = &layers[l];
        y->n1w = p; p += D; y->n1b = p; p += D;
        y->qkv = (Mat){3 * D, D, p, 0, 0}; p += (size_t)3 * D * D;
        y->o = (Mat){D, D, p, 0, 0}; p += (size_t)D * D;
        y->n2w = p; p += D; y->n2b = p; p += D;
        y->f1 = (Mat){R * D, D, p, 0, 0}; p += (size_t)R * D * D; y->f1b = p; p += R * D;
        y->f2 = (Mat){D, R * D, p, 0, 0}; p += (size_t)D * R * D; y->f2b = p; p += D;
        y->kc = malloc(sizeof(float) * MAXLEN * D); y->vc = malloc(sizeof(float) * MAXLEN * D);
        if (use_i8) { quantize_rows(&y->qkv); quantize_rows(&y->o); quantize_rows(&y->f1); quantize_rows(&y->f2); }
    }
    normw = p; p += D; normb = p; p += D;
    if ((const char *)p - (const char *)hdr != (ptrdiff_t)msize) die("model file size does not match its header");
    if (MAXLEN > 4096) die("max_len too large");
    out = (Mat){V, D, tok, 0, 0};
    if (use_i8) quantize_rows(&out);
    tv = malloc(sizeof(float) * D);
    h = malloc(sizeof(float) * D); a = malloc(sizeof(float) * R * D); qkv = malloc(sizeof(float) * 3 * D);
    att = malloc(sizeof(float) * D); u = malloc(sizeof(float) * R * D); sc = malloc(sizeof(float) * MAXLEN); logits = malloc(sizeof(float) * V);

    const unsigned char *b = slurp(argv[2], &bsize), *c = b + 8;
    int n, branks; memcpy(&n, b, 4); memcpy(&branks, b + 4, 4);
    if (branks != RANKS) die("prompt file and model disagree on candidate ranks");
    FILE *fo = fopen(argv[3], "wb"); if (!fo) die("cannot open output file");
    int done = 0, same = 0, gen_tokens = 0, prompt_tokens = 0;
    double *tp = malloc(sizeof(double) * n), *tg = malloc(sizeof(double) * n), *tt = malloc(sizeof(double) * n);
    double t_all = now();
    fwrite(&n, 4, 1, fo);     // rewritten with the real count at the end
    for (int it = 0; it < n; it++) {
        // per prompt position: RANKS candidate ids, then all clause marks
        int plen, rlen; memcpy(&plen, c, 4); c += 4; const unsigned char *pids = c; c += 2 * plen;
        const unsigned char *pc = c; c += (size_t)2 * plen * RANKS; const unsigned char *pm = c; c += 2 * plen;
        memcpy(&rlen, c, 4); c += 4; const unsigned char *rids = c; c += 2 * rlen;
        if (it < first || (limit && done >= limit)) continue;
        uint16_t gen[MAX_NEW]; int g = 0, t = 0; uint16_t cd[8], mk;
        int skip = plen > MAXLEN - MAX_NEW - 1 ? plen - (MAXLEN - MAX_NEW - 1) : 0;
        static uint16_t seq[4096]; int op = plen - skip - 1;
        memcpy(seq, pids + 2 * skip, 2 * (size_t)(plen - skip));
        double t0 = now();
        for (int i = skip; i < plen; i++) {
            memcpy(cd, pc + (size_t)2 * RANKS * i, 2 * RANKS); memcpy(&mk, pm + 2 * i, 2);
            step(seq[t], t, cd, mk, seq, op); t++;
        }
        double t1 = now();
        for (int k = 0; k < MAX_NEW; k++) {
            int nx = next_token();
            if (nx == EOS || t >= MAXLEN - 1) break;
            gen[g++] = (uint16_t)nx; seq[t] = (uint16_t)nx; step(nx, t, NULL, 0, seq, op); t++;
        }
        double t2 = now();
        tp[done] = (t1 - t0) * 1e3; tg[done] = (t2 - t1) * 1e3; tt[done] = (t2 - t0) * 1e3;
        prompt_tokens += plen - skip; gen_tokens += g;
        same += g == rlen && memcmp(gen, rids, 2 * (size_t)g) == 0;
        fwrite(&g, 4, 1, fo); fwrite(gen, 2, g, fo);
        done++;
    }
    fseek(fo, 0, SEEK_SET); fwrite(&done, 4, 1, fo); fclose(fo);
    double wall = now() - t_all;
    if (!done) die("no items run");
    qsort(tp, done, sizeof(double), cmp_d); qsort(tg, done, sizeof(double), cmp_d); qsort(tt, done, sizeof(double), cmp_d);
#define Q(v, f) v[(int)((done - 1) * (f))]
    printf("{\"mode\": \"%s\", \"vocab\": %d, \"d\": %d, \"layers\": %d, \"items\": %d, \"same_as_reference\": %d, "
           "\"prompt_tokens\": %d, \"generated_tokens\": %d, \"wall_s\": %.2f, \"gmac\": %.3f, \"gmac_per_s\": %.3f, "
           "\"prompt_ms\": {\"median\": %.1f, \"p90\": %.1f, \"max\": %.1f}, "
           "\"generation_ms\": {\"median\": %.1f, \"p90\": %.1f, \"max\": %.1f}, "
           "\"total_ms\": {\"median\": %.1f, \"p90\": %.1f, \"max\": %.1f}}\n",
           argv[4], V, D, L, done, same, prompt_tokens, gen_tokens, wall, macs / 1e9, macs / 1e9 / wall,
           Q(tp, 0.5), Q(tp, 0.9), tp[done - 1], Q(tg, 0.5), Q(tg, 0.9), tg[done - 1], Q(tt, 0.5), Q(tt, 0.9), tt[done - 1]);
    return 0;
}
