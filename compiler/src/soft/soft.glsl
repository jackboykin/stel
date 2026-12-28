#version 460
#extension GL_ARB_gpu_shader_int64 : require
#extension GL_EXT_spirv_intrinsics : require

// Arithmetic the card has no instruction for. Each function is laid in line
// where it is needed (`lower/soft.rs`), so it has one block: it chooses by
// `mix` and joins truths by `any`, never by a branch, and takes its parameters as `const`.

const uint SIGN = 0x80000000u;
const uint EXPONENT = 0x7ff00000u;
const uint ONE = 0x3ff00000u;

// `!=`, but false of a NaN.
spirv_instruction(id = 182) bool differs(double a, double b);

uint high(const double x) {
  return unpackDouble2x32(x).y;
}

double power(const uint high) {
  return packDouble2x32(uvec2(0u, high));
}

// `x` with other bits above its low dword.
double topped(const double x, const uint high) {
  return packDouble2x32(uvec2(unpackDouble2x32(x).x, high));
}

// 2^256 for an `x` below 2^-767, as what that adds to an exponent: the steps
// below would lose so small an `x`, and a denormal becomes normal.
uint lift(const double x) {
  return mix(0u, 256u << 20, (high(x) & EXPONENT) < 256u << 20);
}

// `x / y`, with `y` as `m * 2^k`, `m` in [2, 4). A Newton step sharpens the
// single reciprocal of `m`, one more the quotient by its remainder, and only
// then is it scaled by `2^-k`, so nothing overflows midway. A zero's `2^-k` is
// infinity, and an infinity's and a NaN's is zero.
double quotient(const double x, const double y) {
  uint up = lift(x), down = lift(y);
  double over = x * power(up + ONE);
  double under = y * power(down + ONE);
  uint top = high(under);
  double m = topped(under, top & ~EXPONENT | 0x40000000u);
  double r = double(1.0 / float(m));
  r = fma(fma(-m, r, 1.0lf), r, r);
  double q = over * r;
  double left = fma(-m, q, over);
  // A zero leaves no remainder and keeps its sign; an infinity leaves NaN.
  q = mix(q, fma(left, r, q), differs(left, 0.0lf));
  q = q * power(EXPONENT - (top & EXPONENT)) * power(down - up + ONE);
  return mix(q, y, isnan(y));
}

// The square root of `x`, as `m * 4^k` with `m` in [1, 4): Goldschmidt's step
// sharpens the single reciprocal root of `m`, and a Newton step from what
// `g * g` leaves of `m` lands on the nearest double.
double root(const double x) {
  uint up = lift(x);
  double raised = x * power(up + ONE);
  uint top = high(raised), exponent = top & EXPONENT;
  double m = topped(raised, top & ~EXPONENT | 0x40000000u - (top & 0x00100000u));
  double r = double(inversesqrt(float(m)));
  double g = m * r, h = r * -0.5lf;
  double off = fma(g, h, 0.5lf);
  g = fma(g, off, g);
  h = fma(h, off, h);
  g = fma(fma(g, g, -m), h, g);
  // Half the exponent, less half of what `x` was raised by.
  g *= power((exponent + ONE - up) >> 1 & EXPONENT);
  // Zero, infinity and NaN are their own roots; below zero it is NaN already.
  return mix(g, x, any(bvec2(exponent == 0u, int(top) >= int(EXPONENT))));
}

// `x` rounded to a single with its last bit set where inexact, so that
// rounding it on to a half rounds as `x` would.
float odd(const double x) {
  float near = float(x);
  double back = double(near);
  uint bits = floatBitsToUint(near);
  bits -= mix(0u, 1u, abs(back) > abs(x));
  return uintBitsToFloat(bits | mix(0u, 1u, differs(back, x)));
}

// `x`, or minus it where `sign` is all ones.
uint turned(const uint x, const uint sign) {
  return (x ^ sign) - sign;
}

uint64_t turned(const uint64_t x, const uint64_t sign) {
  return (x ^ sign) - sign;
}

uint64_t size(const int64_t x) {
  return turned(uint64_t(x), uint64_t(x >> 63));
}

