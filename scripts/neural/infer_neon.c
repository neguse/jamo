// Runs an exported conversion model on one CPU thread with 8-bit weights, laid out for ARM cores
// that have NEON but no dot-product instruction and only a small cache. Counts its arithmetic and
// times every conversion.
//
// usage: infer_neon <model.bin> <bench.bin> <out ids.bin> [max items] [first item]
//        infer_neon selftest
// model.bin and bench.bin come from export.py. out ids.bin: int32 item count; per item int32
// length, uint16 ids. score.py reads it. selftest checks the integer kernel against the plain sum
// and the rounding, exp and GELU against the C library.
//
// What differs from infer.c, which computes the same model:
// - Weight rows are stored four at a time, interleaved in blocks of 32 columns, so that a product
//   of a matrix with a vector reads one sequential stream and loads the vector once for four rows.
// - The prompt goes through each layer as a batch: a group of four rows is applied to every prompt
//   position before the next group is read, so the weights of a layer pass through the cache once
//   per prompt and not once per position. Generation still runs one token at a time.
// - Rounding to 8 bits, exp and GELU do not call the C library.
// Build with -DREF_MATH to keep the rounding, GELU and exp of infer.c; with -DNO_SDOT to keep the
// plain NEON kernel on cores that have the dot-product instruction; with -DJAMO_MATH to compute
// exp, GELU and the float dot products with the formulas of jamo-core/src/neural/kernel.rs. A
// JAMO_MATH build without -ffast-math and with -ffp-contract=off gives the outputs of
// `jamo model run` on every CPU.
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

enum { EOS = 1, MAX_NEW = 100, BLOCK = 32 };

// q holds the 8-bit rows. When packed, rows 4g..4g+3 are stored as cols/32 blocks of
// (32 columns of row 4g, 32 of row 4g+1, 32 of row 4g+2, 32 of row 4g+3); rows left over after
// the last full group follow as plain rows at their usual offset.
typedef struct { int rows, cols, packed; const float *w; int8_t *q; float *scale; } Mat;

static double macs;          // multiply-accumulates done so far

static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }

static void die(const char *m) { fprintf(stderr, "%s\n", m); exit(1); }

static void *alloc(size_t bytes) {
    void *p = aligned_alloc(64, (bytes + 63) & ~(size_t)63);
    if (!p) die("out of memory");
    return p;
}

// Rounding, exp and GELU written with NEON intrinsics.
#if defined(__ARM_NEON) && !defined(REF_MATH) && !defined(JAMO_MATH)
#define NEON_MATH
#endif

static float dot_f(const float *a, const float *b, int n) {
#ifdef JAMO_MATH
    // four running sums, joined as (0 + 1) + (2 + 3)
    float l[4] = {0, 0, 0, 0}; int i = 0;
    for (; i + 4 <= n; i += 4) for (int k = 0; k < 4; k++) l[k] += a[i + k] * b[i + k];
    float s = (l[0] + l[1]) + (l[2] + l[3]);
    for (; i < n; i++) s += a[i] * b[i];
    return s;
#else
    float s = 0; for (int i = 0; i < n; i++) s += a[i] * b[i]; return s;
#endif
}

static int32_t dot_scalar(const int8_t *a, const int8_t *b, int n) {
    int32_t s = 0; for (int i = 0; i < n; i++) s += a[i] * b[i]; return s;
}

