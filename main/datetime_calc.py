"""Date, time, timezone, and calendar calculation engine for KITE (SOLID: Single Responsibility & Open/Closed)."""
from dataclasses import dataclass
from datetime import datetime, date, timedelta, time, timezone
import math
import re
from typing import Optional, Tuple, Dict, Any, Callable
import zoneinfo

# City & Airport Code to IANA timezone
CITY_TIMEZONES = {
    'tokyo': 'Asia/Tokyo',
    'london': 'Europe/London',
    'ldn': 'Europe/London',
    'paris': 'Europe/Paris',
    'berlin': 'Europe/Berlin',
    'rome': 'Europe/Rome',
    'madrid': 'Europe/Madrid',
    'amsterdam': 'Europe/Amsterdam',
    'dublin': 'Europe/Dublin',
    'sf': 'America/Los_Angeles',
    'san francisco': 'America/Los_Angeles',
    'la': 'America/Los_Angeles',
    'los angeles': 'America/Los_Angeles',
    'seattle': 'America/Los_Angeles',
    'nyc': 'America/New_York',
    'new york': 'America/New_York',
    'boston': 'America/New_York',
    'chicago': 'America/Chicago',
    'denver': 'America/Denver',
    'toronto': 'America/Toronto',
    'vancouver': 'America/Vancouver',
    'são paulo': 'America/Sao_Paulo',
    'sao paulo': 'America/Sao_Paulo',
    'buenos aires': 'America/Argentina/Buenos_Aires',
    'sydney': 'Australia/Sydney',
    'melbourne': 'Australia/Melbourne',
    'brisbane': 'Australia/Brisbane',
    'auckland': 'Pacific/Auckland',
    'singapore': 'Asia/Singapore',
    'hong kong': 'Asia/Hong_Kong',
    'seoul': 'Asia/Seoul',
    'dubai': 'Asia/Dubai',
    'delhi': 'Asia/Kolkata',
    'mumbai': 'Asia/Kolkata',
    'bangalore': 'Asia/Kolkata',
    'jfk': 'America/New_York',
    'lhr': 'Europe/London',
    'cdg': 'Europe/Paris',
    'hnd': 'Asia/Tokyo',
    'nrt': 'Asia/Tokyo',
    'sfo': 'America/Los_Angeles',
    'lax': 'America/Los_Angeles',
    'ord': 'America/Chicago',
    'dxb': 'Asia/Dubai',
    'sin': 'Asia/Singapore',
}

MONTH_NAMES = {
    'jan': 1, 'january': 1, 'feb': 2, 'february': 2, 'mar': 3, 'march': 3,
    'apr': 4, 'april': 4, 'may': 5, 'jun': 6, 'june': 6, 'jul': 7, 'july': 7,
    'aug': 8, 'august': 8, 'sep': 9, 'september': 9, 'oct': 10, 'october': 10,
    'nov': 11, 'november': 11, 'dec': 12, 'december': 12
}

WEEKDAY_NAMES = {
    'monday': 0, 'mon': 0, 'tuesday': 1, 'tue': 1, 'wednesday': 2, 'wed': 2,
    'thursday': 3, 'thu': 3, 'friday': 4, 'fri': 4, 'saturday': 5, 'sat': 5,
    'sunday': 6, 'sun': 6
}


def get_tz(city_name: str) -> Optional[zoneinfo.ZoneInfo]:
    key = city_name.strip().lower()
    iana = CITY_TIMEZONES.get(key)
    if not iana:
        # Check direct IANA timezone
        try:
            return zoneinfo.ZoneInfo(city_name.strip())
        except Exception:
            return None
    try:
        return zoneinfo.ZoneInfo(iana)
    except Exception:
        return None


def format_clock_time(dt: datetime) -> str:
    return dt.strftime('%I:%M %p').lstrip('0')


def format_full_date(dt: datetime) -> str:
    return dt.strftime('%a, %b %-d, %Y')


