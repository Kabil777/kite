"""Unit conversion and physical dimension engine for KITE (SOLID: Single Responsibility & Open/Closed)."""
from dataclasses import dataclass
import math
import re
from typing import Optional, Tuple, Dict, Any, Callable


def format_unit_val(val: float) -> str:
    """Format floating point unit values cleanly."""
    if abs(val - round(val)) < 1e-9:
        return f"{int(round(val)):,}"
    if 0.0001 <= abs(val) < 100000:
        s = f"{val:.6f}".rstrip('0').rstrip('.')
        # If still long, limit to 4 decimal places
        if '.' in s and len(s.split('.')[1]) > 4:
            s = f"{val:.4f}".rstrip('0').rstrip('.')
        return s
    return f"{val:.4e}"


def format_duration_seconds(seconds: float) -> str:
    """Format seconds into human readable duration: e.g. 22 hours 13 min 20 s."""
    sec = int(round(seconds))
    days, sec = divmod(sec, 86400)
    hours, sec = divmod(sec, 3600)
    mins, sec = divmod(sec, 60)

    parts = []
    if days > 0:
        parts.append(f"{days} {'day' if days == 1 else 'days'}")
    if hours > 0:
        parts.append(f"{hours} {'hour' if hours == 1 else 'hours'}")
    if mins > 0:
        parts.append(f"{mins} min")
    if sec > 0 or not parts:
        parts.append(f"{sec} s")
    return " ".join(parts)


# --- 1. Linear Unit Systems (Base conversion ratio to standard SI unit) ---

LENGTH_UNITS = {
    # base: meter (m)
    'm': 1.0, 'meter': 1.0, 'meters': 1.0, 'metre': 1.0, 'metres': 1.0,
    'km': 1000.0, 'kilometer': 1000.0, 'kilometers': 1000.0, 'kilometre': 1000.0,
    'cm': 0.01, 'centimeter': 0.01, 'centimeters': 0.01,
    'mm': 0.001, 'millimeter': 0.001, 'millimeters': 0.001,
    'um': 1e-6, 'micrometer': 1e-6, 'micron': 1e-6,
    'nm': 1e-9, 'nanometer': 1e-9,
    'in': 0.0254, 'inch': 0.0254, 'inches': 0.0254, '"': 0.0254,
    'ft': 0.3048, 'foot': 0.3048, 'feet': 0.3048, "'": 0.3048,
    'yd': 0.9144, 'yard': 0.9144, 'yards': 0.9144,
    'mi': 1609.344, 'mile': 1609.344, 'miles': 1609.344,
    'nmi': 1852.0, 'nautical mile': 1852.0, 'nautical miles': 1852.0,
    'chain': 20.1168, 'chains': 20.1168,  # 1 chain = 66 ft = 22 yards = 20.1168 m
    'rod': 5.0292, 'rods': 5.0292,
    'furlong': 201.168, 'furlongs': 201.168,
    'lightyear': 9.4607304725808e15, 'lightyears': 9.4607304725808e15, 'ly': 9.4607304725808e15,
    'au': 149597870700.0, 'astronomical unit': 149597870700.0,
}

MASS_UNITS = {
    # base: kilogram (kg)
    'kg': 1.0, 'kilogram': 1.0, 'kilograms': 1.0,
    'g': 0.001, 'gram': 0.001, 'grams': 0.001,
    'mg': 1e-6, 'milligram': 1e-6, 'milligrams': 1e-6,
    'ug': 1e-9, 'microgram': 1e-9,
    't': 1000.0, 'tonne': 1000.0, 'tonnes': 1000.0, 'metric ton': 1000.0,
    'lb': 0.45359237, 'lbs': 0.45359237, 'pound': 0.45359237, 'pounds': 0.45359237,
    'oz': 0.028349523125, 'ounce': 0.028349523125, 'ounces': 0.028349523125,
    'stone': 6.35029318, 'stones': 6.35029318, 'st': 6.35029318,  # 1 stone = 14 lbs
    'ton': 907.18474, 'tons': 907.18474, 'short ton': 907.18474,
}

