"""Natural language calculator engine for KITE.

Supports:
- Shorthand numbers: 10k, 2.5m, 1b, currency symbols ($, €, £, ¥)
- Natural phrasing: square root of X, X power Y, plus, minus, times, divided by
- Percentages & money: X% of Y, X% off Y, X% tip on Y, X% increase/decrease, split math
- Relative percentages: X as % of Y, X is what % of Y
- Representations: X as fraction, X as mixed, X as improper, X to base B, X in hex/bin/oct
- Extended functions: gcd, lcm, min, max, sum, cot, sec, csc, sinh, cosh, tanh, etc.
"""
from fractions import Fraction
import math
import re

from main.finance import FinanceEngine
from main.units import UnitsEngine
from main.datetime_calc import DateTimeEngine
from main.colors import ColorsEngine

# Lazy-loaded sympy reference
_s = None

def _get_sympy():
    global _s
    if _s is None:
        import sympy as _s
    return _s

# Engine instances for Chain of Responsibility
_FINANCE_ENGINE = FinanceEngine()
_UNITS_ENGINE = UnitsEngine()
_DATETIME_ENGINE = DateTimeEngine()
_COLORS_ENGINE = ColorsEngine()

# Extended math function names
EXTENDED_MATH_FUNCTIONS = (
    'gcd', 'lcm', 'min', 'max', 'sum',
    'cot', 'sec', 'csc', 'acot', 'asec', 'acsc',
    'sinh', 'cosh', 'tanh', 'coth', 'sech', 'csch',
    'asinh', 'acosh', 'atanh', 'acoth', 'asech', 'acsch',
    'cbrt'
)

CIRCULAR_TRIG_FUNCTIONS = ('sin', 'cos', 'tan', 'cot', 'sec', 'csc')
INVERSE_TRIG_FUNCTIONS = ('asin', 'acos', 'atan', 'acot', 'asec', 'acsc')
ALL_TRIG_FUNCTIONS = CIRCULAR_TRIG_FUNCTIONS + INVERSE_TRIG_FUNCTIONS

HYPERBOLIC_FUNCTIONS = (
    'sinh', 'cosh', 'tanh', 'coth', 'sech', 'csch',
    'asinh', 'acosh', 'atanh', 'acoth', 'asech', 'acsch'
)

# Currency symbols and abbreviations
CURRENCY_SYMBOLS = {'$', '€', '£', '¥', '₹', '₽', '₩', '₪', '₫', 'CHF', 'USD', 'EUR', 'GBP', 'JPY', 'CAD', 'AUD'}
CURRENCY_PREFIX_RE = re.compile(r'^(?P<curr>\$|€|£|¥|₹|₽|₩|₪|₫|USD|EUR|GBP|JPY|CAD|AUD)\s*(?P<num>.*)$', re.I)
CURRENCY_SUFFIX_RE = re.compile(r'^(?P<num>.*?)\s*(?P<curr>\$|€|£|¥|₹|₽|₩|₪|₫|USD|EUR|GBP|JPY|CAD|AUD)$', re.I)

# Unicode fraction map
UNICODE_FRACTIONS = {
    (1, 2): '½', (1, 3): '⅓', (2, 3): '⅔', (1, 4): '¼', (3, 4): '¾',
    (1, 5): '⅕', (2, 5): '⅖', (3, 5): '⅗', (4, 5): '⅘', (1, 6): '⅙',
    (5, 6): '⅚', (1, 7): '⅐', (1, 8): '⅛', (3, 8): '⅜', (5, 8): '⅝',
    (7, 8): '⅞', (1, 9): '⅑', (1, 10): '⅒'
}


def math_gcd(*args):
    s = _get_sympy()
    if not args:
        return s.Integer(0)
    res = args[0]
    for a in args[1:]:
        res = s.gcd(res, a)
    return res


def math_lcm(*args):
    s = _get_sympy()
    if not args:
        return s.Integer(0)
    res = args[0]
    for a in args[1:]:
        res = s.lcm(res, a)
    return res


def math_sum(*args):
    if not args:
        s = _get_sympy()
        return s.Integer(0)
    res = args[0]
    for a in args[1:]:
        res = res + a
    return res


def math_min(*args):
    s = _get_sympy()
    return s.Min(*args) if len(args) > 1 else args[0]


def math_max(*args):
    s = _get_sympy()
    return s.Max(*args) if len(args) > 1 else args[0]


