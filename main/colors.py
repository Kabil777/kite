"""Color conversion, manipulation, and WCAG contrast engine for KITE (SOLID: Single Responsibility & Open/Closed)."""
from dataclasses import dataclass
import math
import re
from typing import Optional, Tuple, Dict, Any, Callable

# Standard CSS named colors map
CSS_NAMED_COLORS = {
    'black': (0, 0, 0, 1.0),
    'white': (255, 255, 255, 1.0),
    'red': (255, 0, 0, 1.0),
    'green': (0, 128, 0, 1.0),
    'blue': (0, 0, 255, 1.0),
    'yellow': (255, 255, 0, 1.0),
    'cyan': (0, 255, 255, 1.0),
    'magenta': (255, 0, 255, 1.0),
    'tomato': (255, 99, 71, 1.0),
    'rebeccapurple': (102, 51, 153, 1.0),
    'purple': (128, 0, 128, 1.0),
    'orange': (255, 165, 0, 1.0),
    'gray': (128, 128, 128, 1.0),
    'grey': (128, 128, 128, 1.0),
    'silver': (192, 192, 192, 1.0),
    'maroon': (128, 0, 0, 1.0),
    'navy': (0, 0, 128, 1.0),
    'teal': (0, 128, 128, 1.0),
    'olive': (128, 128, 0, 1.0),
    'lime': (0, 255, 0, 1.0),
    'aqua': (0, 255, 255, 1.0),
    'fuchsia': (255, 0, 255, 1.0),
    'pink': (255, 192, 203, 1.0),
    'brown': (165, 42, 42, 1.0),
    'gold': (255, 215, 0, 1.0),
}