VOLUME_UNITS = {
    # base: liter (l)
    'l': 1.0, 'liter': 1.0, 'liters': 1.0, 'litre': 1.0, 'litres': 1.0,
    'ml': 0.001, 'milliliter': 0.001, 'milliliters': 0.001, 'millilitre': 0.001,
    'cl': 0.01, 'centiliter': 0.01, 'centiliters': 0.01,
    'dl': 0.1, 'deciliter': 0.1,
    'm3': 1000.0, 'cubic meter': 1000.0, 'cubic meters': 1000.0,
    'cm3': 0.001, 'cc': 0.001,
    'gal': 3.785411784, 'gallon': 3.785411784, 'gallons': 3.785411784,
    'qt': 0.946352946, 'quart': 0.946352946, 'quarts': 0.946352946,
    'pt': 0.473176473, 'pint': 0.473176473, 'pints': 0.473176473,
    'cup': 0.2365882365, 'cups': 0.2365882365,
    'us legal cup': 0.24, 'us legal cups': 0.24, 'legal cup': 0.24, 'legal cups': 0.24,
    'fl oz': 0.0295735295625, 'fluid ounce': 0.0295735295625, 'fluid ounces': 0.0295735295625,
    'tbsp': 0.01478676478125, 'tablespoon': 0.01478676478125,
    'tsp': 0.00492892159375, 'teaspoon': 0.00492892159375,
}

FLOW_RATE_UNITS = {
    # base: L/s
    'l/s': 1.0, 'lps': 1.0, 'liter/s': 1.0, 'liters/s': 1.0,
    'gpm': 0.0630901964, 'gal/min': 0.0630901964, 'gallons/min': 0.0630901964,
}

SPEED_UNITS = {
    # base: m/s
    'm/s': 1.0, 'mps': 1.0,
    'km/h': 1.0 / 3.6, 'kph': 1.0 / 3.6, 'kmh': 1.0 / 3.6,
    'mph': 0.44704, 'mi/h': 0.44704,
    'knot': 0.514444444, 'knots': 0.514444444, 'kt': 0.514444444,
    'fps': 0.3048, 'ft/s': 0.3048,
}

DATA_UNITS = {
    # base: bit (b)
    'bit': 1.0, 'bits': 1.0, 'b': 1.0, 'bps': 1.0,
    'nibble': 4.0, 'nibbles': 4.0,
    'byte': 8.0, 'bytes': 8.0, 'B': 8.0, 'Bps': 8.0, 'B/s': 8.0,
    'kb': 1e3, 'kilobit': 1e3, 'kbit': 1e3, 'kbps': 1e3, 'Kbps': 1e3,
    'kB': 1e3 * 8, 'kilobyte': 1e3 * 8, 'KB': 1e3 * 8, 'KB/s': 1e3 * 8,
    'mb': 1e6, 'megabit': 1e6, 'mbit': 1e6, 'Mbps': 1e6, 'mbps': 1e6,
    'MB': 1e6 * 8, 'megabyte': 1e6 * 8, 'MB/s': 1e6 * 8,
    'gb': 1e9, 'gigabit': 1e9, 'gbit': 1e9, 'Gbps': 1e9, 'gbps': 1e9,
    'GB': 1e9 * 8, 'gigabyte': 1e9 * 8, 'GB/s': 1e9 * 8,
    'tb': 1e12, 'terabit': 1e12, 'tbit': 1e12, 'Tbps': 1e12, 'tbps': 1e12,
    'TB': 1e12 * 8, 'terabyte': 1e12 * 8, 'TB/s': 1e12 * 8,
    'pb': 1e15, 'petabit': 1e15, 'pbit': 1e15, 'Pbps': 1e15, 'pbps': 1e15,
    'PB': 1e15 * 8, 'petabyte': 1e15 * 8, 'PB/s': 1e15 * 8,
    # Binary prefixes (kibi, mebi, gibi, tebi)
    'kib': 1024.0 * 8, 'kibibyte': 1024.0 * 8, 'KiB': 1024.0 * 8,
    'mib': 1048576.0 * 8, 'mebibyte': 1048576.0 * 8, 'MiB': 1048576.0 * 8,
    'gib': 1073741824.0 * 8, 'gibibyte': 1073741824.0 * 8, 'GiB': 1073741824.0 * 8,
    'tib': 1099511627776.0 * 8, 'tebibyte': 1099511627776.0 * 8, 'TiB': 1099511627776.0 * 8,
}

