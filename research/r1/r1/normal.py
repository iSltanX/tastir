"""The standard normal CDF, written so the experiment app (JavaScript) computes the same numbers.

Algorithm: Hart (1968) as given by G. West, "Better approximations to cumulative normal functions",
Wilmott Magazine (2005), figure 2: a rational approximation for |x| < 7.07 and a continued fraction
beyond, accurate to 2.3e-16 absolute (and 1e-8 relative in the far lower tail) against
scipy.special.ndtr. Every operation here is one the JavaScript
port performs in the same order (`app/questplus.js`), so the two differ only where `exp` differs
in its last bit (tests/test_questplus.py).
"""
import math

_SQRT_2PI = 2.506628274631


def cdf(x: float) -> float:
    """Phi(x), the standard normal cumulative distribution function."""
    ax = abs(x)
    if ax > 37.0:
        c = 0.0
    else:
        e = math.exp(-ax * ax / 2.0)
        if ax < 7.07106781186547:
            n = 3.52624965998911e-02 * ax + 0.700383064443688
            n = n * ax + 6.37396220353165
            n = n * ax + 33.912866078383
            n = n * ax + 112.079291497871
            n = n * ax + 221.213596169931
            n = n * ax + 220.206867912376
            d = 8.83883476483184e-02 * ax + 1.75566716318264
            d = d * ax + 16.064177579207
            d = d * ax + 86.7807322029461
            d = d * ax + 296.564248779674
            d = d * ax + 637.333633378831
            d = d * ax + 793.826512519948
            d = d * ax + 440.413735824752
            c = e * n / d
        else:
            f = ax + 0.65
            f = ax + 4.0 / f
            f = ax + 3.0 / f
            f = ax + 2.0 / f
            f = ax + 1.0 / f
            c = e / f / _SQRT_2PI
    return 1.0 - c if x > 0 else c