// d[k] = sum over n columns of row k of a packed group g times x. n is a multiple of 32; weights
// and inputs lie in [-127, 127].
static inline void dot4_s8(const int8_t *g, const int8_t *x, int n, int32_t d[4]) {
#if defined(__arm__) && defined(__ARM_NEON)
    // 32-bit ARM has 16 vector registers, too few for a compiler to keep this loop out of the
    // stack, so it is written out: 31 instructions per 32 columns of four rows. Two products fit
    // one 16-bit lane (2 * 127 * 127 < 32768), so each row needs one widening add per two multiplies.
    __asm__ volatile(
        "vmov.i32 q8, #0\n vmov.i32 q9, #0\n vmov.i32 q10, #0\n vmov.i32 q11, #0\n"
        "1:\n"
        "vld1.8 {d0-d3}, [%[x]]!\n"
        "vld1.8 {d4-d7}, [%[g]]!\n"
        "vmull.s8 q12, d4, d0\n vmull.s8 q13, d5, d1\n vmlal.s8 q12, d6, d2\n vmlal.s8 q13, d7, d3\n"
        "vld1.8 {d4-d7}, [%[g]]!\n"
        "vpadal.s16 q8, q12\n vpadal.s16 q8, q13\n"
        "vmull.s8 q14, d4, d0\n vmull.s8 q15, d5, d1\n vmlal.s8 q14, d6, d2\n vmlal.s8 q15, d7, d3\n"
        "vld1.8 {d4-d7}, [%[g]]!\n"
        "vpadal.s16 q9, q14\n vpadal.s16 q9, q15\n"
        "vmull.s8 q12, d4, d0\n vmull.s8 q13, d5, d1\n vmlal.s8 q12, d6, d2\n vmlal.s8 q13, d7, d3\n"
        "vld1.8 {d4-d7}, [%[g]]!\n"
        "vpadal.s16 q10, q12\n vpadal.s16 q10, q13\n"
        "vmull.s8 q14, d4, d0\n vmull.s8 q15, d5, d1\n vmlal.s8 q14, d6, d2\n vmlal.s8 q15, d7, d3\n"
        "subs %[n], %[n], #32\n"
        "vpadal.s16 q11, q14\n vpadal.s16 q11, q15\n"
        "bgt 1b\n"
        "vadd.i32 d16, d16, d17\n vadd.i32 d18, d18, d19\n vadd.i32 d20, d20, d21\n vadd.i32 d22, d22, d23\n"
        "vpadd.i32 d16, d16, d18\n vpadd.i32 d17, d20, d22\n"
        "vst1.32 {d16-d17}, [%[d]]\n"
        : [x] "+r"(x), [g] "+r"(g), [n] "+r"(n)
        : [d] "r"(d)
        : "q0", "q1", "q2", "q3", "q8", "q9", "q10", "q11", "q12", "q13", "q14", "q15", "cc", "memory");
#elif defined(__ARM_FEATURE_DOTPROD) && !defined(NO_SDOT)
    int32x4_t a0 = vdupq_n_s32(0), a1 = a0, a2 = a0, a3 = a0;
    for (int i = 0; i < n; i += 32, g += 128) {
        int8x16_t xa = vld1q_s8(x + i), xb = vld1q_s8(x + i + 16);
        a0 = vdotq_s32(vdotq_s32(a0, vld1q_s8(g), xa), vld1q_s8(g + 16), xb);
        a1 = vdotq_s32(vdotq_s32(a1, vld1q_s8(g + 32), xa), vld1q_s8(g + 48), xb);
        a2 = vdotq_s32(vdotq_s32(a2, vld1q_s8(g + 64), xa), vld1q_s8(g + 80), xb);
        a3 = vdotq_s32(vdotq_s32(a3, vld1q_s8(g + 96), xa), vld1q_s8(g + 112), xb);
    }
    d[0] = vaddvq_s32(a0); d[1] = vaddvq_s32(a1); d[2] = vaddvq_s32(a2); d[3] = vaddvq_s32(a3);
#elif defined(__ARM_NEON)
    int32x4_t a0 = vdupq_n_s32(0), a1 = a0, a2 = a0, a3 = a0;
    for (int i = 0; i < n; i += 32, g += 128) {
        int8x16_t xa = vld1q_s8(x + i), xb = vld1q_s8(x + i + 16);
        int8x8_t xal = vget_low_s8(xa), xah = vget_high_s8(xa), xbl = vget_low_s8(xb), xbh = vget_high_s8(xb);
#define ROW(acc, off) { \
            int8x16_t ua = vld1q_s8(g + (off)), ub = vld1q_s8(g + (off) + 16); \
            int16x8_t lo = vmlal_s8(vmull_s8(vget_low_s8(ua), xal), vget_low_s8(ub), xbl); \
            int16x8_t hi = vmlal_s8(vmull_s8(vget_high_s8(ua), xah), vget_high_s8(ub), xbh); \
            acc = vpadalq_s16(vpadalq_s16(acc, lo), hi); }
        ROW(a0, 0) ROW(a1, 32) ROW(a2, 64) ROW(a3, 96)
#undef ROW
    }
    d[0] = vaddvq_s32(a0); d[1] = vaddvq_s32(a1); d[2] = vaddvq_s32(a2); d[3] = vaddvq_s32(a3);
#else
    d[0] = d[1] = d[2] = d[3] = 0;
    for (int i = 0; i < n; i += 32, g += 128)
        for (int k = 0; k < 4; k++) d[k] += dot_scalar(g + 32 * k, x + i, 32);
#endif
}

