"""Financial and compound interest calculation engine for KITE (SOLID: Single Responsibility)."""
from dataclasses import dataclass
import re
from typing import Optional, Tuple, Callable


@dataclass(frozen=True)
class CompoundInterestParams:
    principal: float
    rate_pct: float
    time_years: float
    compounding_frequency: int  # times per year
    currency: str = ''


COMPOUNDING_FREQUENCIES = {
    'annually': 1,
    'annual': 1,
    'yearly': 1,
    'semi-annually': 2,
    'semiannually': 2,
    'half-yearly': 2,
    'quarterly': 4,
    'monthly': 12,
    'weekly': 52,
    'daily': 365,
}

CURRENCY_PREFIX_RE = re.compile(r'^(?P<curr>\$|€|£|¥|₹|₽|₩|₪|₫|USD|EUR|GBP|JPY|CAD|AUD)\s*(?P<num>.*)$', re.I)
CURRENCY_SUFFIX_RE = re.compile(r'^(?P<num>.*?)\s*(?P<curr>\$|€|£|¥|₹|₽|₩|₪|₫|USD|EUR|GBP|JPY|CAD|AUD)$', re.I)


def extract_currency(text: str) -> Tuple[str, str]:
    text = text.strip()
    m_pref = CURRENCY_PREFIX_RE.match(text)
    if m_pref:
        return m_pref.group('curr'), m_pref.group('num').strip()
    m_suff = CURRENCY_SUFFIX_RE.match(text)
    if m_suff:
        return m_suff.group('curr'), m_suff.group('num').strip()
    return '', text


def format_currency(curr: str, num_str: str) -> str:
    if not curr:
        return num_str
    if curr in ('$', '€', '£', '¥', '₹', '₽', '₩', '₪', '₫'):
        return f"{curr}{num_str}"
    return f"{curr} {num_str}"


def format_money(val: float) -> str:
    return f"{val:,.2f}"


class FinanceEngine:
    """Strategy class responsible solely for financial mathematics (Compound Interest, VAT/Tax)."""

    # e.g., "$1000 at 5% for 10 years compounded annually"
    COMPOUND_RE = re.compile(
        r'^(?P<principal>[^\s]+)\s+at\s+(?P<rate>\d+(?:\.\d+)?)\s*(?:%|\s*percent)?\s+for\s+'
        r'(?P<time>\d+(?:\.\d+)?)\s*(?P<unit>years?|months?|days?|y|m|d)'
        r'(?:\s+compounded\s+(?P<freq>annually|annual|yearly|semi-annually|semiannually|half-yearly|quarterly|monthly|weekly|daily))?$',
        re.I
    )

    # e.g., "20% vat in 120", "20% tax in $150"
    VAT_IN_RE = re.compile(
        r'^(?P<pct>\d+(?:\.\d+)?)\s*(?:%|\s*percent)?\s+(?P<tax_type>vat|tax)\s+in\s+(?P<base>.*)$',
        re.I
    )

    def can_handle(self, clean_query: str) -> bool:
        return bool(
            self.COMPOUND_RE.match(clean_query) or
            self.VAT_IN_RE.match(clean_query)
        )

    def calculate_compound_interest(
        self,
        principal_str: str,
        rate_str: str,
        time_str: str,
        time_unit: str,
        freq_str: Optional[str],
        eval_numeric_fn: Callable[[str], Optional[float]]
    ) -> Optional[Tuple[str, str]]:
        curr, p_clean = extract_currency(principal_str)
        p = eval_numeric_fn(p_clean)
        rate = eval_numeric_fn(rate_str)
        t = eval_numeric_fn(time_str)
        if p is None or rate is None or t is None or p < 0 or rate < 0 or t < 0:
            return None

        # Convert time to years
        time_unit = time_unit.lower()
        if time_unit.startswith('month'):
            years = t / 12.0
        elif time_unit.startswith('day'):
            years = t / 365.0
        else:
            years = t

        freq_key = (freq_str or 'annually').lower()
        n = COMPOUNDING_FREQUENCIES.get(freq_key, 1)

        # Compound formula: A = P * (1 + r / (100 * n)) ** (n * t)
        r = rate / 100.0
        amount = p * ((1.0 + (r / n)) ** (n * years))
        interest = amount - p

        exact = format_currency(curr, format_money(amount))
        subtitle = (
            f"principal: {format_currency(curr, format_money(p))} · "
            f"interest: {format_currency(curr, format_money(interest))} "
            f"({rate:g}% over {t:g} {time_unit})"
        )
        return exact, subtitle

    def calculate_vat_in(
        self,
        pct_str: str,
        tax_type: str,
        base_expr: str,
        eval_numeric_fn: Callable[[str], Optional[float]]
    ) -> Optional[Tuple[str, str]]:
        curr, base_clean = extract_currency(base_expr)
        pct = eval_numeric_fn(pct_str)
        gross = eval_numeric_fn(base_clean)
        if pct is None or gross is None or pct < 0:
            return None

        # If gross = 120 and VAT = 20%, net = 120 / 1.20 = 100, tax = 20.
        r = pct / 100.0
        net = gross / (1.0 + r)
        tax = gross - net

        exact = format_currency(curr, format_money(tax))
        subtitle = (
            f"net: {format_currency(curr, format_money(net))} · "
            f"{tax_type.upper()}: {format_currency(curr, format_money(tax))} "
            f"(gross: {format_currency(curr, format_money(gross))})"
        )
        return exact, subtitle

    def handle(
        self,
        clean_query: str,
        eval_numeric_fn: Callable[[str], Optional[float]]
    ) -> Optional[Tuple[str, str]]:
        # 1. Compound interest
        m_compound = self.COMPOUND_RE.match(clean_query)
        if m_compound:
            return self.calculate_compound_interest(
                principal_str=m_compound.group('principal'),
                rate_str=m_compound.group('rate'),
                time_str=m_compound.group('time'),
                time_unit=m_compound.group('unit'),
                freq_str=m_compound.group('freq'),
                eval_numeric_fn=eval_numeric_fn
            )

        # 2. VAT in / tax in
        m_vat = self.VAT_IN_RE.match(clean_query)
        if m_vat:
            return self.calculate_vat_in(
                pct_str=m_vat.group('pct'),
                tax_type=m_vat.group('tax_type'),
                base_expr=m_vat.group('base'),
                eval_numeric_fn=eval_numeric_fn
            )

        return None