TIME_UNITS = {
    # base: second (s)
    's': 1.0, 'sec': 1.0, 'secs': 1.0, 'second': 1.0, 'seconds': 1.0,
    'min': 60.0, 'mins': 60.0, 'minute': 60.0, 'minutes': 60.0,
    'h': 3600.0, 'hr': 3600.0, 'hrs': 3600.0, 'hour': 3600.0, 'hours': 3600.0,
    'd': 86400.0, 'day': 86400.0, 'days': 86400.0,
    'week': 604800.0, 'weeks': 604800.0,
    'fortnight': 1209600.0, 'fortnights': 1209600.0,  # 14 days
    'month': 2592000.0, 'months': 2592000.0,  # 30 days
    'year': 31536000.0, 'years': 31536000.0,  # 365 days
}

CATEGORIES = [
    LENGTH_UNITS,
    MASS_UNITS,
    VOLUME_UNITS,
    FLOW_RATE_UNITS,
    SPEED_UNITS,
    DATA_UNITS,
    TIME_UNITS,
]


def convert_linear_unit(val: float, src_u: str, tgt_u: str) -> Optional[float]:
    """Convert value between linear dimensions within the same category."""
    src = src_u.lower()
    tgt = tgt_u.lower()

    for table in CATEGORIES:
        # Case insensitive match or exact match
        src_factor = table.get(src)
        tgt_factor = table.get(tgt)
        if src_factor is not None and tgt_factor is not None:
            base_val = val * src_factor
            return base_val / tgt_factor
    return None


# --- 2. Non-linear Conversions (Temperature, Pace, CSS, Sound/Note, Power) ---

def to_celsius(val: float, unit: str) -> Optional[float]:
    u = unit.lower()
    if u in ('c', 'celsius', '°c'):
        return val
    if u in ('f', 'fahrenheit', '°f'):
        return (val - 32.0) * (5.0 / 9.0)
    if u in ('k', 'kelvin'):
        return val - 273.15
    if u in ('rankine', 'r', '°r'):
        return (val - 491.67) * (5.0 / 9.0)
    return None


def from_celsius(c: float, unit: str) -> Optional[float]:
    u = unit.lower()
    if u in ('c', 'celsius', '°c'):
        return c
    if u in ('f', 'fahrenheit', '°f'):
        return (c * 9.0 / 5.0) + 32.0
    if u in ('k', 'kelvin'):
        return c + 273.15
    if u in ('rankine', 'r', '°r'):
        return (c + 273.15) * 1.8
    return None


def convert_temperature(val: float, src_u: str, tgt_u: str) -> Optional[float]:
    c = to_celsius(val, src_u)
    if c is not None:
        return from_celsius(c, tgt_u)
    return None


# Musical Notes: C4 to Hz, A4 = 440 Hz
NOTE_SEMITONES = {
    'c': 0, 'c#': 1, 'db': 1, 'd': 2, 'd#': 3, 'eb': 3,
    'e': 4, 'f': 5, 'f#': 6, 'gb': 6, 'g': 7, 'g#': 8,
    'ab': 8, 'a': 9, 'a#': 10, 'bb': 10, 'b': 11
}

NOTE_RE = re.compile(r'^([a-gA-G][#b]?)(-?\d+)$')