// q[c] = x[c] / s rounded to nearest, with s = max|x| / 127; returns s.
static float quantize_vec(const float *x, int n, int8_t *q) {
#ifdef REF_MATH
    float mx = 1e-12f;
    for (int c = 0; c < n; c++) if (fabsf(x[c]) > mx) mx = fabsf(x[c]);
    float xs = mx / 127.0f;
    for (int c = 0; c < n; c++) q[c] = (int8_t)lrintf(x[c] / xs);
    return xs;
#else
    float mx = 1e-12f; int c = 0;
#ifdef __ARM_NEON
    float32x4_t m = vdupq_n_f32(0);
    for (; c + 4 <= n; c += 4) m = vmaxq_f32(m, vabsq_f32(vld1q_f32(x + c)));
    float32x2_t m2 = vmax_f32(vget_low_f32(m), vget_high_f32(m));
    m2 = vpmax_f32(m2, m2);
    if (vget_lane_f32(m2, 0) > mx) mx = vget_lane_f32(m2, 0);
#endif
    for (; c < n; c++) if (fabsf(x[c]) > mx) mx = fabsf(x[c]);
    float inv = 127.0f / mx;
    c = 0;
#ifdef __ARM_NEON
    // Adding 1.5 * 2^23 leaves the nearest integer in the low bits of the float.
    const float32x4_t magic = vdupq_n_f32(12582912.0f), vinv = vdupq_n_f32(inv);
    const int32x4_t mbits = vreinterpretq_s32_f32(magic);
#define RND(k) vqmovn_s32(vsubq_s32(vreinterpretq_s32_f32(vaddq_f32(vmulq_f32(vld1q_f32(x + c + (k)), vinv), magic)), mbits))
    for (; c + 16 <= n; c += 16)
        vst1q_s8(q + c, vcombine_s8(vqmovn_s16(vcombine_s16(RND(0), RND(4))), vqmovn_s16(vcombine_s16(RND(8), RND(12)))));
#undef RND
#endif
    for (; c < n; c++) q[c] = (int8_t)lrintf(x[c] * inv);
    return mx / 127.0f;
#endif
}

#ifdef NEON_MATH
// exp for x <= 0, four at a time: 2^n * polynomial(x - n ln 2), the single-precision Cephes form.
static inline float32x4_t exp4(float32x4_t x) {
    const float32x4_t magic = vdupq_n_f32(12582912.0f);
    x = vmaxq_f32(x, vdupq_n_f32(-87.0f));
    int32x4_t n = vsubq_s32(vreinterpretq_s32_f32(vaddq_f32(vmulq_n_f32(x, 1.44269504088896341f), magic)), vreinterpretq_s32_f32(magic));
    float32x4_t fn = vcvtq_f32_s32(n);
    x = vmlsq_f32(x, fn, vdupq_n_f32(0.693359375f));
    x = vmlsq_f32(x, fn, vdupq_n_f32(-2.12194440e-4f));
    float32x4_t y = vdupq_n_f32(1.9875691500e-4f);
    y = vmlaq_f32(vdupq_n_f32(1.3981999507e-3f), y, x);
    y = vmlaq_f32(vdupq_n_f32(8.3334519073e-3f), y, x);
    y = vmlaq_f32(vdupq_n_f32(4.1665795894e-2f), y, x);
    y = vmlaq_f32(vdupq_n_f32(1.6666665459e-1f), y, x);
    y = vmlaq_f32(vdupq_n_f32(5.0000001201e-1f), y, x);
    y = vmlaq_f32(vaddq_f32(x, vdupq_n_f32(1.0f)), y, vmulq_f32(x, x));
    return vmulq_f32(y, vreinterpretq_f32_s32(vshlq_n_s32(vaddq_s32(n, vdupq_n_s32(127)), 23)));
}
#endif

#ifdef JAMO_MATH
// exp for x <= 0: the arithmetic of exp4, one value at a time.
static float exp_neg(float x) {
    union { float f; int32_t i; } u, m, r;
    m.f = 12582912.0f;
    x = x > -87.0f ? x : -87.0f;
    u.f = x * 1.44269504088896341f + m.f;
    int32_t n = u.i - m.i; if (n < -126) n = -126; if (n > 0) n = 0;
    float fn = (float)n;
    x = x - fn * 0.693359375f;
    x = x - fn * -2.12194440e-4f;
    float y = 1.9875691500e-4f;
    y = 1.3981999507e-3f + y * x;
    y = 8.3334519073e-3f + y * x;
    y = 4.1665795894e-2f + y * x;
    y = 1.6666665459e-1f + y * x;
    y = 5.0000001201e-1f + y * x;
    y = (x + 1.0f) + y * (x * x);
    r.i = (int32_t)((uint32_t)(n + 127) << 23);
    return y * r.f;
}

