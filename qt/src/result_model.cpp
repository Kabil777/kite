#include "result_model.h"

#include <QImage>
#include <QImageReader>
#include <QMetaObject>
#include <QPointer>
#include <QThreadPool>

ThumbnailCache::ThumbnailCache(QObject *parent)
    : QObject(parent)
{
}

void ThumbnailCache::clear()
{
    ++m_generation;
    m_cache.clear();
    m_pending.clear();
}

QPixmap ThumbnailCache::getOrRequest(const QString &path, int targetW, int targetH)
{
    if (path.isEmpty()) {
        return {};
    }
    const int reqW = std::max(targetW * 2, 320);
    const int reqH = std::max(targetH * 2, 200);
    const QString key = QStringLiteral("%1@%2x%3").arg(path).arg(reqW).arg(reqH);
    auto it = m_cache.constFind(key);
    if (it != m_cache.constEnd()) {
        return *it;
    }
    if (m_pending.contains(key)) {
        return {};
    }
    m_pending.insert(key);

    const quint64 gen = m_generation;
    QPointer<ThumbnailCache> self(this);
    QThreadPool::globalInstance()->start([self, path, key, reqW, reqH, gen]() {
        QImageReader reader(path);
        reader.setAutoTransform(true);
        const QSize orig = reader.size();
        const int decodeW = reqW * 2;
        const int decodeH = reqH * 2;
        if (orig.isValid() && orig.width() > decodeW && orig.height() > decodeH) {
            reader.setScaledSize(orig.scaled(decodeW, decodeH, Qt::KeepAspectRatioByExpanding));
        }
        QImage img = reader.read();
        if (!img.isNull() && (img.width() > reqW || img.height() > reqH)) {
            QSize finalSz = img.size().scaled(reqW, reqH, Qt::KeepAspectRatio);
            if (finalSz.width() < img.width() && finalSz.height() < img.height()) {
                img = img.scaled(finalSz, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
            }
        }
        QMetaObject::invokeMethod(
            self,
            [self, path, key, img = std::move(img), gen]() mutable {
                if (!self || self->m_generation != gen) return;
                self->m_pending.remove(key);
                if (!img.isNull()) {
                    self->m_cache.insert(key, QPixmap::fromImage(std::move(img)));
                    emit self->thumbnailReady(path);
                }
            },
            Qt::QueuedConnection);
    });
    return {};
}

ResultModel::ResultModel(QObject *parent)
    : QAbstractListModel(parent)
{
}

int ResultModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : m_items.size();
}

QVariant ResultModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_items.size()) {
        return {};
    }
    const auto &item = m_items.at(index.row());
    if (role == Qt::DisplayRole) return item.title;
    if (role == IsHeaderRole) return item.isHeader;
    if (role == ItemRole) return QVariant::fromValue(item);
    return {};
}

Qt::ItemFlags ResultModel::flags(const QModelIndex &index) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_items.size()) {
        return Qt::NoItemFlags;
    }
    if (m_items.at(index.row()).isHeader) {
        return Qt::NoItemFlags;
    }
    return Qt::ItemIsEnabled | Qt::ItemIsSelectable;
}

void ResultModel::setItems(QVector<KiteResultItem> items)
{
    beginResetModel();
    m_items = std::move(items);
    endResetModel();
}

const KiteResultItem *ResultModel::itemAt(int row) const
{
    if (row < 0 || row >= m_items.size()) return nullptr;
    return &m_items.at(row);
}

int ResultModel::firstSelectableRow() const
{
    for (int i = 0; i < m_items.size(); ++i) {
        if (!m_items.at(i).isHeader) return i;
    }
    return -1;
}

int ResultModel::nextSelectableRow(int currentRow, int delta) const
{
    if (m_items.isEmpty()) return -1;
    int idx = currentRow;
    for (int step = 0; step < m_items.size(); ++step) {
        idx += (delta >= 0 ? 1 : -1);
        if (idx < 0 || idx >= m_items.size()) return currentRow;
        if (!m_items.at(idx).isHeader) return idx;
    }
    return currentRow;
}

Q_DECLARE_METATYPE(KiteResultItem)