def note_to_hz(note_str: str) -> Optional[float]:
    m = NOTE_RE.match(note_str.strip())
    if not m:
        return None
    name = m.group(1).lower()
    octave = int(m.group(2))
    semitone = NOTE_SEMITONES.get(name)
    if semitone is None:
        return None
    # MIDI note number: C4 is 60, A4 is 69
    midi = (octave + 1) * 12 + semitone
    return 440.0 * (2.0 ** ((midi - 69) / 12.0))


# Power: dBm to Watts
def dbm_to_watts(dbm: float) -> float:
    return (10.0 ** (dbm / 10.0)) / 1000.0


def watts_to_dbm(w: float) -> Optional[float]:
    if w <= 0:
        return None
    return 10.0 * math.log10(w * 1000.0)


# Height format: 6'2" or 6′2″ to meters
HEIGHT_RE = re.compile(r"^(\d+)\s*(?:'|′|ft|feet)\s*(\d+(?:\.\d+)?)\s*(?:\"|″|in|inches)?$", re.I)


class UnitsEngine:
    """Strategy class for all physical unit, dimension, pace and data calculations."""

    CONV_PATTERN = re.compile(
        r'^(?P<expr>.+?)\s+(?:in|to|as)\s+(?P<target>[a-zA-Z°μΩ%/\'\"]+(?:\s+[a-zA-Z]+)*)$',
        re.I
    )

    TRANSFER_PATTERN = re.compile(
        r'^transfer\s+(?P<size>\d+(?:\.\d+)?\s*[a-zA-Z]+)\s+at\s+(?P<speed>\d+(?:\.\d+)?\s*[a-zA-Z/]+)$',
        re.I
    )

    PACE_PATTERN = re.compile(
        r'^(?P<mins>\d+):(?P<secs>\d{2})\s*(?:min/mile|mins/mile|min/mi)\s+(?:in|to)\s+(?P<tgt>mph|kph|km/h)$',
        re.I
    )

    def can_handle(self, clean_query: str) -> bool:
        if self.TRANSFER_PATTERN.match(clean_query):
            return True
        if self.PACE_PATTERN.match(clean_query):
            return True
        m = self.CONV_PATTERN.match(clean_query)
        if m:
            tgt = m.group('target').strip().lower()
            if tgt in ('fraction', 'mixed', 'improper', 'rgb', 'rgba', 'hsl', 'oklch', 'hex', 'cmyk'):
                return False
            return True
        return False

    def handle(
        self,
        clean_query: str,
        eval_numeric_fn: Callable[[str], Optional[float]]
    ) -> Optional[Tuple[str, str]]:
        # 1. Data Transfer Estimation: "transfer 1 TB at 100 Mbps"
        m_trans = self.TRANSFER_PATTERN.match(clean_query)
        if m_trans:
            size_str = m_trans.group('size').strip()
            speed_str = m_trans.group('speed').strip()
            # parse size: number + unit
            m_s = re.match(r'^(\d+(?:\.\d+)?)\s*([a-zA-Z]+)$', size_str)
            m_sp = re.match(r'^(\d+(?:\.\d+)?)\s*([a-zA-Z/]+)$', speed_str)
            if m_s and m_sp:
                s_val, s_unit = float(m_s.group(1)), m_s.group(2)
                sp_val, sp_unit = float(m_sp.group(1)), m_sp.group(2)
                s_bits = s_val * DATA_UNITS.get(s_unit, 0.0)
                sp_bits_sec = sp_val * DATA_UNITS.get(sp_unit, 0.0)
                if s_bits > 0 and sp_bits_sec > 0:
                    total_seconds = s_bits / sp_bits_sec
                    exact = format_duration_seconds(total_seconds)
                    subtitle = f"{size_str} at {speed_str} ({total_seconds:,.1f} s)"
                    return exact, subtitle

        # 2. Running Pace Conversion: "13:24 min/mile in mph"
        m_pace = self.PACE_PATTERN.match(clean_query)
        if m_pace:
            mins = int(m_pace.group('mins'))
            secs = int(m_pace.group('secs'))
            target = m_pace.group('tgt').lower()
            pace_minutes = mins + (secs / 60.0)
            if pace_minutes > 0:
                mph = 60.0 / pace_minutes
                if target == 'mph':
                    exact = f"{mph:.2f} mph"
                    return exact, f"{mins}:{secs:02d} min/mile"
                elif target in ('kph', 'km/h'):
                    kph = mph * 1.609344
                    exact = f"{kph:.2f} km/h"
                    return exact, f"{mins}:{secs:02d} min/mile"

        # 3. Standard and Specialized Unit Conversions: "X in Y"
        m_conv = self.CONV_PATTERN.match(clean_query)
        if not m_conv:
            return None

        expr_part = m_conv.group('expr').strip()
        target_unit = m_conv.group('target').strip()
        tgt_lower = target_unit.lower()

        # 3a. Height: 6′2″ to m or 6'2" to m
        m_height = HEIGHT_RE.match(expr_part)
        if m_height:
            feet = float(m_height.group(1))
            inches = float(m_height.group(2))
            total_m = (feet * 0.3048) + (inches * 0.0254)
            if tgt_lower in ('m', 'meters', 'metre', 'metres'):
                exact = f"{format_unit_val(total_m)} m"
                return exact, f"{int(feet)}′{format_unit_val(inches)}″"
            elif tgt_lower in ('cm', 'centimeters'):
                exact = f"{format_unit_val(total_m * 100.0)} cm"
                return exact, f"{int(feet)}′{format_unit_val(inches)}″"

        # 3b. Musical Note to Frequency: "c4 to hz"
        if tgt_lower in ('hz', 'hertz'):
            hz = note_to_hz(expr_part)
            if hz is not None:
                exact = f"{hz:.2f} Hz"
                return exact, f"Note {expr_part.upper()}"

        # 3c. Decibels / Power: "30 dBm in watts" or "1 watt in dbm"
        m_dbm = re.match(r'^([+-]?\d+(?:\.\d+)?)\s*(?:dbm|dBm)$', expr_part)
        if m_dbm and tgt_lower in ('w', 'watt', 'watts'):
            val = float(m_dbm.group(1))
            watts = dbm_to_watts(val)
            exact = f"{format_unit_val(watts)} W"
            return exact, f"{val:g} dBm"

        # 3d. CSS rem/px: "2rem in px", "32px in rem" (base 16px)
        css_base = 16.0
        m_rem = re.match(r'^(\d+(?:\.\d+)?)\s*(?:rem|em)$', expr_part, re.I)
        if m_rem and tgt_lower == 'px':
            rem_val = float(m_rem.group(1))
            px_val = rem_val * css_base
            return f"{format_unit_val(px_val)} px", f"{rem_val:g} rem at 16px"
        m_px = re.match(r'^(\d+(?:\.\d+)?)\s*px$', expr_part, re.I)
        if m_px and tgt_lower in ('rem', 'em'):
            px_val = float(m_px.group(1))
            rem_val = px_val / css_base
            return f"{format_unit_val(rem_val)} rem", f"{px_val:g} px at 16px"

        # 3e. Standard linear & temperature conversions: "<value> <source_unit> in <target_unit>"
        # Parse value + source_unit from expr_part
        m_val_unit = re.match(r'^(?P<val>[+-]?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\s*(?P<unit>[a-zA-Z°μΩ%/\'\"]+(?:\s+[a-zA-Z]+)*)$', expr_part)
        if m_val_unit:
            val = float(m_val_unit.group('val'))
            src_unit = m_val_unit.group('unit').strip()

            # Try Temperature
            temp_res = convert_temperature(val, src_unit, target_unit)
            if temp_res is not None:
                exact = f"{format_unit_val(temp_res)} °{target_unit.upper().lstrip('°')}"
                return exact, f"{val:g} {src_unit}"

            # Try Linear Dimensions
            lin_res = convert_linear_unit(val, src_unit, target_unit)
            if lin_res is not None:
                exact = f"{format_unit_val(lin_res)} {target_unit}"
                return exact, f"{val:g} {src_unit}"

        return None
