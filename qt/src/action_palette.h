#pragma once

#include "kite_models.h"
#include "kite_theme.h"
#include <QAbstractListModel>
#include <QFrame>
#include <QLineEdit>
#include <QListView>
#include <QStyledItemDelegate>

class ActionListModel : public QAbstractListModel {
    Q_OBJECT
public:
    enum Roles { EntryRole = Qt::UserRole + 1 };
    explicit ActionListModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    Qt::ItemFlags flags(const QModelIndex &index) const override;

    void setEntries(QVector<KiteActionEntry> entries);
    const KiteActionEntry *entryAt(int row) const;
    int firstSelectable() const;
    int nextSelectable(int current, int delta) const;

private:
    QVector<KiteActionEntry> m_entries;
};

class ActionDelegate : public QStyledItemDelegate {
    Q_OBJECT
public:
    explicit ActionDelegate(const KiteTheme &theme, QObject *parent = nullptr);
    void setTheme(const KiteTheme &theme) { m_theme = theme; }

    QSize sizeHint(const QStyleOptionViewItem &option, const QModelIndex &index) const override;
    void paint(QPainter *painter, const QStyleOptionViewItem &option, const QModelIndex &index) const override;

private:
    KiteTheme m_theme;
};

class ActionPalette : public QFrame {
    Q_OBJECT
public:
    explicit ActionPalette(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void openMenu(const QVector<KiteActionEntry> &entries);
    void closeMenu();
    bool isOpen() const { return isVisible(); }
    void repositionInParent();

signals:
    void actionTriggered(const QString &actionId);
    void closed();

protected:
    bool eventFilter(QObject *obj, QEvent *ev) override;
    void paintEvent(QPaintEvent *ev) override;

private:
    void applyFilter(const QString &query);
    void activateCurrent();

    KiteTheme m_theme;
    QVector<KiteActionEntry> m_allEntries;
    ActionListModel *m_model = nullptr;
    ActionDelegate *m_delegate = nullptr;
    QListView *m_list = nullptr;
    QLineEdit *m_search = nullptr;
    QWidget *m_divider = nullptr;
};