// e^-y for 0 <= y <= 36, and erf by its series 2/sqrt(pi) e^(-z^2) sum 2^n z^(2n+1) / (2n+1)!!,
// with nothing but + - * / so that every C library gives the same table.
static double exp_neg64(double y) {
    double r = y / 64.0, term = 1.0, sum = 1.0;
    for (int n = 1; n <= 24; n++) { term *= -r / (double)n; sum += term; }
    for (int k = 0; k < 6; k++) sum *= sum;
    return sum;
}
static double erf_series(double z) {
    double a = z < 0 ? -z : z;
    if (a >= 6.0) return z < 0 ? -1.0 : 1.0;
    double term = a, sum = a, n = 0.0;
    while (term > sum * 1e-17) { n += 1.0; term *= 2.0 * a * a / (2.0 * n + 1.0); sum += term; }
    double r = 1.1283791670955126 * exp_neg64(a * a) * sum;
    return z < 0 ? -r : r;
}
#endif

// v[j] = exp(v[j] - mx) for j < n; returns their sum. v must have room for three more floats.
static float exp_shifted(float *v, int n, float mx) {
    float sum = 0; int j = 0;
#ifdef NEON_MATH
    float32x4_t vmx = vdupq_n_f32(mx);
    for (int k = n; k < ((n + 3) & ~3); k++) v[k] = mx - 100.0f;
    for (; j < n; j += 4) vst1q_f32(v + j, exp4(vsubq_f32(vld1q_f32(v + j), vmx)));
    for (j = 0; j < n; j++) sum += v[j];
#elif defined(JAMO_MATH)
    for (; j < n; j++) v[j] = exp_neg(v[j] - mx);
    for (j = 0; j < n; j++) sum += v[j];
#else
    for (; j < n; j++) { v[j] = expf(v[j] - mx); sum += v[j]; }
#endif
    return sum;
}

// GELU by linear interpolation in a table over [-8, 8] with 128 steps per unit.
enum { GELU_N = 2048 };
static float gelu_tab[GELU_N + 2], gelu_pair[2 * (GELU_N + 1)];   // pair i: table value i, step to value i + 1
static void gelu_init(void) {
    for (int i = 0; i <= GELU_N + 1; i++) {
        float x = (float)(i - GELU_N / 2) / 128.0f;
#ifdef JAMO_MATH
        gelu_tab[i] = (float)(0.5 * (double)x * (1.0 + erf_series((double)x / 1.4142135623730951)));
#else
        gelu_tab[i] = 0.5f * x * (1.0f + erff(x * 0.70710678f));
#endif
    }
    for (int i = 0; i <= GELU_N; i++) { gelu_pair[2 * i] = gelu_tab[i]; gelu_pair[2 * i + 1] = gelu_tab[i + 1] - gelu_tab[i]; }
}
static inline float gelu(float x) {
#ifdef REF_MATH
    return 0.5f * x * (1.0f + erff(x * 0.70710678f));
#elif defined(JAMO_MATH)
    // the table over [-8, 8], its first entry below and x itself above
    float t = (x + 8.0f) * 128.0f;
    if (!(t >= 0.0f)) t = 0.0f;
    if (t > (float)GELU_N - 0.01f) t = (float)GELU_N - 0.01f;
    int i = (int)t; float f = t - (float)i;
    float y = gelu_tab[i] + f * (gelu_tab[i + 1] - gelu_tab[i]);
    return x >= 8.0f ? x : y;
#else
    if (x <= -8.0f) return 0.0f;
    if (x >= 8.0f) return x;
    float t = (x + 8.0f) * 128.0f; int i = (int)t; float f = t - (float)i;
    return gelu_tab[i] + f * (gelu_tab[i + 1] - gelu_tab[i]);
#endif
}

// u[i] = gelu(u[i]) for i < n.
static void gelu_vec(float *u, int n) {
    int i = 0;
#ifdef NEON_MATH
    const float32x4_t eight = vdupq_n_f32(8.0f), top = vdupq_n_f32((float)GELU_N - 0.01f), zero = vdupq_n_f32(0);
    for (; i + 4 <= n; i += 4) {
        float32x4_t x = vld1q_f32(u + i);
        float32x4_t t = vminq_f32(vmaxq_f32(vmulq_n_f32(vaddq_f32(x, eight), 128.0f), zero), top);
        int32x4_t k = vcvtq_s32_f32(t);
        float32x4_t f = vsubq_f32(t, vcvtq_f32_s32(k));
        float32x4x2_t z = vuzpq_f32(
            vcombine_f32(vld1_f32(gelu_pair + 2 * vgetq_lane_s32(k, 0)), vld1_f32(gelu_pair + 2 * vgetq_lane_s32(k, 1))),
            vcombine_f32(vld1_f32(gelu_pair + 2 * vgetq_lane_s32(k, 2)), vld1_f32(gelu_pair + 2 * vgetq_lane_s32(k, 3))));
        vst1q_f32(u + i, vbslq_f32(vcgeq_f32(x, eight), x, vmlaq_f32(z.val[0], f, z.val[1])));
    }
#endif
    for (; i < n; i++) u[i] = gelu(u[i]);
}