class DateTimeEngine:
    """Strategy class responsible for dates, times, timezones, and duration conversions."""

    def can_handle(self, clean_query: str) -> bool:
        q = clean_query.lower()
        if q in ('now', 'today', 'tomorrow', 'yesterday', 'time'):
            return True
        if q.startswith(('time in ', 'time diff ', 'diff ', 'weather in ')):
            return True
        if ' in ' in q and ('sf' in q or 'ldn' in q or 'tokyo' in q or 'paris' in q):
            return True
        if re.search(r'\b(?:days\s+(?:until|since|left)|workdays\s+left|workhours\s+in)\b', q):
            return True
        if re.search(r'\b(?:week\s+\d+|to\s+timespan|to\s+mixed)\b', q):
            return True
        if re.search(r'\b(?:from\s+\d+\s+to\s+\d+)\b', q):
            return True
        if re.match(r'^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$', clean_query):
            return True
        if re.match(r'^[a-zA-Z]+\s+\d+\s*\+\s*\d+$', clean_query):
            return True
        if re.match(r'^\d+:\d+(?:am|pm)?\s*\+\s*\d+$', clean_query, re.I):
            return True
        if re.match(r'^[a-zA-Z]+\s+in\s+\d+\s+weeks?$', clean_query, re.I):
            return True
        if re.match(r'^\d+\s*h\s+in\s+workdays$', clean_query, re.I):
            return True
        if re.match(r'^\d+\s+months\s+in\s+years(?:\s+and\s+months)?$', clean_query, re.I):
            return True
        return False

    def handle(
        self,
        clean_query: str,
        eval_numeric_fn: Callable[[str], Optional[float]]
    ) -> Optional[Tuple[str, str]]:
        now = datetime.now()

        # 1. Immediate keywords: now, today, tomorrow, yesterday, time
        q_low = clean_query.lower().strip()
        if q_low in ('now', 'time'):
            return format_clock_time(now), format_full_date(now)
        if q_low == 'today':
            return format_full_date(now), format_clock_time(now)
        if q_low == 'tomorrow':
            tom = now + timedelta(days=1)
            return format_full_date(tom), "Tomorrow"
        if q_low == 'yesterday':
            yest = now - timedelta(days=1)
            return format_full_date(yest), "Yesterday"

        # 2. ISO 8601 Zulu format: "2024-03-15T14:30:00Z"
        if re.match(r'^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$', clean_query):
            try:
                utc_dt = datetime.fromisoformat(clean_query.replace('Z', '+00:00'))
                local_dt = utc_dt.astimezone()
                exact = f"{format_full_date(local_dt)} at {format_clock_time(local_dt)}"
                return exact, f"Local time from UTC ({clean_query})"
            except Exception:
                pass

        # 3. Time In City: "time in tokyo", "time in brisbane + 4 hours"
        m_time_in_plus = re.match(r'^time\s+in\s+([a-zA-Z\s]+?)\s*\+\s*(\d+(?:\.\d+)?)\s*(hours?|hrs?|h)$', clean_query, re.I)
        if m_time_in_plus:
            city = m_time_in_plus.group(1).strip()
            add_h = float(m_time_in_plus.group(2))
            tz = get_tz(city)
            if tz:
                city_now = datetime.now(tz) + timedelta(hours=add_h)
                exact = format_clock_time(city_now)
                subtitle = f"{format_full_date(city_now)} · {city.title()} (+{add_h:g}h)"
                return exact, subtitle

        m_time_in = re.match(r'^time\s+in\s+([a-zA-Z\s]+)$', clean_query, re.I)
        if m_time_in:
            city = m_time_in.group(1).strip()
            tz = get_tz(city)
            if tz:
                city_now = datetime.now(tz)
                exact = format_clock_time(city_now)
                subtitle = f"{format_full_date(city_now)} · {city.title()} ({city_now.strftime('%Z')})"
                return exact, subtitle

        # 4. Time Diff: "time diff Paris", "diff Paris"
        m_diff = re.match(r'^(?:time\s+)?diff\s+([a-zA-Z\s]+)$', clean_query, re.I)
        if m_diff:
            city = m_diff.group(1).strip()
            tz = get_tz(city)
            if tz:
                local_now = datetime.now().astimezone()
                target_now = datetime.now(tz)
                # Compute offset difference in hours
                diff_sec = target_now.utcoffset().total_seconds() - local_now.utcoffset().total_seconds()
                diff_h = diff_sec / 3600.0
                sign = '+' if diff_h >= 0 else ''
                h_str = f"{sign}{diff_h:g} {'hour' if abs(diff_h) == 1 else 'hours'}"
                exact = f"{h_str}"
                subtitle = f"{city.title()} is {h_str} compared to you ({format_clock_time(target_now)})"
                return exact, subtitle

        # 5. Conversion between cities: "5pm ldn in sf"
        m_conv_tz = re.match(r'^(\d+)(?::(\d+))?\s*(am|pm)?\s+([a-zA-Z\s]+?)\s+in\s+([a-zA-Z\s]+)$', clean_query, re.I)
        if m_conv_tz:
            h = int(m_conv_tz.group(1))
            m = int(m_conv_tz.group(2) or 0)
            ampm = (m_conv_tz.group(3) or '').lower()
            if ampm == 'pm' and h < 12:
                h += 12
            elif ampm == 'am' and h == 12:
                h = 0
            src_city = m_conv_tz.group(4).strip()
            tgt_city = m_conv_tz.group(5).strip()
            src_tz = get_tz(src_city)
            tgt_tz = get_tz(tgt_city)
            if src_tz and tgt_tz:
                # Create source datetime today
                src_dt = datetime.now(src_tz).replace(hour=h, minute=m, second=0, microsecond=0)
                tgt_dt = src_dt.astimezone(tgt_tz)
                exact = format_clock_time(tgt_dt)
                subtitle = f"{tgt_city.title()} ({format_full_date(tgt_dt)})"
                return exact, subtitle

        # 6. Relative Days: "monday in 3 weeks"
        m_rel_day = re.match(r'^([a-zA-Z]+)\s+in\s+(\d+)\s+weeks?$', clean_query, re.I)
        if m_rel_day:
            day_name = m_rel_day.group(1).lower()
            weeks = int(m_rel_day.group(2))
            if day_name in WEEKDAY_NAMES:
                target_wd = WEEKDAY_NAMES[day_name]
                current_wd = now.weekday()
                days_ahead = (target_wd - current_wd) % 7
                if days_ahead == 0:
                    days_ahead = 7
                target_date = now + timedelta(days=days_ahead + (weeks - 1) * 7)
                return format_full_date(target_date), f"{day_name.title()} in {weeks} weeks"

        # 7. "days until 31 Mar", "days until december"
        m_until = re.match(r'^days\s+until\s+(.*)$', clean_query, re.I)
        if m_until:
            target_str = m_until.group(1).strip().lower()
            # Try day + month e.g. "31 mar"
            m_dm = re.match(r'^(\d+)\s+([a-zA-Z]+)$', target_str)
            if m_dm:
                day_val = int(m_dm.group(1))
                month_val = MONTH_NAMES.get(m_dm.group(2))
                if month_val:
                    target_year = now.year
                    target_dt = date(target_year, month_val, day_val)
                    if target_dt < now.date():
                        target_dt = date(target_year + 1, month_val, day_val)
                    diff_days = (target_dt - now.date()).days
                    return f"{diff_days} {'day' if diff_days == 1 else 'days'}", f"Until {day_val} {m_dm.group(2).title()}"
            # Try month only e.g. "december"
            month_val = MONTH_NAMES.get(target_str)
            if month_val:
                target_year = now.year
                target_dt = date(target_year, month_val, 1)
                if target_dt < now.date():
                    target_dt = date(target_year + 1, month_val, 1)
                diff_days = (target_dt - now.date()).days
                return f"{diff_days} {'day' if diff_days == 1 else 'days'}", f"Until 1 {target_str.title()}"

        # 8. "days left in this month" / "workdays left in this month"
        if q_low in ('days left in this month', 'days left in month'):
            # next month 1st
            next_m = now.month + 1 if now.month < 12 else 1
            next_y = now.year if now.month < 12 else now.year + 1
            last_day = (date(next_y, next_m, 1) - timedelta(days=1)).day
            left = last_day - now.day
            return f"{left} {'day' if left == 1 else 'days'}", f"Remaining in {now.strftime('%B')}"

        if q_low in ('workdays left in this month', 'workdays left'):
            next_m = now.month + 1 if now.month < 12 else 1
            next_y = now.year if now.month < 12 else now.year + 1
            last_day_dt = date(next_y, next_m, 1) - timedelta(days=1)
            cur = now.date() + timedelta(days=1)
            workdays = 0
            while cur <= last_day_dt:
                if cur.weekday() < 5:  # Monday to Friday
                    workdays += 1
                cur += timedelta(days=1)
            return f"{workdays} {'workday' if workdays == 1 else 'workdays'}", f"Weekdays left in {now.strftime('%B')}"

        # 9. Work hours in year: "workhours in 2023"
        m_wh = re.match(r'^workhours\s+in\s+(\d{4})$', clean_query, re.I)
        if m_wh:
            yr = int(m_wh.group(1))
            # Count weekdays in year * 8 hours
            d = date(yr, 1, 1)
            end = date(yr, 12, 31)
            weekdays = 0
            while d <= end:
                if d.weekday() < 5:
                    weekdays += 1
                d += timedelta(days=1)
            total_hours = weekdays * 8
            return f"{total_hours:,} hours", f"{weekdays} workdays in {yr}"

        # 10. "55h in workdays"
        m_h_wd = re.match(r'^(\d+(?:\.\d+)?)\s*(?:h|hours?)\s+in\s+workdays$', clean_query, re.I)
        if m_h_wd:
            hours = float(m_h_wd.group(1))
            wd = hours / 8.0
            return f"{wd:g} workdays", f"{hours:g} hours at 8h/day"

        # 11. "week 44 2026"
        m_week = re.match(r'^week\s+(\d+)\s+(\d{4})$', clean_query, re.I)
        if m_week:
            w = int(m_week.group(1))
            yr = int(m_week.group(2))
            try:
                first_d = date.fromisocalendar(yr, w, 1)
                last_d = date.fromisocalendar(yr, w, 7)
                exact = f"{first_d.strftime('%b %-d')} – {last_d.strftime('%b %-d, %Y')}"
                return exact, f"Week {w} of {yr}"
            except Exception:
                pass

        # 12. "August 5 + 5" (add days)
        m_add_day = re.match(r'^([a-zA-Z]+)\s+(\d+)\s*\+\s*(\d+)$', clean_query, re.I)
        if m_add_day:
            month_name = m_add_day.group(1).lower()
            m_val = MONTH_NAMES.get(month_name)
            if m_val:
                day_val = int(m_add_day.group(2))
                add_days = int(m_add_day.group(3))
                base_dt = date(now.year, m_val, day_val)
                res_dt = base_dt + timedelta(days=add_days)
                return format_full_date(res_dt), f"+{add_days} days"

        # 13. "3:45pm + 5" (add hours)
        m_add_hr = re.match(r'^(\d+):(\d+)\s*(am|pm)?\s*\+\s*(\d+(?:\.\d+)?)$', clean_query, re.I)
        if m_add_hr:
            h = int(m_add_hr.group(1))
            m = int(m_add_hr.group(2))
            ampm = (m_add_hr.group(3) or '').lower()
            if ampm == 'pm' and h < 12:
                h += 12
            elif ampm == 'am' and h == 12:
                h = 0
            add_h = float(m_add_hr.group(4))
            base_t = datetime.now().replace(hour=h, minute=m, second=0, microsecond=0)
            res_t = base_t + timedelta(hours=add_h)
            return format_clock_time(res_t), f"{m_add_hr.group(1)}:{m:02d}{ampm} + {add_h:g}h"

        # 14. Durations: "145 mins to timespan", "90 seconds to mixed"
        m_span = re.match(r'^(\d+(?:\.\d+)?)\s*(mins?|minutes?|secs?|seconds?|hours?|hrs?)\s+to\s+(?:timespan|mixed)$', clean_query, re.I)
        if m_span:
            val = float(m_span.group(1))
            unit = m_span.group(2).lower()
            if unit.startswith('min'):
                sec = val * 60.0
            elif unit.startswith('sec'):
                sec = val
            else:
                sec = val * 3600.0
            h = int(sec // 3600)
            m = int((sec % 3600) // 60)
            s = int(sec % 60)
            parts = []
            if h > 0:
                parts.append(f"{h} {'hour' if h == 1 else 'hours'}")
            if m > 0:
                parts.append(f"{m} {'minute' if m == 1 else 'minutes'}")
            if s > 0 or not parts:
                parts.append(f"{s} {'second' if s == 1 else 'seconds'}")
            return " ".join(parts), f"{val:g} {unit}"

        # 15. "100 months in years and months"
        m_m_ym = re.match(r'^(\d+)\s+months\s+in\s+years(?:\s+and\s+months)?$', clean_query, re.I)
        if m_m_ym:
            tot_m = int(m_m_ym.group(1))
            y = tot_m // 12
            rem_m = tot_m % 12
            exact = f"{y} {'year' if y == 1 else 'years'} {rem_m} {'month' if rem_m == 1 else 'months'}"
            return exact, f"{tot_m} months"

        # 16. Unix timestamp difference: "from 1700000000 to 1700003600"
        m_unix = re.match(r'^from\s+(\d{9,10})\s+to\s+(\d{9,10})$', clean_query, re.I)
        if m_unix:
            t1 = int(m_unix.group(1))
            t2 = int(m_unix.group(2))
            diff = abs(t2 - t1)
            h, rem = divmod(diff, 3600)
            mins, sec = divmod(rem, 60)
            parts = []
            if h > 0:
                parts.append(f"{h}h")
            if mins > 0:
                parts.append(f"{mins}m")
            if sec > 0 or not parts:
                parts.append(f"{sec}s")
            return " ".join(parts), f"{diff:,} seconds"

        return None
