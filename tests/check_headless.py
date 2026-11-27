"""Test suite verifying headless query outputs for math, unit conversions, and errors without Qt."""
import sys
from main.headless import run_headless_query


def test_pure_environment():
    """Ensure no Qt / PySide6 libraries are loaded."""
    assert 'PySide6' not in sys.modules, "PySide6 was imported!"
    assert 'PyQt6' not in sys.modules, "PyQt6 was imported!"


def test_basic_math():
    res = run_headless_query("25 * 4")
    assert res['status'] == 'ok'
    assert res['type'] == 'math'
    assert res['results'][0]['title'] == '100'

    res = run_headless_query("2^10")
    assert res['status'] == 'ok'
    assert res['results'][0]['title'] == '1024'


def test_natural_math_and_percentages():
    res = run_headless_query("20% off 80")
    assert res['status'] == 'ok'
    assert res['results'][0]['title'] == '64'
    assert '80 - 16' in res['results'][0]['subtitle']

    res = run_headless_query("1.75 as fraction")
    assert res['status'] == 'ok'
    assert '7/4' in res['results'][0]['subtitle'] or res['results'][0]['title'] == '7/4'


def test_base_conversions():
    res = run_headless_query("255 to base 7")
    assert res['status'] == 'ok'
    assert res['results'][0]['title'] == '513'

    res = run_headless_query("42 in binary")
    assert res['status'] == 'ok'
    assert '101010' in res['results'][0]['title']


def test_unit_conversions():
    res = run_headless_query("10ft in m")
    assert res['status'] == 'ok'
    assert res['results'][0]['title'] == '3.048 m'

    res = run_headless_query("1 chain in yards")
    assert res['status'] == 'ok'
    assert res['results'][0]['title'] == '22 yards'

    res = run_headless_query("30 dBm in watts")
    assert res['status'] == 'ok'
    assert res['results'][0]['title'] == '1 W'


def test_colors_and_finance():
    res = run_headless_query("contrast #fff on #12F999")
    assert res['status'] == 'ok'
    assert '1.4:1' in res['results'][0]['title']

    res = run_headless_query("20% vat in 120")
    assert res['status'] == 'ok'
    assert res['results'][0]['title'] == '20.00'


def test_errors_and_edge_cases():
    # Empty query
    res = run_headless_query("")
    assert res['status'] == 'empty'
    assert res['results'] == []

    # Incomplete expression
    res = run_headless_query("(5 +")
    assert res['status'] == 'incomplete'

    # Obvious math error with explicit '=' prefix
    res = run_headless_query("= 1 / 0")
    assert res['status'] == 'error'
    assert 'undefined' in res['error'].lower() or 'division' in res['error'].lower()


    # Plain text that is not math should return no_match
    res = run_headless_query("open firefox browser")
    assert res['status'] == 'no_match'
    assert res['results'] == []


def test_plugin_queries():
    res = run_headless_query("", plugin_id="hyprland-wallpapers")
    assert res['status'] == 'ok'
    assert res['type'] == 'plugin'
    assert len(res['results']) > 0


def run_all():
    test_pure_environment()
    test_basic_math()
    test_natural_math_and_percentages()
    test_base_conversions()
    test_unit_conversions()
    test_colors_and_finance()
    test_errors_and_edge_cases()
    test_plugin_queries()
    test_pure_environment()
    print("All headless tests passed successfully without PySide6!")


if __name__ == '__main__':
    run_all()