int64_t signum(const int64_t x) {
  return x >> 63 | mix(0l, 1l, x != 0l);
}

// A carry into the word above, as what an extended sum returns beside its own.
uint64_t less(const uint64_t a, const uint64_t b) {
  return mix(0ul, 1ul, a < b);
}

#define ENDS(T)                       \
  T least(const T a, const T b) {     \
    return mix(b, a, a < b);          \
  }                                   \
  T most(const T a, const T b) {      \
    return mix(a, b, a < b);          \
  }                                   \
  T held(const T x, const T low, const T high) { \
    return least(most(x, low), high); \
  }
ENDS(int64_t)
ENDS(uint64_t)

// The high half of `a * b`.
uint64_t above(const uint64_t a, const uint64_t b) {
  uint a0 = uint(a), a1 = uint(a >> 32), b0 = uint(b), b1 = uint(b >> 32);
  uint64_t across = uint64_t(a1) * b0 + (uint64_t(a0) * b0 >> 32);
  uint64_t back = uint64_t(a0) * b1 + uint(across);
  return uint64_t(a1) * b1 + (across >> 32) + (back >> 32);
}

int64_t above(const int64_t a, const int64_t b) {
  int64_t high = int64_t(above(uint64_t(a), uint64_t(b)));
  return high - (a >> 63 & b) - (b >> 63 & a);
}

// `a / b`, exact for every `b` but zero. `r` starts at or below `2^32 / b`:
// the scale is short of 2^32 by more than the conversion and the reciprocal
// can be off, or the step after would wrap. A Newton step in integers leaves
// the quotient at most 2 short. Both widths hold with the reciprocal two
// places off either way (3e8 pairs on a host, 2026-12-28).
uint quotient(const uint a, const uint b) {
  uint r = uint(1.0 / float(b) * uintBitsToFloat(0x4f7ffff8u));
  r += uint(uint64_t(r) * (0u - b * r) >> 32);
  uint q = uint(uint64_t(a) * r >> 32);
  uint left = a - q * b;
  bool more = left >= b;
  q = mix(q, q + 1u, more);
  left = mix(left, left - b, more);
  return mix(q, q + 1u, left >= b);
}

// The same at twice the width, where a single is so coarse a start that it
// takes two steps.
uint64_t quotient(const uint64_t a, const uint64_t b) {
  float start = 1.0 / (float(uint(b >> 32)) * 4294967296.0 + float(uint(b))) * uintBitsToFloat(0x5f7ffff8u);
  float top = trunc(start * uintBitsToFloat(0x2f800000u));
  uint64_t r = packUint2x32(uvec2(uint(top * -4294967296.0 + start), uint(top)));
  r += above(r, (0ul - b) * r);
  r += above(r, (0ul - b) * r);
  uint64_t q = above(a, r);
  uint64_t left = a - q * b;
  bool more = left >= b;
  q = mix(q, q + 1ul, more);
  left = mix(left, left - b, more);
  return mix(q, q + 1ul, left >= b);
}

// A remainder takes the sign of `a`, and a modulus that of `b`.
#define SIGNED(I, U, TOP)                                            \
  I quotient(const I a, const I b) {                                 \
    U x = U(a >> TOP), y = U(b >> TOP);                              \
    return I(turned(turned(U(a), x) / turned(U(b), y), x ^ y));      \
  }                                                                  \
  I remainder(const I a, const I b) {                                \
    U x = U(a >> TOP), y = U(b >> TOP);                              \
    return I(turned(turned(U(a), x) % turned(U(b), y), x));          \
  }                                                                  \
  I modulus(const I a, const I b) {                                  \
    I left = remainder(a, b);                                        \
    return mix(left, left + b, all(bvec2(left != 0, (left ^ b) < 0))); \
  }
SIGNED(int, uint, 31)
SIGNED(int64_t, uint64_t, 63)

double wide(const uint64_t x) {
  return fma(double(unpackUint2x32(x).y), 4294967296.0lf, double(unpackUint2x32(x).x));
}

