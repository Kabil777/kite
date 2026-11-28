#pragma once

#include "kite_theme.h"
#include <QComboBox>
#include <QElapsedTimer>
#include <QLabel>
#include <QLineEdit>
#include <QTimer>
#include <QWidget>
#include <functional>

class KiteLineEditStyle;

class KiteLineEdit : public QLineEdit {
    Q_OBJECT
public:
    explicit KiteLineEdit(QWidget *parent = nullptr);

    void setTheme(const KiteTheme &theme);
    void setKeyInterceptor(std::function<bool(QKeyEvent *)> cb);
    void setCursorVisualMode(const QString &cursorStyle, const QColor &accent, const QColor &textCol, const QColor &bgCol);

protected:
    bool event(QEvent *ev) override;
    void keyPressEvent(QKeyEvent *ev) override;
    void paintEvent(QPaintEvent *ev) override;

private:
    KiteLineEditStyle *m_style = nullptr;
    std::function<bool(QKeyEvent *)> m_keyInterceptor;
    QString m_cursorStyle = QStringLiteral("caret");
    QColor m_accent{QStringLiteral("#8fb9ff")};
    QColor m_textCol{QStringLiteral("#f1f2f5")};
    QColor m_bgCol{QStringLiteral("#1b1c20")};
};

class SearchLeadButton : public QWidget {
    Q_OBJECT
public:
    explicit SearchLeadButton(QWidget *parent = nullptr);
    void setIconState(const QString &glyph, const QFont &font, const QColor &color, bool interactive, const QColor &hoverBg, const QColor &hoverFg);

signals:
    void clicked();

protected:
    void paintEvent(QPaintEvent *ev) override;
    void enterEvent(QEnterEvent *ev) override;
    void leaveEvent(QEvent *ev) override;
    void mousePressEvent(QMouseEvent *ev) override;

private:
    QString m_glyph;
    QFont m_font;
    QColor m_color;
    QColor m_hoverBg;
    QColor m_hoverFg;
    bool m_interactive = false;
    bool m_hovered = false;
};

class FilterButton : public QWidget {
    Q_OBJECT
public:
    explicit FilterButton(QWidget *parent = nullptr);

    void setState(const QString &label, const QFont &textFont, const QColor &textCol,
                  const QColor &mutedCol, const QColor &accentCol, bool menuOpen);
    void setMenuOpen(bool open);
    bool isMenuOpen() const { return m_menuOpen; }
    QSize sizeHint() const override;

signals:
    void clicked();

protected:
    void paintEvent(QPaintEvent *ev) override;
    void enterEvent(QEnterEvent *ev) override;
    void leaveEvent(QEvent *ev) override;
    void mousePressEvent(QMouseEvent *ev) override;

private:
    QString m_label;
    QFont m_font;
    QColor m_textCol;
    QColor m_mutedCol;
    QColor m_accentCol;
    bool m_hovered = false;
    bool m_menuOpen = false;
};

class SearchBar : public QWidget {
    Q_OBJECT
public:
    explicit SearchBar(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void setBackMode(bool isStage, bool isDetail = false);
    void setEditable(bool editable);
    void setPlaceholder(const QString &text);
    void setFilterVisible(bool visible, int index = 0);
    void setFilterLabel(const QString &label);
    void setFilterMenuOpen(bool open);
    bool isFilterVisible() const { return m_filterBtn && m_filterBtn->isVisible(); }
    void setLoading(bool loading);

    QString text() const { return m_entry->text(); }
    int cursorPosition() const;
    void setText(const QString &text) { m_entry->setText(text); }
    void applyInputState(const QString &mode, const QString &cursorStyle, int cursorPos, int selStart, int selEnd);
    void clearSelection();
    void grabEntryFocus() { m_entry->setFocus(); }

    KiteLineEdit *entry() const { return m_entry; }
    FilterButton *filterButton() const { return m_filterBtn; }

signals:
    void backClicked();
    void textEditedByUser(const QString &text);
    void filterClicked();

protected:
    void paintEvent(QPaintEvent *ev) override;

private:
    KiteTheme m_theme;
    SearchLeadButton *m_leadBtn = nullptr;
    KiteLineEdit *m_entry = nullptr;
    FilterButton *m_filterBtn = nullptr;
    QTimer *m_animTimer = nullptr;
    QElapsedTimer m_animClock;
    QString m_filterLabel = QStringLiteral("All Types");
    bool m_isStage = false;
    bool m_isDetail = false;
    bool m_loading = false;
    qreal m_progressPhase = 0.0;
};