// Turns the float rows of m into 8-bit rows with one scale per row, packed when pack is set and
// the width allows it.
static void quantize_rows(Mat *m, int pack) {
    size_t n = (size_t)m->rows * m->cols;
    int8_t *plain = alloc(n);
    m->scale = alloc(sizeof(float) * (m->rows + 4));
    for (int r = 0; r < m->rows; r++) {
        const float *w = m->w + (size_t)r * m->cols; float mx = 1e-12f;
        for (int c = 0; c < m->cols; c++) if (fabsf(w[c]) > mx) mx = fabsf(w[c]);
        m->scale[r] = mx / 127.0f;
        for (int c = 0; c < m->cols; c++) plain[(size_t)r * m->cols + c] = (int8_t)lrintf(w[c] / m->scale[r]);
    }
    m->packed = pack && m->cols % BLOCK == 0;
    if (!m->packed) { m->q = plain; return; }
    m->q = alloc(n);
    memcpy(m->q, plain, n);
    for (int r = 0; r + 4 <= m->rows; r += 4) {
        int8_t *g = m->q + (size_t)r * m->cols;
        for (int b = 0; b < m->cols; b += BLOCK)
            for (int k = 0; k < 4; k++) memcpy(g + 4 * b + BLOCK * k, plain + (size_t)(r + k) * m->cols + b, BLOCK);
    }
    free(plain);
}

// Copies 8-bit row r of m to dst.
static void row_get(const Mat *m, int r, int8_t *dst) {
    if (!m->packed || r >= (m->rows & ~3)) { memcpy(dst, m->q + (size_t)r * m->cols, m->cols); return; }
    const int8_t *g = m->q + (size_t)(r & ~3) * m->cols; int k = r & 3;
    for (int b = 0; b < m->cols; b += BLOCK) memcpy(dst + b, g + 4 * b + BLOCK * k, BLOCK);
}