double wide(const int64_t x) {
  return fma(double(unpackInt2x32(x).y), 4294967296.0lf, double(unpackUint2x32(uint64_t(x)).x));
}

// The low bits fold into one sticky bit below the 53 a double holds, so the
// double's rounding to a single rounds once.
float narrow(const uint64_t x) {
  uint low = uint(x), high = uint(x >> 32);
  uint stuck = (low | (low & 0x7ffu) + 0x7ffu) & ~0x7ffu;
  return float(wide(packUint2x32(uvec2(mix(low, stuck, high >> 21 != 0u), high))));
}

float narrow(const int64_t x) {
  uint64_t sign = uint64_t(x >> 63);
  return uintBitsToFloat(floatBitsToUint(narrow(turned(uint64_t(x), sign))) ^ uint(sign) & SIGN);
}

uint64_t whole(const double x) {
  uint high = uint(x * (1.0lf / 4294967296.0lf));
  return packUint2x32(uvec2(uint(fma(double(high), -4294967296.0lf, x)), high));
}

int64_t signed_whole(const double x) {
  return int64_t(turned(whole(abs(x)), uint64_t(int64_t(int(high(x)) >> 31))));
}

// An exponent past a dword takes any float past its range, as the dword's own
// end does.
float scaled(const float x, const int64_t e) {
  return ldexp(x, int(held(e, -0x80000000l, 0x7fffffffl)));
}

// The angle of (x, y). The reciprocal of the largest floats is below the least
// normal one, so a size above one is quartered first, and the quotient after.
// The polynomial is atan(t) over t for t in [0, 1], in t squared: the fit of
// least relative error, 4.4e-6. The whole stays within 76 units in the last
// place.
float atan2(const float y, const float x) {
  float tall = abs(y), size = abs(x), most = max(tall, size);
  float scale = mix(1.0, 0.25, most > 1.0);
  float t = min(tall, size) * (1.0 / (most * scale)) * scale;
  float s = t * t;
  float p = uintBitsToFloat(0xbc5cdd25u);
  p = p * s + uintBitsToFloat(0x3d6b6d4eu);
  p = p * s + uintBitsToFloat(0xbdf84c2eu);
  p = p * s + uintBitsToFloat(0x3e4854c8u);
  p = p * s + uintBitsToFloat(0xbeaa7e45u);
  p = p * s + uintBitsToFloat(0x3f7fffb7u);
  float angle = t * p;
  angle = mix(angle, 1.57079632679 - angle, tall > size);
  angle = mix(angle, 3.14159265359 - angle, x < 0.0);
  return mix(angle, -angle, y < 0.0);
}

float atan1(const float x) {
  return atan2(x, 1.0);
}

// Vulkan defines the precision of these two by atan2.
float asin1(const float x) {
  return atan2(x, sqrt(fma(-x, x, 1.0)));
}

float acos1(const float x) {
  return atan2(sqrt(fma(-x, x, 1.0)), x);
}

float radians1(const float x) {
  return x * 0.01745329251994;
}

float degrees1(const float x) {
  return x * 57.2957795130823;
}

float tan1(const float x) {
  return sin(x) * (1.0 / cos(x));
}

float natural(const float x) {
  return exp2(x * 1.44269504089);
}

float ln(const float x) {
  return log2(x) * 0.69314718056;
}

float sinh1(const float x) {
  return (natural(x) - natural(-x)) * 0.5;
}

float cosh1(const float x) {
  return (natural(x) + natural(-x)) * 0.5;
}

// Past ten either way the quotient is one to the last bit, and the powers
// would overflow, so x stops there.
float tanh1(const float x) {
  float at = min(max(x, -10.0), 10.0), up = natural(at), down = natural(-at);
  return (up - down) * (1.0 / (up + down));
}

float asinh1(const float x) {
  float up = ln(abs(x) + sqrt(x * x + 1.0));
  return mix(up, -up, x < 0.0);
}

float acosh1(const float x) {
  return ln(x + sqrt(x * x - 1.0));
}

float atanh1(const float x) {
  return ln((1.0 + x) * (1.0 / (1.0 - x))) * 0.5;
}

void main() {}
