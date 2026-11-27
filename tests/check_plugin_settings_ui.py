"""Headless tests for plugin settings UI: contract fields, option inheriting, atomic saves, and list entries."""
import json
import os
from pathlib import Path
import tempfile
from unittest.mock import patch

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QApplication, QLineEdit

from main.frontend.form import Form
from main.frontend.settings import SettingsFields
from main.plugin_settings import validate_values
from main.plugin_settings_store import save_settings


def test_settings_fields():
    app = QApplication.instance() or QApplication([])

    # Load hyprland-wallpapers manifest
    manifest_path = Path('/home/kabil/Projects/kite_plugins/plugins/hyprland-wallpapers/plugin.json')
    with manifest_path.open() as f:
        fields = json.load(f)['configuration']

    initial_values = {}
    editor = SettingsFields(fields, initial_values)

    # 1. Verify initial state of optional fields
    assert editor.inherit['resize'].isChecked()
    assert editor.editors['resize'].currentIndex() == -1
    assert not editor.editors['resize'].isEnabled()

    vals = editor.values()
    assert vals['resize'] is None
    assert vals['fill_color'] is None
    assert vals['directories'] == []

    # 2. Uncheck 'Backend default' for 'resize' (choice field)
    editor.inherit['resize'].setChecked(False)
    assert editor.editors['resize'].isEnabled()
    assert editor.editors['resize'].currentIndex() == 0
    assert editor.editors['resize'].currentText() == 'crop'
    vals = editor.values()
    assert vals['resize'] == 'crop'

    # Re-check 'Backend default' for 'resize'
    editor.inherit['resize'].setChecked(True)
    assert not editor.editors['resize'].isEnabled()
    assert editor.editors['resize'].currentIndex() == -1
    assert editor.values()['resize'] is None

    # 3. Uncheck 'Backend default' for 'fill_color' (color field)
    editor.inherit['fill_color'].setChecked(False)
    assert editor.editors['fill_color'].isEnabled()
    assert editor.editors['fill_color'].text() == '000000ff'
    assert editor.values()['fill_color'] == '000000ff'

    # 4. Number field integer casting
    editor.inherit['transition_step'].setChecked(False)
    editor.editors['transition_step'].setValue(15.0)
    assert editor.values()['transition_step'] == 15
    assert type(editor.values()['transition_step']) is int

    # 5. Directory list: Add via enter key in entry
    dir_entry = editor.list_entries['directories'][0]
    dir_append = editor.list_entries['directories'][1]
    assert dir_entry.property('kite_no_submit') is True

    dir_entry.setText('/home/kabil/Wallpapers')
    dir_entry.returnPressed.emit()
    assert dir_entry.text() == ''
    assert editor.editors['directories'].count() == 1
    assert editor.editors['directories'].item(0).text() == '/home/kabil/Wallpapers'
    assert editor.values()['directories'] == ['/home/kabil/Wallpapers']

    # 6. Directory list: Auto-append text typed into entry on save (without clicking Add)
    dir_entry.setText('~/Pictures')
    vals = editor.values()
    assert vals['directories'] == ['/home/kabil/Wallpapers', '~/Pictures']
    assert dir_entry.text() == ''


def test_form_binding():
    app = QApplication.instance() or QApplication([])
    config = {
        'colors': {'background': '#232428', 'search': '#2a2b30', 'selected': '#373940', 'text': '#f1f2f5', 'muted': '#a1a4af', 'border': '#41434b', 'accent': '#3584e4'},
        'results': {'font_family': 'Sans'}
    }
    form = Form({'title': 'Test Form', 'submit_text': 'Save'}, config)
    fields = [
        {'key': 'name', 'label': 'Name', 'type': 'text', 'default': ''},
        {'key': 'paths', 'label': 'Paths', 'type': 'directory_list', 'default': []}
    ]
    editor = SettingsFields(fields, {})
    form.fields_layout.addWidget(editor)

    submitted = []
    form.submitted.connect(lambda: submitted.append(True))
    form.bind_fields(True)

    # Calling bind_fields again should be idempotent
    form.bind_fields(True)

    # Pressing return in 'name' line edit triggers form submit
    name_edit = editor.editors['name']
    name_edit.returnPressed.emit()
    assert len(submitted) == 1

    # Pressing return in 'paths' entry does NOT trigger form submit
    paths_entry = editor.list_entries['paths'][0]
    paths_entry.returnPressed.emit()
    assert len(submitted) == 1  # Still 1, not 2


def test_save_settings_atomic():
    with tempfile.TemporaryDirectory() as tmpdir:
        config_path = Path(tmpdir) / 'config.yaml'
        fields = [
            {'key': 'store', 'label': 'Store', 'type': 'text', 'default': ''},
            {'key': 'count', 'label': 'Count', 'type': 'number', 'integer': True, 'default': 5}
        ]
        # Initial save
        saved = save_settings(config_path, 'gopass', fields, {'store': 'work', 'count': 10}, {})
        assert saved == {'store': 'work', 'count': 10}

        # Subsequent save with matching expected
        saved2 = save_settings(config_path, 'gopass', fields, {'store': 'personal', 'count': 10}, {'store': 'work', 'count': 10})
        assert saved2 == {'store': 'personal', 'count': 10}

        # Conflicting expected triggers ValueError
        try:
            save_settings(config_path, 'gopass', fields, {'store': 'other'}, {'store': 'old_wrong'})
            assert False, 'Expected ValueError on conflict'
        except ValueError as err:
            assert 'changed elsewhere' in str(err)


if __name__ == '__main__':
    test_settings_fields()
    test_form_binding()
    test_save_settings_atomic()
    print('All plugin settings UI and store checks PASSED!')