@dataclass(frozen=True)
class ColorRGBA:
    r: float  # 0 - 255
    g: float  # 0 - 255
    b: float  # 0 - 255
    a: float = 1.0  # 0.0 - 1.0

    def to_hex(self, include_alpha: bool = False) -> str:
        ir, ig, ib = int(round(self.r)), int(round(self.g)), int(round(self.b))
        ir = max(0, min(255, ir))
        ig = max(0, min(255, ig))
        ib = max(0, min(255, ib))
        if include_alpha or self.a < 0.9999:
            ia = int(round(self.a * 255))
            ia = max(0, min(255, ia))
            return f"#{ir:02X}{ig:02X}{ib:02X}{ia:02X}"
        return f"#{ir:02X}{ig:02X}{ib:02X}"

    def to_rgb_str(self) -> str:
        ir, ig, ib = int(round(self.r)), int(round(self.g)), int(round(self.b))
        if self.a < 0.9999:
            return f"rgba({ir}, {ig}, {ib}, {self.a:g})"
        return f"rgb({ir}, {ig}, {ib})"

    def to_hsl(self) -> Tuple[float, float, float]:
        """Return (H in degrees 0-360, S in % 0-100, L in % 0-100)."""
        r_n, g_n, b_n = self.r / 255.0, self.g / 255.0, self.b / 255.0
        c_max = max(r_n, g_n, b_n)
        c_min = min(r_n, g_n, b_n)
        delta = c_max - c_min
        l = (c_max + c_min) / 2.0

        if delta == 0:
            h = 0.0
            s = 0.0
        else:
            s = delta / (1.0 - abs(2.0 * l - 1.0))
            if c_max == r_n:
                h = ((g_n - b_n) / delta) % 6.0
            elif c_max == g_n:
                h = ((b_n - r_n) / delta) + 2.0
            else:
                h = ((r_n - g_n) / delta) + 4.0
            h *= 60.0
            if h < 0:
                h += 360.0
        return h, s * 100.0, l * 100.0

    def to_hsl_str(self) -> str:
        h, s, l = self.to_hsl()
        if self.a < 0.9999:
            return f"hsla({h:.1f}, {s:.1f}%, {l:.1f}%, {self.a:g})"
        return f"hsl({h:.1f}, {s:.1f}%, {l:.1f}%)"

    def to_cmyk_str(self) -> str:
        r_n, g_n, b_n = self.r / 255.0, self.g / 255.0, self.b / 255.0
        k = 1.0 - max(r_n, g_n, b_n)
        if k >= 1.0:
            return "cmyk(0%, 0%, 0%, 100%)"
        c = (1.0 - r_n - k) / (1.0 - k)
        m = (1.0 - g_n - k) / (1.0 - k)
        y = (1.0 - b_n - k) / (1.0 - k)
        return f"cmyk({c*100:.0f}%, {m*100:.0f}%, {y*100:.0f}%, {k*100:.0f}%)"

    def to_oklch_str(self) -> str:
        """Convert sRGB to Oklch color space."""
        # sRGB to linear sRGB
        def lin(c):
            c_norm = c / 255.0
            return c_norm / 12.92 if c_norm <= 0.04045 else ((c_norm + 0.055) / 1.055) ** 2.4

        lr, lg, lb = lin(self.r), lin(self.g), lin(self.b)
        # linear sRGB to LMS
        l_lms = 0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb
        m_lms = 0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb
        s_lms = 0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb

        l_c = l_lms ** (1.0 / 3.0)
        m_c = m_lms ** (1.0 / 3.0)
        s_c = s_lms ** (1.0 / 3.0)

        # LMS to Oklab (L, a, b)
        ok_l = 0.2104542553 * l_c + 0.7936177850 * m_c - 0.0040720468 * s_c
        ok_a = 1.9779984951 * l_c - 2.4285922050 * m_c + 0.4505937099 * s_c
        ok_b = 0.0259040371 * l_c + 0.7827717662 * m_c - 0.8086757660 * s_c

        c = math.sqrt(ok_a * ok_a + ok_b * ok_b)
        h = math.degrees(math.atan2(ok_b, ok_a))
        if h < 0:
            h += 360.0
        return f"oklch({ok_l:.2f} {c:.2f} {h:.1f})"

    def relative_luminance(self) -> float:
        """Calculate WCAG relative luminance."""
        def lin(c):
            c_norm = c / 255.0
            return c_norm / 12.92 if c_norm <= 0.04045 else ((c_norm + 0.055) / 1.055) ** 2.4

        r_lin = lin(self.r)
        g_lin = lin(self.g)
        b_lin = lin(self.b)
        return 0.2126 * r_lin + 0.7152 * g_lin + 0.0722 * b_lin


def from_hsl(h: float, s: float, l: float, a: float = 1.0) -> ColorRGBA:
    """Create ColorRGBA from H (0-360), S (0-100), L (0-100)."""
    h_norm = (h % 360.0) / 60.0
    s_norm = max(0.0, min(100.0, s)) / 100.0
    l_norm = max(0.0, min(100.0, l)) / 100.0

    c = (1.0 - abs(2.0 * l_norm - 1.0)) * s_norm
    x = c * (1.0 - abs((h_norm % 2.0) - 1.0))
    m = l_norm - (c / 2.0)

    if 0 <= h_norm < 1:
        rp, gp, bp = c, x, 0.0
    elif 1 <= h_norm < 2:
        rp, gp, bp = x, c, 0.0
    elif 2 <= h_norm < 3:
        rp, gp, bp = 0.0, c, x
    elif 3 <= h_norm < 4:
        rp, gp, bp = 0.0, x, c
    elif 4 <= h_norm < 5:
        rp, gp, bp = x, 0.0, c
    else:
        rp, gp, bp = c, 0.0, x

    return ColorRGBA((rp + m) * 255.0, (gp + m) * 255.0, (bp + m) * 255.0, a)