def get_extended_functions():
    """Return dict of extended mathematical functions compatible with SymPy values."""
    s = _get_sympy()
    ext = {
        'gcd': math_gcd,
        'lcm': math_lcm,
        'min': math_min,
        'max': math_max,
        'sum': math_sum,
        'cbrt': s.cbrt,
        'cot': s.cot,
        'sec': s.sec,
        'csc': s.csc,
        'acot': s.acot,
        'asec': s.asec,
        'acsc': s.acsc,
        'sinh': s.sinh,
        'cosh': s.cosh,
        'tanh': s.tanh,
        'coth': s.coth,
        'sech': s.sech,
        'csch': s.csch,
        'asinh': s.asinh,
        'acosh': s.acosh,
        'atanh': s.atanh,
        'acoth': s.acoth,
        'asech': s.asech,
        'acsch': s.acsch,
    }
    return ext


def parse_shorthand_number(text: str):
    """Normalize shorthand notation like 10k, 2.5m, 1b into plain numeric strings."""
    def _repl(match):
        num_str = match.group(1)
        suffix = match.group(2).lower()
        val = float(num_str) if '.' in num_str else int(num_str)
        mult = {'k': 1_000, 'm': 1_000_000, 'b': 1_000_000_000, 't': 1_000_000_000_000}[suffix]
        total = val * mult
        return str(int(total)) if isinstance(total, int) or total.is_integer() else str(total)

    return re.sub(r'(?<![a-zA-Z_])(\d+(?:\.\d+)?)\s*([kmbtKMBT])\b', _repl, text)


def extract_currency(text: str):
    """Detect and strip leading or trailing currency symbols/codes."""
    text = text.strip()
    m_pref = CURRENCY_PREFIX_RE.match(text)
    if m_pref:
        return m_pref.group('curr'), m_pref.group('num').strip()
    m_suff = CURRENCY_SUFFIX_RE.match(text)
    if m_suff:
        return m_suff.group('curr'), m_suff.group('num').strip()
    return '', text


def format_currency(curr: str, amount_str: str) -> str:
    """Format an amount string with currency if currency is present."""
    if not curr:
        return amount_str
    if len(curr) == 1:
        return f"{curr}{amount_str}"
    return f"{curr} {amount_str}"


def format_number(val: float | int) -> str:
    """Format integer or float cleanly."""
    if isinstance(val, int) or (isinstance(val, float) and val.is_integer()):
        return str(int(val))
    # Round to at most 6 decimal places to avoid floating point noise
    res = f"{val:.6f}".rstrip('0').rstrip('.')
    return res


def int_to_base(n: int, base: int) -> str:
    """Convert an integer to a given base (2 to 36)."""
    if n < 0:
        return '-' + int_to_base(-n, base)
    if n == 0:
        return '0'
    digits = "0123456789abcdefghijklmnopqrstuvwxyz"
    res = []
    while n > 0:
        res.append(digits[n % base])
        n //= base
    return ''.join(reversed(res))


def try_evaluate_numeric(expr: str, core_calculate_fn) -> float | int | None:
    """Evaluate a numeric expression safely using core calculate or sympy."""
    norm = preprocess_natural_math(expr)
    try:
        exact, _ = core_calculate_fn(norm)
        if '/' in exact:
            num, denom = exact.split('/', 1)
            return float(num) / float(denom)
        return int(exact) if exact.isdigit() or (exact.startswith('-') and exact[1:].isdigit()) else float(exact)
    except Exception:
        pass
    try:
        val = _get_sympy().sympify(norm)
        if val.is_number:
            f = float(val)
            return int(f) if f.is_integer() else f
    except Exception:
        pass
    return None


def preprocess_natural_math(query: str) -> str:
    """Preprocess natural math words into standard mathematical operators."""
    q = query.strip()

    # Powers & roots
    q = re.sub(r'\b(?:square\s+root\s+of|sqrt\s+of|square\s+root)\s+([a-zA-Z0-9_.\(\)]+)', r'sqrt(\1)', q, flags=re.I)
    q = re.sub(r'\b(?:cube\s+root\s+of|cbrt\s+of|cube\s+root)\s+([a-zA-Z0-9_.\(\)]+)', r'cbrt(\1)', q, flags=re.I)
    q = re.sub(r'\bto\s+the\s+power\s+of\b', '**', q, flags=re.I)
    q = re.sub(r'\bto\s+the\s+power\b', '**', q, flags=re.I)
    q = re.sub(r'\bpower\s+of\b', '**', q, flags=re.I)
    q = re.sub(r'(?<=[0-9a-zA-Z_\)])\s+power\s+(?=[0-9a-zA-Z_\(])', '**', q, flags=re.I)

    # Word operators
    q = re.sub(r'\bplus\b', '+', q, flags=re.I)
    q = re.sub(r'\bminus\b', '-', q, flags=re.I)
    q = re.sub(r'\b(?:multiplied\s+by|times)\b', '*', q, flags=re.I)
    q = re.sub(r'\b(?:divided\s+by|over)\b', '/', q, flags=re.I)
    q = re.sub(r'\b(?:modulo|mod)\b', '%', q, flags=re.I)

    # Shorthand numbers (e.g. 10k, 2.5m)
    q = parse_shorthand_number(q)

    # Currency stripping in arithmetic expressions like $50 + $30
    q = re.sub(r'[\$€£¥₹₽₩₪₫]', '', q)

    return q