// Y[t * ystride + r] = (row r of m) . (input t) (+ bias[r]) for t < T. Input t is the 8-bit vector
// XQ + t * cols with scale XS[t]. Positions are taken in chunks small enough that their inputs and
// one group of rows stay in a 32 KiB cache together.
static void matmul(const Mat *m, const int8_t *XQ, const float *XS, int T, const float *bias, float *Y, size_t ystride) {
    macs += (double)T * m->rows * m->cols;
    int chunk = 12288 / m->cols; if (chunk < 1) chunk = 1;
    int full = m->packed ? m->rows & ~3 : 0;
    for (int t0 = 0; t0 < T; t0 += chunk) {
        int t1 = t0 + chunk < T ? t0 + chunk : T;
        for (int r = 0; r < full; r += 4) {
            const int8_t *g = m->q + (size_t)r * m->cols;
#ifdef NEON_MATH
            float32x4_t sc4 = vld1q_f32(m->scale + r), b4 = bias ? vld1q_f32(bias + r) : vdupq_n_f32(0);
#endif
            for (int t = t0; t < t1; t++) {
                int32_t d[4]; dot4_s8(g, XQ + (size_t)t * m->cols, m->cols, d);
                float *y = Y + (size_t)t * ystride + r;
#ifdef NEON_MATH
                vst1q_f32(y, vaddq_f32(vmulq_f32(vcvtq_f32_s32(vld1q_s32(d)), vmulq_n_f32(sc4, XS[t])), b4));
#else
                for (int k = 0; k < 4; k++) y[k] = m->scale[r + k] * XS[t] * (float)d[k] + (bias ? bias[r + k] : 0.0f);
#endif
            }
        }
        for (int r = full; r < m->rows; r++)
            for (int t = t0; t < t1; t++)
                Y[(size_t)t * ystride + r] = m->scale[r] * XS[t] * (float)dot_scalar(m->q + (size_t)r * m->cols, XQ + (size_t)t * m->cols, m->cols) + (bias ? bias[r] : 0.0f);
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
static Layer *layers;
// Work space. HS, QKV, AS and US hold one row per position of a batch; XQ its 8-bit inputs.
static float *tv, *ngsum, *tmp, *h, *att, *sc, *logits, *HS, *QKV, *AS, *US, *XS;
static int8_t *XQ, *xq1, *rowq;

static void matvec(const Mat *m, const float *x, const float *bias, float *y) {
    float xs = quantize_vec(x, m->cols, xq1);
    matmul(m, xq1, &xs, 1, bias, y, 0);
}

// The token vector of id: its 8-bit row times its scale.
static const float *tokvec(int id) {
    row_get(&out, id, rowq);
    float s = out.scale[id];
    for (int i = 0; i < D; i++) tv[i] = s * rowq[i];
    return tv;
}

static int64_t ng_hash(int64_t salt, const uint16_t *x, int n) {
    int64_t v = salt;
    for (int i = 0; i < n; i++) v = (v * 1000003 + x[i]) % 2147483647;
    return v % (NGROWS - 1) + 1;
}

// Add the n-gram rows of position t to e. seq holds the ids up to t, and inside the prompt the
// following ones as well; op is the position of the last prompt token.
static void add_ngrams(float *e, const uint16_t *seq, int t, int op) {
    int64_t rows[4] = {0, 0, 0, 0};
    if (t >= 1) rows[0] = ng_hash(1, seq + t - 1, 2);
    if (t >= 2) rows[1] = ng_hash(2, seq + t - 2, 3);
    if (t + 1 < op) rows[2] = ng_hash(3, seq + t, 2);
    if (t + 2 < op) rows[3] = ng_hash(4, seq + t, 3);
    memset(ngsum, 0, sizeof(float) * NGDIM);
    for (int k = 0; k < 4; k++) if (rows[k]) {
        const int8_t *q = ngtab.q + (size_t)rows[k] * NGDIM; float s = ngtab.scale[rows[k]];
        for (int i = 0; i < NGDIM; i++) ngsum[i] += s * q[i];
    }
    matvec(&ngproj, ngsum, NULL, tmp);
    for (int i = 0; i < D; i++) e[i] += tmp[i];
}

// The input vector of token id at position t, written to e. cand points at the RANKS candidate
// ids of this position (NULL past the prompt); mark is its clause mark. seq and op are what
// add_ngrams needs.
static void embed(float *e, int id, int t, const uint16_t *cand, int mark, const uint16_t *seq, int op) {
    const float *v = tokvec(id);
    for (int i = 0; i < D; i++) e[i] = v[i] + pos[(size_t)t * D + i];
    if (cand) {
        for (int r = 0; r < RANKS; r++) if (cand[r]) {
            matvec(&candm[r], tokvec(cand[r]), NULL, tmp);
            for (int i = 0; i < D; i++) e[i] += tmp[i];
        }
        if (mark) for (int i = 0; i < D; i++) e[i] += seg[(size_t)mark * D + i];
    }
    if (NGROWS) add_ngrams(e, seq, t, op);
}

// Runs the T input vectors in HS, which sit at positions t0 .. t0 + T - 1, through all layers.
// Their keys and values join the cache; HS holds the outputs, before the final normalisation.
static void forward(int T, int t0) {
    int dh = D / H; float inv = 1.0f / sqrtf((float)dh);
    for (int l = 0; l < L; l++) {
        Layer *y = &layers[l];
        for (int t = 0; t < T; t++) { layernorm(HS + (size_t)t * D, y->n1w, y->n1b, tmp, D); XS[t] = quantize_vec(tmp, D, XQ + (size_t)t * D); }
        matmul(&y->qkv, XQ, XS, T, NULL, QKV, 3 * (size_t)D);
        for (int t = 0; t < T; t++) {
            memcpy(y->kc + (size_t)(t0 + t) * D, QKV + (size_t)t * 3 * D + D, sizeof(float) * D);
            memcpy(y->vc + (size_t)(t0 + t) * D, QKV + (size_t)t * 3 * D + 2 * D, sizeof(float) * D);
        }
        for (int t = 0; t < T; t++) {
            int p = t0 + t;
            for (int k = 0; k < H; k++) {
                const float *q = QKV + (size_t)t * 3 * D + k * dh; float mx = -1e30f, sum;
                for (int j = 0; j <= p; j++) { sc[j] = dot_f(q, y->kc + (size_t)j * D + k * dh, dh) * inv; if (sc[j] > mx) mx = sc[j]; }
                sum = exp_shifted(sc, p + 1, mx);
                float *o = att + k * dh; memset(o, 0, sizeof(float) * dh);
                for (int j = 0; j <= p; j++) { float w = sc[j] / sum; const float *v = y->vc + (size_t)j * D + k * dh; for (int i = 0; i < dh; i++) o[i] += w * v[i]; }
            }
            macs += 2.0 * (p + 1) * D;
            XS[t] = quantize_vec(att, D, XQ + (size_t)t * D);
        }
        matmul(&y->o, XQ, XS, T, NULL, AS, D);
        for (int i = 0; i < T * D; i++) HS[i] += AS[i];
        for (int t = 0; t < T; t++) { layernorm(HS + (size_t)t * D, y->n2w, y->n2b, tmp, D); XS[t] = quantize_vec(tmp, D, XQ + (size_t)t * D); }
        matmul(&y->f1, XQ, XS, T, y->f1b, US, (size_t)R * D);
        for (int t = 0; t < T; t++) {
            float *u = US + (size_t)t * R * D;
            gelu_vec(u, R * D);
            XS[t] = quantize_vec(u, R * D, XQ + (size_t)t * R * D);
        }
        matmul(&y->f2, XQ, XS, T, y->f2b, AS, D);
        for (int i = 0; i < T * D; i++) HS[i] += AS[i];
    }
}

// The most likely next token after the last position run through forward.
static int next_token(int T) {
    layernorm(HS + (size_t)(T - 1) * D, normw, normb, h, D);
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

// Checks the integer kernel against the plain sum, and the fast rounding, exp and GELU against libm.
static int selftest(void) {
    static int8_t rows[4 * 768], g[4 * 768], x[768]; uint32_t s = 12345; int bad = 0;
    for (int round = 0; round < 3000; round++) {
        int n = (int[]){32, 192, 768}[round % 3], extreme = round % 7 == 0;
        for (int i = 0; i < 4 * 768; i++) { s = s * 1664525u + 1013904223u; rows[i] = extreme ? ((s >> 9) & 1 ? 127 : -127) : (int8_t)((int)((s >> 8) % 255) - 127); }
        for (int i = 0; i < 768; i++) { s = s * 1664525u + 1013904223u; x[i] = extreme ? ((s >> 9) & 1 ? 127 : -127) : (int8_t)((int)((s >> 8) % 255) - 127); }
        for (int b = 0; b < n; b += BLOCK) for (int k = 0; k < 4; k++) memcpy(g + 4 * b + BLOCK * k, rows + k * 768 + b, BLOCK);
        int32_t d[4]; dot4_s8(g, x, n, d);
        for (int k = 0; k < 4; k++) bad += d[k] != dot_scalar(rows + k * 768, x, n);
    }
    printf("dot4 mismatches %d\n", bad);
    double worst = 0; float v[8];
    for (float a = -87.0f; a <= 0.0f; a += 0.0137f) {
        for (int k = 0; k < 4; k++) v[k] = a + 0.001f * k;
        float ref[4]; for (int k = 0; k < 4; k++) ref[k] = expf(v[k]);
        exp_shifted(v, 4, 0.0f);
        for (int k = 0; k < 4; k++) { double e = fabs(v[k] - ref[k]) / ref[k]; if (e > worst) worst = e; }
    }
    printf("exp worst relative error %.3g\n", worst);
    double exp_worst = worst;
    gelu_init(); worst = 0;
    for (float a = -9.0f; a <= 9.0f; a += 0.00137f) { double e = fabs(gelu(a) - 0.5 * a * (1.0 + erf(a * 0.7071067811865476))); if (e > worst) worst = e; }
    static float gv[772]; int gn = 0;
    for (float a = -9.0f; a <= 9.0f; a += 0.00137f) {
        gv[gn++] = a;
        if (gn == 772) { static float gw[772]; memcpy(gw, gv, sizeof gv); gelu_vec(gw, gn); for (int i = 0; i < gn; i++) { double e = fabs(gw[i] - 0.5 * gv[i] * (1.0 + erf(gv[i] * 0.7071067811865476))); if (e > worst) worst = e; } gn = 0; }
    }
    printf("gelu worst absolute error %.3g\n", worst);
    static float fx[768]; static int8_t q1[768], q2[768]; int qbad = 0;
    for (int round = 0; round < 200; round++) {
        for (int i = 0; i < 768; i++) { s = s * 1664525u + 1013904223u; fx[i] = ((float)(s >> 8) / 8388608.0f - 1.0f) * (round % 3 ? 5.0f : 0.01f); }
        float xs = quantize_vec(fx, 768, q1); float mx = xs * 127.0f, inv = 127.0f / mx;
        for (int i = 0; i < 768; i++) { q2[i] = (int8_t)lrintf(fx[i] * inv); qbad += q1[i] != q2[i]; }
    }
    printf("quantize mismatches %d\n", qbad);
    return bad || qbad || exp_worst > 1e-4 || worst > 1e-4;
}

int main(int argc, char **argv) {
    if (argc == 2 && strcmp(argv[1], "selftest") == 0) return selftest();
    if (argc < 4) die("usage: infer_neon <model.bin> <bench.bin> <out ids.bin> [max items] [first item]");
    int limit = argc > 4 ? atoi(argv[4]) : 0, first = argc > 5 ? atoi(argv[5]) : 0;
    gelu_init();
    size_t msize, bsize;
    const int32_t *hdr = slurp(argv[1], &msize);
    if (hdr[0] != 0x4B4B4333) die("not a model file");
    V = hdr[1]; D = hdr[2]; L = hdr[3]; H = hdr[4]; R = hdr[5]; MAXLEN = hdr[6]; RANKS = hdr[7]; NGROWS = hdr[8]; NGDIM = hdr[9];
    if (RANKS < 1 || RANKS > 8) die("unsupported number of candidate ranks");
    if (MAXLEN > 4096) die("max_len too large");
    const float *p = (const float *)(hdr + 10);
    tok = p; p += (size_t)V * D; pos = p; p += (size_t)MAXLEN * D;
    for (int r = 0; r < RANKS; r++) { candm[r] = (Mat){D, D, 0, p, 0, 0}; p += (size_t)D * D; quantize_rows(&candm[r], 1); }
    seg = p; p += (size_t)3 * D;
    if (NGROWS) {
        ngtab = (Mat){NGROWS, NGDIM, 0, p, 0, 0}; p += (size_t)NGROWS * NGDIM;
        ngproj = (Mat){D, NGDIM, 0, p, 0, 0}; p += (size_t)D * NGDIM;
        quantize_rows(&ngtab, 0); quantize_rows(&ngproj, 1);
        ngsum = alloc(sizeof(float) * NGDIM);
    }
    layers = calloc(L, sizeof(Layer));
    for (int l = 0; l < L; l++) {
        Layer *y = &layers[l];
        y->n1w = p; p += D; y->n1b = p; p += D;
        y->qkv = (Mat){3 * D, D, 0, p, 0, 0}; p += (size_t)3 * D * D;
        y->o = (Mat){D, D, 0, p, 0, 0}; p += (size_t)D * D;
        y->n2w = p; p += D; y->n2b = p; p += D;
        y->f1 = (Mat){R * D, D, 0, p, 0, 0}; p += (size_t)R * D * D; y->f1b = p; p += R * D;
        y->f2 = (Mat){D, R * D, 0, p, 0, 0}; p += (size_t)D * R * D; y->f2b = p; p += D;
        y->kc = alloc(sizeof(float) * MAXLEN * D); y->vc = alloc(sizeof(float) * MAXLEN * D);
        quantize_rows(&y->qkv, 1); quantize_rows(&y->o, 1); quantize_rows(&y->f1, 1); quantize_rows(&y->f2, 1);
    }
    normw = p; p += D; normb = p; p += D;
    if ((const char *)p - (const char *)hdr != (ptrdiff_t)msize) die("model file size does not match its header");
    out = (Mat){V, D, 0, tok, 0, 0};
    quantize_rows(&out, 1);
    int wide = R * D > NGDIM ? R * D : NGDIM;
    tv = alloc(sizeof(float) * D); tmp = alloc(sizeof(float) * wide); h = alloc(sizeof(float) * D); att = alloc(sizeof(float) * D);
    sc = alloc(sizeof(float) * (MAXLEN + 4)); logits = alloc(sizeof(float) * (V + 4));
    HS = alloc(sizeof(float) * MAXLEN * D); QKV = alloc(sizeof(float) * MAXLEN * 3 * D); AS = alloc(sizeof(float) * MAXLEN * D);
    US = alloc(sizeof(float) * (size_t)MAXLEN * R * D); XS = alloc(sizeof(float) * MAXLEN);
    XQ = alloc((size_t)MAXLEN * R * D); xq1 = alloc(wide); rowq = alloc(D);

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
            embed(HS + (size_t)t * D, seq[t], t, cd, mk, seq, op); t++;
        }
        forward(t, 0);
        double t1 = now();
        int nx = next_token(t);
        for (int k = 0; k < MAX_NEW; k++) {
            if (nx == EOS || t >= MAXLEN - 1) break;
            gen[g++] = (uint16_t)nx; seq[t] = (uint16_t)nx;
            embed(HS, nx, t, NULL, 0, seq, op);
            forward(1, t); t++;
            if (k + 1 < MAX_NEW) nx = next_token(1);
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
    printf("{\"mode\": \"i8\", \"vocab\": %d, \"d\": %d, \"layers\": %d, \"items\": %d, \"same_as_reference\": %d, "
           "\"prompt_tokens\": %d, \"generated_tokens\": %d, \"wall_s\": %.2f, \"gmac\": %.3f, \"gmac_per_s\": %.3f, "
           "\"prompt_ms\": {\"median\": %.1f, \"p90\": %.1f, \"max\": %.1f}, "
           "\"generation_ms\": {\"median\": %.1f, \"p90\": %.1f, \"max\": %.1f}, "
           "\"total_ms\": {\"median\": %.1f, \"p90\": %.1f, \"max\": %.1f}}\n",
           V, D, L, done, same, prompt_tokens, gen_tokens, wall, macs / 1e9, macs / 1e9 / wall,
           Q(tp, 0.5), Q(tp, 0.9), tp[done - 1], Q(tg, 0.5), Q(tg, 0.9), tg[done - 1], Q(tt, 0.5), Q(tt, 0.9), tt[done - 1]);
    return 0;
}
