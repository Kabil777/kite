"""Native settings editors generated only from the plugin's declarative contract."""
from html import escape
from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QColor
from PySide6.QtWidgets import (QCheckBox, QColorDialog, QComboBox, QDoubleSpinBox, QFileDialog, QFrame,
                               QHBoxLayout, QLabel, QLineEdit, QListWidget, QPushButton, QSizePolicy,
                               QVBoxLayout, QWidget)
from ..plugin_settings import default, value, validate_values
from .controls import Button, TextInput


def _format_hex_color(text, fallback='000000ff'):
    raw = (text or '').lstrip('#').strip()
    if not raw:
        raw = fallback.lstrip('#')
    if len(raw) == 6:
        raw += 'ff'
    return raw[:8] if len(raw) >= 8 else '000000ff'


class SettingsFields(QWidget):
    changed = Signal()

    def __init__(self, fields, values, parent=None, compact=False):
        super().__init__(parent)
        self.fields = fields
        self.editors = {}
        self.inherit = {}
        self.invalid = {}
        self.list_entries = {}
        self.color_swatches = {}

        self.cfg = getattr(self.window(), 'cfg', None) or {}
        colors = self.cfg.get('colors', {
            'background': '#232428', 'search': '#2a2b30', 'selected': '#373940',
            'text': '#f1f2f5', 'muted': '#a1a4af', 'border': '#41434b', 'accent': '#3584e4'
        })
        border_col = colors.get('border', '#41434b')
        search_col = colors.get('search', '#2a2b30')
        text_col = colors.get('text', '#f1f2f5')
        muted_col = colors.get('muted', '#a1a4af')
        accent_col = colors.get('accent', '#3584e4')
        bg_col = colors.get('background', '#232428')
        selected_col = colors.get('selected', '#373940')

        self.setObjectName('pluginSettingsFields')
        self.setStyleSheet(f"""
            QWidget#pluginSettingsFields {{ background: {bg_col}; }}
            QDoubleSpinBox, QComboBox {{
                background: {search_col};
                color: {text_col};
                border: 1px solid {border_col};
                border-radius: 4px;
                padding: 4px 8px;
                min-height: 24px;
            }}
            QDoubleSpinBox:focus, QComboBox:focus {{
                border-color: {accent_col};
            }}
            QDoubleSpinBox:disabled, QComboBox:disabled {{
                color: {muted_col};
            }}
            QListWidget {{
                background: {search_col};
                color: {text_col};
                border: 1px solid {border_col};
                border-radius: 4px;
                padding: 4px;
            }}
            QListWidget::item {{
                padding: 4px 6px;
                border-radius: 3px;
            }}
            QListWidget::item:selected {{
                background: {selected_col};
                color: {text_col};
            }}
            QCheckBox {{
                color: {text_col};
                font-size: 12px;
                spacing: 6px;
            }}
            QCheckBox::indicator {{
                width: 15px;
                height: 15px;
                border-radius: 3px;
                border: 1px solid {border_col};
                background: {search_col};
            }}
            QCheckBox::indicator:checked {{
                background: {accent_col};
                border-color: {accent_col};
            }}
            QComboBox QAbstractItemView {{
                background: {search_col};
                color: {text_col};
                selection-background-color: {selected_col};
                border: 1px solid {border_col};
                border-radius: 4px;
                padding: 4px;
            }}
        """)

        base_layout = QHBoxLayout(self) if compact else QVBoxLayout(self)
        base_layout.setContentsMargins(0, 0, 0, 0)
        base_layout.setSpacing(10 if not compact else 6)

        if compact:
            # Compact view for side panels (e.g. catalog detail options)
            for field in fields:
                cell = QWidget()
                base_layout.addWidget(cell, 1)
                layout = QVBoxLayout(cell)
                layout.setContentsMargins(0, 0, 0, 0)
                layout.setSpacing(3)

                key = field['key']
                current, error = self._resolve_current(field, values)
                label = QLabel(field['label'])
                label.setTextFormat(Qt.TextFormat.PlainText)
                label.setStyleSheet(f"font-size: 11px; font-weight: 600; color: {muted_col};")
                layout.addWidget(label)

                editor, row_widget = self._create_editor(field, current, compact=True)
                layout.addWidget(row_widget)
                self._setup_field_events(field, editor, row_widget, current, error, compact=True, layout=layout)
        else:
            # Full structured settings layout with grouped cards
            std_fields = [f for f in fields if not f.get('advanced')]
            adv_fields = [f for f in fields if f.get('advanced')]

            self._render_field_groups(std_fields, values, base_layout, colors, compact=False)

            if adv_fields:
                adv_widget = QWidget()
                adv_layout = QVBoxLayout(adv_widget)
                adv_layout.setContentsMargins(0, 4, 0, 0)
                adv_layout.setSpacing(10)
                adv_widget.hide()

                self._render_field_groups(adv_fields, values, adv_layout, colors, compact=False)

                adv_toggle = QPushButton('▸ Advanced options')
                adv_toggle.setCursor(Qt.CursorShape.PointingHandCursor)
                adv_toggle.setStyleSheet(f"""
                    QPushButton {{
                        background: transparent;
                        color: {accent_col};
                        border: none;
                        font-size: 12px;
                        font-weight: 600;
                        text-align: left;
                        padding: 8px 4px;
                    }}
                    QPushButton:hover {{
                        color: {text_col};
                    }}
                """)
                def on_toggle_adv(checked=False, w=adv_widget, btn=adv_toggle):
                    visible = not w.isVisible()
                    w.setVisible(visible)
                    btn.setText('▾ Advanced options' if visible else '▸ Advanced options')
                adv_toggle.clicked.connect(on_toggle_adv)

                base_layout.addWidget(adv_toggle)
                base_layout.addWidget(adv_widget)

            base_layout.addStretch(1)

    def _resolve_current(self, field, values):
        key = field['key']
        current = values.get(key, default(field))
        error = ''
        try:
            current = value(field, current)
        except ValueError as exception:
            error = str(exception)
        return current, error

    def _create_editor(self, field, current, compact=False):
        key, kind = field['key'], field['type']
        row = QWidget()
        horizontal = QHBoxLayout(row)
        horizontal.setContentsMargins(0, 0, 0, 0)
        horizontal.setSpacing(6)

        config = self.cfg if hasattr(self, 'cfg') and self.cfg else getattr(self.window(), 'cfg', {})
        if not config:
            config = {
                'colors': {'background': '#232428', 'search': '#2a2b30', 'selected': '#373940',
                           'text': '#f1f2f5', 'muted': '#a1a4af', 'border': '#41434b', 'accent': '#3584e4'},
                'results': {'font_family': 'Sans', 'font_size': 14}
            }
        elif 'results' not in config:
            config = {**config, 'results': {'font_family': 'Sans', 'font_size': 14}}

        if kind.endswith('_list'):
            editor = QListWidget()
            editor.setMaximumHeight(110)
            for item in current if isinstance(current, list) else []:
                editor.addItem(item)
                editor.item(editor.count() - 1).setFlags(editor.item(editor.count() - 1).flags() | Qt.ItemFlag.ItemIsEditable)
            editor.itemChanged.connect(lambda *_, k=key: (self.invalid.pop(k, None), self.changed.emit()))

            entry = TextInput('', field.get('placeholder', 'Add path or item and press Enter'), False, config)
            entry.setProperty('kite_no_submit', True)
            entry.setFixedHeight(34)

            add = Button('Add', config)
            add.setFixedHeight(34)
            add.setMinimumWidth(64)

            remove = Button('Remove', config)
            remove.setFixedHeight(34)
            remove.setMinimumWidth(76)

            def append(e=editor, text=entry, data=field):
                candidate = text.text().strip()
                if candidate and e.count() < data.get('max_items', 16):
                    e.addItem(candidate)
                    e.item(e.count() - 1).setFlags(e.item(e.count() - 1).flags() | Qt.ItemFlag.ItemIsEditable)
                    text.clear()
                    self.invalid.pop(data['key'], None)
                    if data['key'] in self.inherit and self.inherit[data['key']].isChecked():
                        self.inherit[data['key']].setChecked(False)
                    self.changed.emit()

            entry.returnPressed.connect(lambda callback=append: callback())
            self.list_entries[key] = (entry, append)
            add.clicked.connect(lambda _=False, callback=append: callback())
            remove.clicked.connect(lambda _=False, e=editor, k=key: (e.takeItem(e.currentRow()), self.invalid.pop(k, None), self.changed.emit()))

            box = QVBoxLayout()
            box.setContentsMargins(0, 0, 0, 0)
            box.setSpacing(6)
            box.addWidget(editor)

            controls = QHBoxLayout()
            controls.setContentsMargins(0, 0, 0, 0)
            controls.setSpacing(6)

            if kind != 'string_list':
                browse = Button('Browse…', config)
                browse.setFixedHeight(34)
                browse.setMinimumWidth(80)
                browse.setToolTip('Browse filesystem')
                def pick(e=editor, data=field):
                    paths = ([QFileDialog.getExistingDirectory(self, data['label'])] if data['type'] == 'directory_list' else
                             QFileDialog.getOpenFileNames(self, data['label'])[0])
                    for path in paths:
                        if path and e.count() < data.get('max_items', 16):
                            e.addItem(path)
                            e.item(e.count() - 1).setFlags(e.item(e.count() - 1).flags() | Qt.ItemFlag.ItemIsEditable)
                            self.invalid.pop(data['key'], None)
                            if data['key'] in self.inherit and self.inherit[data['key']].isChecked():
                                self.inherit[data['key']].setChecked(False)
                            self.changed.emit()
                browse.clicked.connect(lambda _=False, callback=pick: callback())
                controls.addWidget(browse)

            controls.addWidget(entry, 1)
            controls.addWidget(add)
            controls.addWidget(remove)

            reset = Button('Clear', config)
            reset.setFixedHeight(34)
            reset.setMinimumWidth(64)
            reset.clicked.connect(lambda _=False, e=editor, k=key: (self.invalid.pop(k, None), e.clear(), self.changed.emit()))
            controls.addWidget(reset)

            box.addLayout(controls)
            horizontal.addLayout(box, 1)
        elif kind == 'boolean':
            editor = QCheckBox('Enabled')
            editor.setChecked(current is True)
            editor.toggled.connect(self.changed)
            horizontal.addWidget(editor)
        elif kind == 'number':
            editor = QDoubleSpinBox()
            editor.setRange(field.get('min', -1e9), field.get('max', 1e9))
            editor.setDecimals(0 if field.get('integer') else field.get('decimals', 3))
            editor.setSingleStep(field.get('step', 1))
            editor.setValue(current if type(current) in (int, float) else 0)
            editor.valueChanged.connect(self.changed)
            horizontal.addWidget(editor)
        elif kind == 'choice':
            editor = QComboBox()
            editor.addItems(field['options'])
            editor.setPlaceholderText('Default')
            if current is None:
                editor.setCurrentIndex(-1)
            else:
                editor.setCurrentText(current if isinstance(current, str) else field['options'][0])
            editor.currentTextChanged.connect(self.changed)
            horizontal.addWidget(editor)
        else:
            editor = TextInput(current if isinstance(current, str) else '', field.get('placeholder', ''), False, config)
            editor.setMaxLength(field.get('max_length', 1024))
            editor.setFixedHeight(34)
            editor.textEdited.connect(self.changed)

            if kind == 'color':
                swatch = QFrame()
                swatch.setFixedSize(26, 26)
                hex_init = _format_hex_color(editor.text(), field.get('default') or '000000ff')
                border_c = config.get('colors', {}).get('border', '#41434b')
                swatch.setStyleSheet(f"border-radius: 4px; border: 1px solid {border_c}; background-color: #{hex_init[:6]};")
                self.color_swatches[key] = swatch

                def update_swatch(txt, sw=swatch, fld=field, bc=border_c):
                    c = _format_hex_color(txt, fld.get('default') or '000000ff')
                    sw.setStyleSheet(f"border-radius: 4px; border: 1px solid {bc}; background-color: #{c[:6]};")
                editor.textChanged.connect(update_swatch)
                horizontal.addWidget(swatch)

            horizontal.addWidget(editor, 1)

            if kind in ('directory', 'file', 'color'):
                browse = Button('Choose…' if kind == 'color' else 'Browse…', config)
                browse.setFixedHeight(34)
                browse.setMinimumWidth(80)
                def choose(e=editor, data=field):
                    if data['type'] == 'color':
                        raw = e.text().lstrip('#')
                        if not raw:
                            raw = (data.get('default') or '000000ff').lstrip('#')
                        initial = '#' + (raw[-2:] + raw[:-2] if len(raw) == 8 else raw)
                        color = QColorDialog.getColor(QColor(initial), self,
                                                      options=QColorDialog.ColorDialogOption.ShowAlphaChannel)
                        path = f'{color.red():02x}{color.green():02x}{color.blue():02x}{color.alpha():02x}' if color.isValid() else ''
                    elif data['type'] == 'directory':
                        path = QFileDialog.getExistingDirectory(self, data['label'])
                    else:
                        path = QFileDialog.getOpenFileName(self, data['label'])[0]
                    if path:
                        e.setText(path)
                        if data['key'] in self.inherit and self.inherit[data['key']].isChecked():
                            self.inherit[data['key']].setChecked(False)
                        self.changed.emit()
                browse.clicked.connect(lambda _=False, callback=choose: callback())
                horizontal.addWidget(browse)

        editor.setObjectName('config-' + key)
        editor.setAccessibleName(field['label'])
        editor.setToolTip('<qt>' + escape(field.get('help', '')) + '</qt>')
        self.editors[key] = editor
        return editor, row

    def _setup_field_events(self, field, editor, row, current, error, compact, layout):
        key = field['key']
        kind = field['type']

        if field.get('optional'):
            inherited = QCheckBox('Default')
            inherited.setChecked(current is None)
            row.setEnabled(current is not None)

            def on_inherit_toggled(checked, ed=editor, fld=field, target=row):
                target.setEnabled(not checked)
                k = fld['type']
                if checked:
                    if k == 'choice':
                        ed.setCurrentIndex(-1)
                    elif k == 'color' and fld.get('default') is None:
                        ed.setText('')
                else:
                    if k == 'choice' and ed.currentIndex() < 0:
                        deflt = fld.get('default')
                        idx = fld['options'].index(deflt) if deflt in fld['options'] else 0
                        ed.setCurrentIndex(idx)
                    elif k == 'color' and not ed.text():
                        ed.setText(fld.get('default') or '000000ff')
                    elif k == 'number' and fld.get('default') is not None:
                        ed.setValue(fld['default'])

            inherited.toggled.connect(on_inherit_toggled)
            inherited.toggled.connect(self.changed)
            self.inherit[key] = inherited
            inherited.toggled.connect(lambda *_, k=key: self.invalid.pop(k, None))

            if compact:
                layout.addWidget(inherited)
            else:
                row.layout().addWidget(inherited)

        if error:
            self.invalid[key] = error
            if not kind.endswith('_list'):
                signal = (editor.toggled if kind == 'boolean' else editor.valueChanged if kind == 'number' else
                          editor.currentTextChanged if kind == 'choice' else editor.textEdited)
                signal.connect(lambda *_, k=key: self.invalid.pop(k, None))

    def _render_field_groups(self, fields_subset, values, target_layout, colors, compact=False):
        if not fields_subset:
            return

        border_col = colors.get('border', '#41434b')
        search_col = colors.get('search', '#2a2b30')
        text_col = colors.get('text', '#f1f2f5')
        muted_col = colors.get('muted', '#a1a4af')

        groups = {}
        for fld in fields_subset:
            grp = fld.get('group') or 'General'
            groups.setdefault(grp, []).append(fld)

        for group_name, grp_fields in groups.items():
            header = QLabel(group_name.upper())
            header.setStyleSheet(f"""
                QLabel {{
                    font-size: 11px;
                    font-weight: 700;
                    color: {muted_col};
                    letter-spacing: 0.6px;
                    margin-top: 6px;
                    margin-bottom: 2px;
                }}
            """)
            target_layout.addWidget(header)

            card = QFrame()
            card.setStyleSheet(f"""
                QFrame {{
                    background: {search_col};
                    border: 1px solid {border_col};
                    border-radius: 6px;
                }}
            """)
            card_layout = QVBoxLayout(card)
            card_layout.setContentsMargins(14, 10, 14, 10)
            card_layout.setSpacing(10)

            for i, field in enumerate(grp_fields):
                current, error = self._resolve_current(field, values)
                kind = field['type']

                if kind.endswith('_list'):
                    item_box = QVBoxLayout()
                    item_box.setContentsMargins(0, 0, 0, 0)
                    item_box.setSpacing(4)

                    label = QLabel(field['label'])
                    label.setTextFormat(Qt.TextFormat.PlainText)
                    label.setStyleSheet(f"font-size: 13px; font-weight: 600; color: {text_col};")
                    item_box.addWidget(label)

                    if field.get('help'):
                        help_text = QLabel(field['help'])
                        help_text.setWordWrap(True)
                        help_text.setStyleSheet(f"font-size: 11px; color: {muted_col}; line-height: 1.3;")
                        item_box.addWidget(help_text)

                    editor, row_widget = self._create_editor(field, current, compact=False)
                    item_box.addWidget(row_widget)
                    self._setup_field_events(field, editor, row_widget, current, error, compact=False, layout=item_box)

                    card_layout.addLayout(item_box)
                else:
                    row_container = QWidget()
                    row_layout = QHBoxLayout(row_container)
                    row_layout.setContentsMargins(0, 0, 0, 0)
                    row_layout.setSpacing(16)

                    info_box = QVBoxLayout()
                    info_box.setContentsMargins(0, 0, 0, 0)
                    info_box.setSpacing(2)

                    label = QLabel(field['label'])
                    label.setTextFormat(Qt.TextFormat.PlainText)
                    label.setStyleSheet(f"font-size: 13px; font-weight: 600; color: {text_col};")
                    info_box.addWidget(label)

                    if error or field.get('help'):
                        desc_text = QLabel(error or field['help'])
                        desc_text.setWordWrap(True)
                        desc_text.setMaximumWidth(380)
                        desc_color = '#e89b9b' if error else muted_col
                        desc_text.setStyleSheet(f"font-size: 11px; color: {desc_color};")
                        info_box.addWidget(desc_text)

                    row_layout.addLayout(info_box, 1)

                    editor, row_widget = self._create_editor(field, current, compact=False)
                    self._setup_field_events(field, editor, row_widget, current, error, compact=False, layout=row_layout)
                    row_layout.addWidget(row_widget, 0, Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)

                    card_layout.addWidget(row_container)

                if i < len(grp_fields) - 1:
                    divider = QFrame()
                    divider.setFixedHeight(1)
                    divider.setStyleSheet(f"background: {border_col}; margin: 2px 0;")
                    card_layout.addWidget(divider)

            target_layout.addWidget(card)

    def values(self):
        if self.invalid:
            raise ValueError(next(iter(self.invalid.values())))
        values = {}
        for field in self.fields:
            key, kind = field['key'], field['type']
            editor = self.editors[key]
            if key in self.inherit and self.inherit[key].isChecked():
                data = None
            elif kind.endswith('_list'):
                if key in self.list_entries:
                    ent, app = self.list_entries[key]
                    if ent.text().strip():
                        app()
                data = [editor.item(index).text() for index in range(editor.count())]
            elif kind == 'number':
                val = editor.value()
                data = int(round(val)) if field.get('integer') else val
            elif kind == 'boolean':
                data = editor.isChecked()
            elif kind == 'choice':
                data = editor.currentText()
                if not data and field.get('options'):
                    data = field.get('default') or field['options'][0]
            else:
                data = editor.text()
            values[key] = data
        return validate_values(self.fields, values)