def evaluate_natural_query(query: str, core_calculate_fn):
    """Evaluate natural language query. Return (exact, approx) or None if not handled."""
    raw = query.strip()
    clean = raw.removeprefix('=').strip()

    def eval_num(expr_str: str):
        return try_evaluate_numeric(expr_str, core_calculate_fn)

    # 1. Colors Engine (formats, conversions, opacity, adjustments, mixing, contrast)
    if _COLORS_ENGINE.can_handle(clean):
        c_res = _COLORS_ENGINE.handle(clean, eval_num)
        if c_res is not None:
            return c_res

    # 2. Date & Time Engine (world clocks, timezone diffs, relative dates, durations)
    if _DATETIME_ENGINE.can_handle(clean):
        dt_res = _DATETIME_ENGINE.handle(clean, eval_num)
        if dt_res is not None:
            return dt_res

    # 3. Finance Engine (compound interest, VAT in)
    if _FINANCE_ENGINE.can_handle(clean):
        f_res = _FINANCE_ENGINE.handle(clean, eval_num)
        if f_res is not None:
            return f_res

    # 4. Units Engine (physical conversions, data transfers, pace, CSS px/rem, notes)
    if _UNITS_ENGINE.can_handle(clean):
        u_res = _UNITS_ENGINE.handle(clean, eval_num)
        if u_res is not None:
            return u_res

    # 1. Base Conversions (e.g. 255 to base 7, 255 in hex, 42 to binary, etc.)
    base_match = re.fullmatch(r'^(.*?)\s+(?:to|in)\s+base\s+(\d+)$', clean, re.I)
    if base_match:
        expr_str, base_str = base_match.group(1), base_match.group(2)
        base = int(base_str)
        if 2 <= base <= 36:
            val = try_evaluate_numeric(expr_str, core_calculate_fn)
            if val is not None and (isinstance(val, int) or val.is_integer()):
                conv = int_to_base(int(val), base)
                return conv, f"base {base}"

    bin_match = re.fullmatch(r'^(?:(?:convert\s+)?(.*?)\s+(?:to|in)\s+(?:binary|bin)|bin(?:ary)?\s*\(\s*(.*?)\s*\))$', clean, re.I)
    if bin_match:
        expr_str = bin_match.group(1) or bin_match.group(2)
        val = try_evaluate_numeric(expr_str, core_calculate_fn)
        if val is not None and (isinstance(val, int) or val.is_integer()):
            return bin(int(val)), f"base 2 ({int(val)})"

    hex_match = re.fullmatch(r'^(?:(?:convert\s+)?(.*?)\s+(?:to|in)\s+hex(?:adecimal)?|hex\s*\(\s*(.*?)\s*\))$', clean, re.I)
    if hex_match:
        expr_str = hex_match.group(1) or hex_match.group(2)
        val = try_evaluate_numeric(expr_str, core_calculate_fn)
        if val is not None and (isinstance(val, int) or val.is_integer()):
            return hex(int(val)), f"base 16 ({int(val)})"

    oct_match = re.fullmatch(r'^(?:(?:convert\s+)?(.*?)\s+(?:to|in)\s+oct(?:al)?|oct\s*\(\s*(.*?)\s*\))$', clean, re.I)
    if oct_match:
        expr_str = oct_match.group(1) or oct_match.group(2)
        val = try_evaluate_numeric(expr_str, core_calculate_fn)
        if val is not None and (isinstance(val, int) or val.is_integer()):
            return oct(int(val)), f"base 8 ({int(val)})"

    # 2. Fraction conversions (e.g. 1.75 as fraction, 7/4 as mixed, 1.75 as improper)
    frac_match = re.fullmatch(r'^(.*?)\s+as\s+(?:(?:a\s+)?(mixed|improper)\s+)?fraction$', clean, re.I)
    if not frac_match:
        frac_match = re.fullmatch(r'^(.*?)\s+as\s+(mixed|improper)$', clean, re.I)
    if frac_match:
        expr_str, mode = frac_match.group(1), (frac_match.group(2) or '').lower()
        val = try_evaluate_numeric(expr_str, core_calculate_fn)
        if val is not None:
            frac = Fraction(str(val)).limit_denominator(100000)
            num, denom = frac.numerator, frac.denominator
            if denom == 1:
                return str(num), ""
            improper_str = f"{num}/{denom}"
            whole = abs(num) // denom
            rem = abs(num) % denom
            sign = '-' if num < 0 else ''
            if rem == 0:
                mixed_str = f"{sign}{whole}"
            elif whole == 0:
                u = UNICODE_FRACTIONS.get((rem, denom), f"{rem}/{denom}")
                mixed_str = f"{sign}{u}"
            else:
                u = UNICODE_FRACTIONS.get((rem, denom), f"{rem}/{denom}")
                mixed_str = f"{sign}{whole} {u}"

            if mode == 'mixed':
                return mixed_str, improper_str
            elif mode == 'improper':
                return improper_str, mixed_str
            else:
                if rem != 0 and (rem, denom) in UNICODE_FRACTIONS:
                    return mixed_str, improper_str
                return improper_str, (mixed_str if whole > 0 and rem > 0 else "")

    # 3. Relative percentages: "X as % of Y", "X as a percent of Y", "X is what % of Y", "what % of Y is X"
    rel_match = re.fullmatch(r'^(.*?)\s+(?:as\s+(?:a\s+)?%|as\s+(?:a\s+)?percent)\s+of\s+(.*)$', clean, re.I)
    if not rel_match:
        rel_match = re.fullmatch(r'^(.*?)\s+is\s+what\s+(?:%|percent)\s+of\s+(.*)$', clean, re.I)
    if not rel_match:
        what_match = re.fullmatch(r'^what\s+(?:%|percent)\s+of\s+(.*?)\s+is\s+(.*)$', clean, re.I)
        if what_match:
            x_str, y_str = what_match.group(2), what_match.group(1)
        else:
            x_str, y_str = None, None
    else:
        x_str, y_str = rel_match.group(1), rel_match.group(2)

    if x_str is not None and y_str is not None:
        curr_x, x_clean = extract_currency(x_str)
        curr_y, y_clean = extract_currency(y_str)
        vx = try_evaluate_numeric(x_clean, core_calculate_fn)
        vy = try_evaluate_numeric(y_clean, core_calculate_fn)
        if vx is not None and vy is not None and vy != 0:
            pct = (vx / vy) * 100
            pct_str = format_number(pct) + '%'
            return pct_str, f"({format_number(vx)} / {format_number(vy)})"

    # Check for split suffix (e.g. "... split 3", "... split between 4", "... between 3")
    split_count = 1
    split_match = re.search(r'\s+(?:split\s+(?:between\s+|by\s+)?|between\s+)(\d+)\s*$', clean, re.I)
    if split_match:
        split_count = int(split_match.group(1))
        if split_count > 0:
            clean = clean[:split_match.start()].strip()

    # 4. Percentages & Discounts & Tips & Increases & Decreases
    # 4a. "X% tip on Y" or "X tip on Y"
    tip_match = re.fullmatch(r'^(?:(\d+(?:\.\d+)?)\s*(?:%|\s*percent)?\s+tip\s+on\s+(.*)|tip\s+(\d+(?:\.\d+)?)\s*%\s+on\s+(.*))$', clean, re.I)
    if tip_match:
        pct_val = float(tip_match.group(1) or tip_match.group(3))
        base_expr = tip_match.group(2) or tip_match.group(4)
        curr, base_clean = extract_currency(base_expr)
        val = try_evaluate_numeric(base_clean, core_calculate_fn)
        if val is not None:
            tip_amount = val * (pct_val / 100.0)
            total = val + tip_amount
            if split_count > 1:
                each = total / split_count
                exact = f"{format_currency(curr, format_number(each))} each"
                approx = f"total: {format_currency(curr, format_number(total))} (tip: {format_currency(curr, format_number(tip_amount))})"
                return exact, approx
            else:
                exact = format_currency(curr, format_number(total))
                approx = f"tip: {format_currency(curr, format_number(tip_amount))} · total: {format_currency(curr, format_number(total))}"
                return exact, approx

    # 4b. "X% off Y" or "X% discount on Y"
    off_match = re.fullmatch(r'^(\d+(?:\.\d+)?)\s*(?:%|\s*percent)?\s+(?:off|discount\s+on)\s+(.*)$', clean, re.I)
    if off_match:
        pct_val = float(off_match.group(1))
        base_expr = off_match.group(2)
        curr, base_clean = extract_currency(base_expr)
        val = try_evaluate_numeric(base_clean, core_calculate_fn)
        if val is not None:
            discount = val * (pct_val / 100.0)
            final_val = val - discount
            if split_count > 1:
                each = final_val / split_count
                exact = f"{format_currency(curr, format_number(each))} each"
                approx = f"total: {format_currency(curr, format_number(final_val))} (saved {format_currency(curr, format_number(discount))})"
                return exact, approx
            else:
                exact = format_currency(curr, format_number(final_val))
                approx = f"{format_currency(curr, format_number(val))} - {format_currency(curr, format_number(discount))}"
                return exact, approx

    # 4c. "X% increase on/from/of Y" or "X% decrease on/from/of Y"
    inc_match = re.fullmatch(r'^(\d+(?:\.\d+)?)\s*(?:%|\s*percent)?\s+(increase|decrease)\s+(?:on|from|of)\s+(.*)$', clean, re.I)
    if inc_match:
        pct_val = float(inc_match.group(1))
        direction = inc_match.group(2).lower()
        base_expr = inc_match.group(3)
        curr, base_clean = extract_currency(base_expr)
        val = try_evaluate_numeric(base_clean, core_calculate_fn)
        if val is not None:
            diff = val * (pct_val / 100.0)
            final_val = (val + diff) if direction == 'increase' else (val - diff)
            op = '+' if direction == 'increase' else '-'
            if split_count > 1:
                each = final_val / split_count
                exact = f"{format_currency(curr, format_number(each))} each"
                approx = f"total: {format_currency(curr, format_number(final_val))}"
                return exact, approx
            else:
                exact = format_currency(curr, format_number(final_val))
                approx = f"{format_currency(curr, format_number(val))} {op} {format_currency(curr, format_number(diff))}"
                return exact, approx

    # 4d. "X% tax on Y" or "X% vat on/in Y"
    tax_match = re.fullmatch(r'^(\d+(?:\.\d+)?)\s*(?:%|\s*percent)?\s+(?:tax|vat)\s+(?:on|in)\s+(.*)$', clean, re.I)
    if tax_match:
        pct_val = float(tax_match.group(1))
        base_expr = tax_match.group(2)
        curr, base_clean = extract_currency(base_expr)
        val = try_evaluate_numeric(base_clean, core_calculate_fn)
        if val is not None:
            tax = val * (pct_val / 100.0)
            total = val + tax
            if split_count > 1:
                each = total / split_count
                exact = f"{format_currency(curr, format_number(each))} each"
                approx = f"total: {format_currency(curr, format_number(total))} (tax: {format_currency(curr, format_number(tax))})"
                return exact, approx
            else:
                exact = format_currency(curr, format_number(total))
                approx = f"tax: {format_currency(curr, format_number(tax))} · total: {format_currency(curr, format_number(total))}"
                return exact, approx

    # 4e. Simple split without discount/tip (e.g. "$100 split 4", "10k split 2")
    if split_count > 1:
        curr, base_clean = extract_currency(clean)
        val = try_evaluate_numeric(base_clean, core_calculate_fn)
        if val is not None:
            each = val / split_count
            exact = f"{format_currency(curr, format_number(each))} each"
            approx = f"total: {format_currency(curr, format_number(val))}"
            return exact, approx

    # 5. Rounding phrases: "round X to N places", "round X to nearest Y"
    round_match = re.fullmatch(r'^round\s+(.*?)\s+to\s+(\d+)\s+places?$', clean, re.I)
    if round_match:
        expr_str, places_str = round_match.group(1), round_match.group(2)
        val = try_evaluate_numeric(expr_str, core_calculate_fn)
        if val is not None:
            places = int(places_str)
            r = round(val, places)
            return format_number(r), f"rounded to {places} places"

    round_near_match = re.fullmatch(r'^round\s+(.*?)\s+to\s+nearest\s+(.*?)$', clean, re.I)
    if round_near_match:
        expr_str, near_str = round_near_match.group(1), round_near_match.group(2)
        val = try_evaluate_numeric(expr_str, core_calculate_fn)
        step = try_evaluate_numeric(near_str, core_calculate_fn)
        if val is not None and step is not None and step != 0:
            r = round(val / step) * step
            return format_number(r), f"nearest {format_number(step)}"

    # 6. Check if natural math preprocessor can transform words/shorthand
    preprocessed = preprocess_natural_math(clean)
    if preprocessed != clean:
        curr, _ = extract_currency(clean)
        res = core_calculate_fn(preprocessed)
        if curr and res:
            exact, approx = res
            return format_currency(curr, exact), approx
        return res

    return None
