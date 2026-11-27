#pragma once

#include "kite_models.h"
#include <QAbstractListModel>
#include <QHash>
#include <QObject>
#include <QPixmap>
#include <QSet>

class ThumbnailCache : public QObject {
    Q_OBJECT
public:
    explicit ThumbnailCache(QObject *parent = nullptr);

    QPixmap getOrRequest(const QString &path, int targetW, int targetH);
    void clear();

signals:
    void thumbnailReady(const QString &path);

private:
    QHash<QString, QPixmap> m_cache;
    QSet<QString> m_pending;
    quint64 m_generation = 0;
};

class ResultModel : public QAbstractListModel {
    Q_OBJECT
public:
    enum Roles {
        ItemRole = Qt::UserRole + 1,
        IsHeaderRole,
    };

    explicit ResultModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    Qt::ItemFlags flags(const QModelIndex &index) const override;

    void setItems(QVector<KiteResultItem> items);
    const QVector<KiteResultItem> &items() const { return m_items; }
    const KiteResultItem *itemAt(int row) const;
    int firstSelectableRow() const;
    int nextSelectableRow(int currentRow, int delta) const;

private:
    QVector<KiteResultItem> m_items;
};