def parse_color(color_str: str) -> Optional[ColorRGBA]:
    """Parse color string into ColorRGBA."""
    s = color_str.strip()

    # Strip enclosing parentheses if any
    if s.startswith('(') and s.endswith(')'):
        s = s[1:-1].strip()

    # 1. Hex: #rgb, #rgba, #rrggbb, #rrggbbaa
    if s.startswith('#'):
        hex_digits = s[1:]
        if len(hex_digits) == 3:  # #RGB
            r = int(hex_digits[0] * 2, 16)
            g = int(hex_digits[1] * 2, 16)
            b = int(hex_digits[2] * 2, 16)
            return ColorRGBA(r, g, b, 1.0)
        elif len(hex_digits) == 4:  # #RGBA
            r = int(hex_digits[0] * 2, 16)
            g = int(hex_digits[1] * 2, 16)
            b = int(hex_digits[2] * 2, 16)
            a = int(hex_digits[3] * 2, 16) / 255.0
            return ColorRGBA(r, g, b, a)
        elif len(hex_digits) == 6:  # #RRGGBB
            r = int(hex_digits[0:2], 16)
            g = int(hex_digits[2:4], 16)
            b = int(hex_digits[4:6], 16)
            return ColorRGBA(r, g, b, 1.0)
        elif len(hex_digits) == 8:  # #RRGGBBAA
            r = int(hex_digits[0:2], 16)
            g = int(hex_digits[2:4], 16)
            b = int(hex_digits[4:6], 16)
            a = int(hex_digits[6:8], 16) / 255.0
            return ColorRGBA(r, g, b, a)

    # 2. CSS Named Color
    s_low = s.lower()
    if s_low in CSS_NAMED_COLORS:
        r, g, b, a = CSS_NAMED_COLORS[s_low]
        return ColorRGBA(r, g, b, a)

    # 3. rgb() or rgba()
    m_rgb = re.match(r'^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)(?:\s*,\s*(\d+(?:\.\d+)?))?\s*\)$', s, re.I)
    if m_rgb:
        r = float(m_rgb.group(1))
        g = float(m_rgb.group(2))
        b = float(m_rgb.group(3))
        a = float(m_rgb.group(4)) if m_rgb.group(4) else 1.0
        return ColorRGBA(r, g, b, a)

    # 4. hsl() or hsla()
    m_hsl = re.match(r'^hsla?\(\s*(\d+(?:\.\d+)?)\s*,\s*(\d+(?:\.\d+)?)%\s*,\s*(\d+(?:\.\d+)?)%(?:\s*,\s*(\d+(?:\.\d+)?))?\s*\)$', s, re.I)
    if m_hsl:
        h = float(m_hsl.group(1))
        sat = float(m_hsl.group(2))
        l = float(m_hsl.group(3))
        a = float(m_hsl.group(4)) if m_hsl.group(4) else 1.0
        return from_hsl(h, sat, l, a)

    # 5. Check nested complementary or adjustment: "complementary #12F999"
    m_comp = re.match(r'^complementary\s+(.*)$', s, re.I)
    if m_comp:
        inner = parse_color(m_comp.group(1))
        if inner:
            h, sat, l = inner.to_hsl()
            return from_hsl((h + 180.0) % 360.0, sat, l, inner.a)

    return None


