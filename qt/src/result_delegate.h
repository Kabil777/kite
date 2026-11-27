#pragma once

#include "kite_models.h"
#include "kite_theme.h"
#include "result_model.h"
#include <QStyledItemDelegate>

class ResultDelegate : public QStyledItemDelegate {
    Q_OBJECT
public:
    explicit ResultDelegate(const KiteTheme &theme, ThumbnailCache *thumbs, QObject *parent = nullptr);

    void setTheme(const KiteTheme &theme) { m_theme = theme; }
    void setViewMode(ViewMode mode, int gridColumns, int viewportWidth);

    QSize sizeHint(const QStyleOptionViewItem &option, const QModelIndex &index) const override;
    void paint(QPainter *painter, const QStyleOptionViewItem &option, const QModelIndex &index) const override;

private:
    void paintMathCard(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const;
    void paintEmojiTile(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const;
    void paintGalleryCard(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const;
    void paintClipboardRow(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const;
    void paintStandardRow(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const;

    KiteTheme m_theme;
    ThumbnailCache *m_thumbs = nullptr;
    ViewMode m_mode = ViewMode::List;
    int m_gridColumns = 8;
    int m_viewportWidth = 720;
};
