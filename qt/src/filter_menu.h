#pragma once

#include "kite_theme.h"
#include <QAbstractListModel>
#include <QFrame>
#include <QListView>
#include <QStyledItemDelegate>
#include <QVector>

struct KiteCore;

struct KiteFilterOption {
    int index = 0;
    QString label;
    QString glyph;
};

class FilterOptionModel : public QAbstractListModel {
    Q_OBJECT
public:
    enum Roles {
        OptionRole = Qt::UserRole + 1,
        ActiveRole,
    };
    explicit FilterOptionModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    Qt::ItemFlags flags(const QModelIndex &index) const override;

    void setOptions(QVector<KiteFilterOption> options, int activeIdx);
    const KiteFilterOption *optionAt(int row) const;
    int activeIndex() const { return m_activeIdx; }

private:
    QVector<KiteFilterOption> m_options;
    int m_activeIdx = 0;
};

class FilterOptionDelegate : public QStyledItemDelegate {
    Q_OBJECT
public:
    explicit FilterOptionDelegate(const KiteTheme &theme, QObject *parent = nullptr);
    void setTheme(const KiteTheme &theme) { m_theme = theme; }

    QSize sizeHint(const QStyleOptionViewItem &option, const QModelIndex &index) const override;
    void paint(QPainter *painter, const QStyleOptionViewItem &option, const QModelIndex &index) const override;

private:
    KiteTheme m_theme;
};

class FilterMenu : public QFrame {
    Q_OBJECT
public:
    explicit FilterMenu(const KiteTheme &theme, QWidget *parent = nullptr);

    void setCore(KiteCore *core) { m_core = core; }
    void applyTheme(const KiteTheme &theme);
    void openMenu(const QVector<KiteFilterOption> &options, int activeIdx, const QRect &anchorRectInParent);
    void closeMenu();
    bool isOpen() const { return isVisible(); }
    void repositionInParent();

    int highlightedRow() const;
    int rowCount() const { return m_model->rowCount(); }
    bool handleNavigationKey(QKeyEvent *ev);

signals:
    void optionSelected(int index);
    void closed();

protected:
    bool eventFilter(QObject *obj, QEvent *ev) override;
    void keyPressEvent(QKeyEvent *ev) override;
    void paintEvent(QPaintEvent *ev) override;

private:
    void moveHighlight(int delta);
    void setHighlightRow(int row);
    void confirmCurrent();

    KiteTheme m_theme;
    QRect m_anchorRect;
    FilterOptionModel *m_model = nullptr;
    FilterOptionDelegate *m_delegate = nullptr;
    QListView *m_list = nullptr;
    KiteCore *m_core = nullptr;
    bool m_pendingG = false;
};