class ColorsEngine:
    """Strategy class responsible for color conversions, manipulations, and WCAG contrast check."""

    CONTRAST_RE = re.compile(r'^contrast\s+(.*?)\s+on\s+(.*)$', re.I)
    OPACITY_RE = re.compile(r'^(.*?)\s+at\s+(\d+(?:\.\d+)?)\s*%$', re.I)
    CONVERT_RE = re.compile(r'^(.*?)\s+(?:as|in|to)\s+(rgb|rgba|hex|hsl|hsla|oklch|cmyk)$', re.I)
    ADJUST_RE = re.compile(r'^(lighten|darken|saturate|desaturate)\s+(.*?)(?:\s+by\s+(\d+(?:\.\d+)?)\s*%?)?$', re.I)
    INVERT_RE = re.compile(r'^invert\s+(.*)$', re.I)
    COMPLEMENTARY_RE = re.compile(r'^complementary\s+(.*)$', re.I)
    MIX_RE = re.compile(r'^mix\s+(?:(\d+(?:\.\d+)?)%\s+)?(.*?)\s+and\s+(.*)$', re.I)
    COMPONENT_RE = re.compile(r'^(hue|saturation|lightness|red|green|blue|alpha|opacity|luminance)\s+of\s+(.*?)(?:\s*([+-])\s*(\d+(?:\.\d+)?))?$', re.I)

    def can_handle(self, clean_query: str) -> bool:
        q = clean_query.strip()
        if q.startswith('#') and len(q) in (4, 5, 7, 9):
            return True
        if self.CONTRAST_RE.match(q) or self.OPACITY_RE.match(q) or self.CONVERT_RE.match(q):
            return True
        if self.ADJUST_RE.match(q) or self.INVERT_RE.match(q) or self.COMPLEMENTARY_RE.match(q) or self.MIX_RE.match(q):
            return True
        if self.COMPONENT_RE.match(q):
            return True
        return False

    def handle(
        self,
        clean_query: str,
        eval_numeric_fn: Callable[[str], Optional[float]]
    ) -> Optional[Tuple[str, str]]:
        q = clean_query.strip()

        # 1. WCAG Contrast: "contrast #fff on #12F999"
        m_con = self.CONTRAST_RE.match(q)
        if m_con:
            c1 = parse_color(m_con.group(1))
            c2 = parse_color(m_con.group(2))
            if c1 and c2:
                l1 = c1.relative_luminance()
                l2 = c2.relative_luminance()
                bright = max(l1, l2)
                dark = min(l1, l2)
                ratio = (bright + 0.05) / (dark + 0.05)

                if ratio >= 7.0:
                    rating = "AAA"
                elif ratio >= 4.5:
                    rating = "AA"
                elif ratio >= 3.0:
                    rating = "AA Large"
                else:
                    rating = "Fail"

                exact = f"{ratio:.1f}:1 {rating}"
                subtitle = f"WCAG Contrast ({c1.to_hex()} on {c2.to_hex()})"
                return exact, subtitle

        # 2. Opacity: "tomato at 50%" or "#12F999 at 50%"
        m_op = self.OPACITY_RE.match(q)
        if m_op:
            color = parse_color(m_op.group(1))
            if color:
                pct = float(m_op.group(2))
                new_a = max(0.0, min(1.0, pct / 100.0))
                with_a = ColorRGBA(color.r, color.g, color.b, new_a)
                exact = with_a.to_hex(include_alpha=True)
                subtitle = f"{m_op.group(1)} at {pct:g}% opacity ({with_a.to_rgb_str()})"
                return exact, subtitle

        # 3. Conversions: "#12F999 as rgb", "#12F999 as oklch", "#12F999 as cmyk"
        m_conv = self.CONVERT_RE.match(q)
        if m_conv:
            color = parse_color(m_conv.group(1))
            target_fmt = m_conv.group(2).lower()
            if color:
                if target_fmt in ('rgb', 'rgba'):
                    return color.to_rgb_str(), color.to_hex()
                elif target_fmt in ('hsl', 'hsla'):
                    return color.to_hsl_str(), color.to_hex()
                elif target_fmt == 'hex':
                    return color.to_hex(), color.to_rgb_str()
                elif target_fmt == 'oklch':
                    return color.to_oklch_str(), color.to_hex()
                elif target_fmt == 'cmyk':
                    return color.to_cmyk_str(), color.to_hex()

        # 4. Color Adjustments: "lighten #12F999 by 10%", "darken", "saturate", "desaturate"
        m_adj = self.ADJUST_RE.match(q)
        if m_adj:
            action = m_adj.group(1).lower()
            color = parse_color(m_adj.group(2))
            by_str = m_adj.group(3)
            delta = float(by_str) if by_str else 10.0
            if color:
                h, s, l = color.to_hsl()
                if action == 'lighten':
                    l = min(100.0, l + delta)
                elif action == 'darken':
                    l = max(0.0, l - delta)
                elif action == 'saturate':
                    s = min(100.0, s + delta)
                elif action == 'desaturate':
                    s = max(0.0, s - delta)
                res = from_hsl(h, s, l, color.a)
                exact = res.to_hex()
                subtitle = f"{action.title()}ed by {delta:g}% ({res.to_rgb_str()})"
                return exact, subtitle

        # 5. Invert: "invert #12F999"
        m_inv = self.INVERT_RE.match(q)
        if m_inv:
            color = parse_color(m_inv.group(1))
            if color:
                res = ColorRGBA(255.0 - color.r, 255.0 - color.g, 255.0 - color.b, color.a)
                return res.to_hex(), f"Inverted from {color.to_hex()}"

        # 6. Complementary: "complementary rebeccapurple"
        m_comp = self.COMPLEMENTARY_RE.match(q)
        if m_comp:
            color = parse_color(m_comp.group(1))
            if color:
                h, s, l = color.to_hsl()
                res = from_hsl((h + 180.0) % 360.0, s, l, color.a)
                return res.to_hex(), f"Opposite hue of {m_comp.group(1)}"

        # 7. Mix: "mix red and blue", "mix 30% red and blue"
        m_mix = self.MIX_RE.match(q)
        if m_mix:
            pct_c1 = float(m_mix.group(1)) if m_mix.group(1) else 50.0
            c1 = parse_color(m_mix.group(2))
            c2 = parse_color(m_mix.group(3))
            if c1 and c2:
                w1 = pct_c1 / 100.0
                w2 = 1.0 - w1
                res = ColorRGBA(
                    c1.r * w1 + c2.r * w2,
                    c1.g * w1 + c2.g * w2,
                    c1.b * w1 + c2.b * w2,
                    c1.a * w1 + c2.a * w2
                )
                exact = res.to_hex()
                subtitle = f"Mixed {pct_c1:g}% {m_mix.group(2)} and {100-pct_c1:g}% {m_mix.group(3)}"
                return exact, subtitle

        # 8. Component Extraction in Math: "hue of #12F999 + 180", "luminance of #12F999"
        m_comp_ext = self.COMPONENT_RE.match(q)
        if m_comp_ext:
            comp_name = m_comp_ext.group(1).lower()
            color = parse_color(m_comp_ext.group(2))
            op = m_comp_ext.group(3)
            num_str = m_comp_ext.group(4)
            if color:
                h, s, l = color.to_hsl()
                if comp_name == 'hue':
                    val = h
                elif comp_name == 'saturation':
                    val = s
                elif comp_name == 'lightness':
                    val = l
                elif comp_name == 'red':
                    val = color.r
                elif comp_name == 'green':
                    val = color.g
                elif comp_name == 'blue':
                    val = color.b
                elif comp_name in ('alpha', 'opacity'):
                    val = color.a
                elif comp_name == 'luminance':
                    val = color.relative_luminance()
                else:
                    return None

                if op and num_str:
                    num = float(num_str)
                    res_val = (val + num) if op == '+' else (val - num)
                    if comp_name == 'hue':
                        return f"{res_val:.2f}°", f"Hue of {color.to_hex()} {op} {num:g}"
                    return f"{res_val:.2f}", f"{comp_name.title()} of {color.to_hex()} {op} {num:g}"
                else:
                    if comp_name == 'hue':
                        return f"{val:.2f}°", f"Hue of {color.to_hex()}"
                    return f"{val:.2f}", f"{comp_name.title()} of {color.to_hex()}"

        # 9. Standalone hex preview: "#12F999"
        if q.startswith('#') and len(q) in (4, 5, 7, 9):
            color = parse_color(q)
            if color:
                return color.to_hex(), color.to_rgb_str()

        return None
