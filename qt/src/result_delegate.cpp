#include "result_delegate.h"

#include <QFontMetrics>
#include <QPainter>
#include <QPainterPath>
#include <algorithm>

ResultDelegate::ResultDelegate(const KiteTheme &theme, ThumbnailCache *thumbs, QObject *parent)
    : QStyledItemDelegate(parent), m_theme(theme), m_thumbs(thumbs)
{
}

void ResultDelegate::setSurface(const KiteSurfaceConfig &surface, int gridColumns, int viewportWidth, int viewportHeight)
{
    m_surface = surface;
    m_gridColumns = std::max(1, surface.columns > 0 ? surface.columns : gridColumns);
    m_viewportWidth = std::max(200, viewportWidth);
    m_viewportHeight = std::max(120, viewportHeight);
}

QSize ResultDelegate::stripCardSize() const
{
    const int maxCardW = std::max(180, m_viewportWidth - 24);
    const int maxCardH = std::max(140, m_viewportHeight - 16);
    const int cardH = m_surface.cardHeight > 0 ? std::min(m_surface.cardHeight, maxCardH) : maxCardH;
    const int defaultW = std::clamp(int(cardH * 1.32), 260, std::max(260, m_viewportWidth - 96));
    const int cardW = m_surface.cardWidth > 0 ? std::min(m_surface.cardWidth, maxCardW) : std::min(defaultW, maxCardW);
    return {cardW, cardH};
}

QSize ResultDelegate::sizeHint(const QStyleOptionViewItem &option, const QModelIndex &index) const
{
    Q_UNUSED(option);
    const auto item = index.data(ResultModel::ItemRole).value<KiteResultItem>();

    if (m_surface.viewMode == ViewMode::EmojiGrid) {
        const int cell = std::max(56, (m_viewportWidth - 16) / m_gridColumns);
        return {cell, cell};
    }
    if (m_surface.viewMode == ViewMode::GalleryStrip) {
        return stripCardSize();
    }
    if (m_surface.viewMode == ViewMode::GalleryGrid) {
        if (m_surface.cardWidth > 0 && m_surface.cardHeight > 0) {
            return {m_surface.cardWidth, m_surface.cardHeight};
        }
        const int cols = m_surface.columns > 0
            ? std::clamp(m_surface.columns, 1, 12)
            : std::clamp(m_viewportWidth / 210, 2, 5);
        const int cardW = m_surface.cardWidth > 0 ? m_surface.cardWidth : std::max(140, (m_viewportWidth - 16) / cols);
        const int cardH = m_surface.cardHeight > 0 ? m_surface.cardHeight : int(cardW * 0.70);
        return {cardW, cardH};
    }
    if (item.isHeader) {
        return {0, 32};
    }
    if ((item.actionType == QLatin1String("copy") || item.id == QLatin1String("math")) && !item.expression.isEmpty()) {
        return {0, 122};
    }
    if (item.actionType == QLatin1String("clip")) {
        return {0, 56};
    }
    return {0, m_theme.rowHeight + m_theme.resGap};
}

void ResultDelegate::paint(QPainter *painter, const QStyleOptionViewItem &option, const QModelIndex &index) const
{
    const auto item = index.data(ResultModel::ItemRole).value<KiteResultItem>();
    const bool selected = option.state.testFlag(QStyle::State_Selected);
    const bool hovered = option.state.testFlag(QStyle::State_MouseOver);

    painter->save();
    painter->setRenderHint(QPainter::Antialiasing, true);

    if (m_surface.viewMode == ViewMode::EmojiGrid) {
        paintEmojiTile(painter, option.rect, item, selected, hovered);
        painter->restore();
        return;
    }
    if (m_surface.viewMode == ViewMode::GalleryGrid || m_surface.viewMode == ViewMode::GalleryStrip) {
        paintGalleryCard(painter, option.rect, item, selected, hovered);
        painter->restore();
        return;
    }

    if (item.isHeader) {
        painter->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Bold));
        painter->setPen(KiteTheme::withAlpha(m_theme.text, 0.62));
        const QRect r = option.rect.adjusted(12, 0, -12, -6);
        painter->drawText(r, Qt::AlignLeft | Qt::AlignBottom, item.title);
        painter->restore();
        return;
    }

    if ((item.actionType == QLatin1String("copy") || item.id == QLatin1String("math")) && !item.expression.isEmpty()) {
        paintMathCard(painter, option.rect, item, selected, hovered);
        painter->restore();
        return;
    }

    if (item.actionType == QLatin1String("clip")) {
        paintClipboardRow(painter, option.rect, item, selected, hovered);
        painter->restore();
        return;
    }

    paintStandardRow(painter, option.rect, item, selected, hovered);
    painter->restore();
}

static void drawRoundedCardBg(QPainter *p, const QRect &rect, int radius, const QColor &fill, const QColor &border = Qt::transparent)
{
    QPainterPath path;
    path.addRoundedRect(QRectF(rect), radius, radius);
    p->fillPath(path, fill);
    if (border.alpha() > 0) {
        p->setPen(QPen(border, 1.0));
        p->drawPath(path);
    }
}

void ResultDelegate::paintMathCard(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const
{
    const QRect card = rect.adjusted(0, 2, 0, -2);
    const QColor bg = selected ? m_theme.selected : (hovered ? KiteTheme::withAlpha(m_theme.selected, 0.65) : KiteTheme::withAlpha(m_theme.text, 0.04));
    const QColor border = selected ? Qt::transparent : KiteTheme::withAlpha(m_theme.text, 0.08);
    drawRoundedCardBg(p, card, 6, bg, border);

    const int midX = card.center().x();
    p->setPen(KiteTheme::withAlpha(m_theme.text, 0.08));
    p->drawLine(midX, card.top() + 12, midX, card.bottom() - 12);

    QString expr = item.subtitle;
    QString approx;
    QString ans = item.title;
    QString rightCap = QStringLiteral("Answer");

    const int approxPos = item.subtitle.indexOf(QStringLiteral(" ≈ "));
    const int dotPos = item.subtitle.indexOf(QStringLiteral(" · "));
    if (approxPos >= 0) {
        expr = item.subtitle.left(approxPos);
        approx = item.subtitle.mid(approxPos + 3);
        if (!approx.isEmpty()) rightCap = QStringLiteral("≈ ") + approx;
    } else if (dotPos >= 0) {
        approx = item.subtitle.left(dotPos).trimmed();
        expr = item.subtitle.mid(dotPos + 3).trimmed();
        if (!approx.isEmpty()) {
            if (ans == expr) {
                ans = approx;
                rightCap = QStringLiteral("Exact: ") + item.title;
            } else {
                rightCap = QStringLiteral("≈ ") + approx;
            }
        }
    }

    const QRect leftCol(card.left() + 14, card.top() + 16, card.width() / 2 - 28, card.height() - 32);
    const QRect rightCol(midX + 14, card.top() + 16, card.width() / 2 - 28, card.height() - 32);

    p->setPen(m_theme.text);
    const QFont exprFont = KiteTheme::pixelFont(m_theme.resFontFamily, 22, QFont::Medium);
    p->setFont(exprFont);
    const QString exprElided = QFontMetrics(exprFont).elidedText(expr, Qt::ElideRight, leftCol.width());
    p->drawText(leftCol.adjusted(0, 8, 0, -26), Qt::AlignCenter, exprElided);

    const QFont ansFont = KiteTheme::pixelFont(m_theme.resFontFamily, 24, QFont::DemiBold);
    p->setFont(ansFont);
    const QString ansElided = QFontMetrics(ansFont).elidedText(ans, Qt::ElideRight, rightCol.width());
    p->drawText(rightCol.adjusted(0, 8, 0, -26), Qt::AlignCenter, ansElided);

    auto drawPill = [&](const QRect &area, const QString &label) {
        const QFont pf = KiteTheme::pixelFont(m_theme.resFontFamily, 11, QFont::DemiBold);
        p->setFont(pf);
        const QFontMetrics pfm(pf);
        const int pw = std::min(area.width(), pfm.horizontalAdvance(label) + 20);
        const QRect pill(area.center().x() - pw / 2, area.bottom() - 24, pw, 22);
        drawRoundedCardBg(p, pill, 10, KiteTheme::withAlpha(m_theme.text, 0.08));
        p->setPen(KiteTheme::withAlpha(m_theme.text, 0.85));
        p->drawText(pill, Qt::AlignCenter, pfm.elidedText(label, Qt::ElideRight, pw - 10));
    };
    drawPill(leftCol, QStringLiteral("Question"));
    drawPill(rightCol, rightCap);

    const QRect arrowRect(midX - 14, card.center().y() - 14, 28, 28);
    drawRoundedCardBg(p, arrowRect, 14, KiteTheme::withAlpha(m_theme.bg, 0.92), KiteTheme::withAlpha(m_theme.text, 0.14));
    p->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 14, QFont::Medium));
    p->setPen(m_theme.muted);
    p->drawText(arrowRect, Qt::AlignCenter, QStringLiteral("→"));
}

void ResultDelegate::paintEmojiTile(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const
{
    const QRect tile = rect.adjusted(3, 3, -3, -3);
    const QColor bg = selected ? m_theme.selected : (hovered ? KiteTheme::withAlpha(m_theme.selected, 0.55) : Qt::transparent);
    if (bg.alpha() > 0) {
        drawRoundedCardBg(p, tile, 8, bg);
    }
    const QString glyph = !item.actionValue.isEmpty() ? item.actionValue : item.title;
    p->setFont(KiteUiUtil::glyphFont(glyph, m_theme.emojiFontSize));
    p->setPen(m_theme.text);
    p->drawText(tile, Qt::AlignCenter, glyph);
}

void ResultDelegate::paintGalleryCard(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const
{
    const bool fillSel = (m_surface.selectionStyle == QLatin1String("fill"));
    const bool zoomSel = (m_surface.selectionStyle == QLatin1String("zoom"));

    QRect card = rect.adjusted(4, 4, -4, -4);
    if (zoomSel) {
        card = selected
            ? rect.adjusted(2, 2, -2, -2)
            : (hovered ? rect.adjusted(12, 16, -12, -16) : rect.adjusted(20, 26, -20, -26));
    }

    const QColor bg = zoomSel
        ? (selected ? KiteTheme::withAlpha(m_theme.text, 0.06) : (hovered ? KiteTheme::withAlpha(m_theme.text, 0.04) : KiteTheme::withAlpha(m_theme.text, 0.02)))
        : ((selected && fillSel)
            ? m_theme.accent
            : (selected ? m_theme.selected : (hovered ? KiteTheme::withAlpha(m_theme.selected, 0.55) : KiteTheme::withAlpha(m_theme.text, 0.04))));
    const QColor border = zoomSel
        ? (selected ? KiteTheme::withAlpha(m_theme.text, 0.28) : KiteTheme::withAlpha(m_theme.text, 0.08))
        : ((selected && fillSel)
            ? m_theme.accent
            : (selected ? m_theme.accent : KiteTheme::withAlpha(m_theme.text, 0.10)));

    p->save();
    if (zoomSel && !selected) {
        p->setOpacity(hovered ? 0.88 : 0.70);
    }
    drawRoundedCardBg(p, card, fillSel ? 4 : 8, bg, border);

    const QRect imgRect = fillSel
        ? card.adjusted(12, 12, -12, -40)
        : card.adjusted(6, 6, -6, -30);
    QPainterPath clip;
    clip.addRoundedRect(QRectF(imgRect), fillSel ? 3 : 6, fillSel ? 3 : 6);
    p->save();
    p->setRenderHint(QPainter::SmoothPixmapTransform, true);
    p->setClipPath(clip);
    const int reqW = zoomSel ? rect.width() : imgRect.width();
    const int reqH = zoomSel ? rect.height() : imgRect.height();
    QPixmap px = (m_thumbs && item.keywords.startsWith(QLatin1Char('/')))
        ? m_thumbs->getOrRequest(item.keywords, reqW, reqH)
        : QPixmap();
    if (!px.isNull()) {
        const double targetRatio = double(std::max(1, imgRect.width())) / double(std::max(1, imgRect.height()));
        const double srcRatio = double(std::max(1, px.width())) / double(std::max(1, px.height()));
        QRect srcRect = px.rect();
        if (srcRatio > targetRatio) {
            const int cw = std::max(1, int(px.height() * targetRatio));
            srcRect = QRect((px.width() - cw) / 2, 0, cw, px.height());
        } else if (srcRatio < targetRatio) {
            const int ch = std::max(1, int(px.width() / targetRatio));
            srcRect = QRect(0, (px.height() - ch) / 2, px.width(), ch);
        }
        p->drawPixmap(imgRect, px, srcRect);
    } else {
        p->fillRect(imgRect, KiteTheme::withAlpha(m_theme.text, 0.06));
    }
    p->restore();

    const QFont tf = KiteTheme::pixelFont(m_theme.resFontFamily, (zoomSel && selected) ? 13 : 12, (zoomSel && selected) ? QFont::DemiBold : QFont::Medium);
    p->setFont(tf);
    const QColor titleCol = (selected && fillSel)
        ? (m_theme.accent.lightnessF() > 0.55 ? QColor(QStringLiteral("#111318")) : QColor(QStringLiteral("#ffffff")))
        : ((zoomSel && !selected) ? m_theme.muted : m_theme.text);
    p->setPen(titleCol);
    const QRect titleRect(card.left() + 8, card.bottom() - (fillSel ? 34 : 26), card.width() - 16, 22);
    p->drawText(titleRect, Qt::AlignCenter, QFontMetrics(tf).elidedText(item.title, Qt::ElideRight, titleRect.width()));
    p->restore();
}

void ResultDelegate::paintClipboardRow(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const
{
    const QRect rowRect = rect.adjusted(0, 1, 0, -1);
    const QColor bg = selected ? m_theme.selected : (hovered ? KiteTheme::withAlpha(m_theme.selected, 0.65) : Qt::transparent);
    if (bg.alpha() > 0) {
        drawRoundedCardBg(p, rowRect, 6, bg);
    }

    const int pad = m_theme.resPadding;
    const QRect iconRect(rowRect.left() + pad, rowRect.center().y() - 10, 20, 20);
    const QString clipGlyph = !item.glyph.isEmpty() ? item.glyph : QStringLiteral("\uf15c");
    p->setFont(KiteUiUtil::glyphFont(clipGlyph, 15));
    const bool isColor = (item.subtitle == QLatin1String("Color")
                          || item.subtitle.endsWith(QLatin1String(" · Color")));
    if (isColor) {
        if (const auto col = KiteUiUtil::parseColorString(item.title)) {
            p->setPen(*col);
        } else {
            p->setPen(selected ? m_theme.text : m_theme.muted);
        }
    } else {
        p->setPen(selected ? m_theme.text : m_theme.muted);
    }
    p->drawText(iconRect, Qt::AlignCenter, clipGlyph);

    int rightEdge = rowRect.right() - pad;
    if (item.isFavorite) {
        const QString pinGlyph = QStringLiteral("\uf08d");
        p->setFont(KiteUiUtil::glyphFont(pinGlyph, 12));
        p->setPen(selected ? m_theme.accent : m_theme.muted);
        const QRect pinRect(rightEdge - 16, rowRect.top(), 16, rowRect.height());
        p->drawText(pinRect, Qt::AlignCenter, pinGlyph);
        rightEdge = pinRect.left() - 6;
    }

    const QFont tf = KiteTheme::pixelFont(m_theme.resFontFamily, m_theme.resFontSize, QFont::Medium);
    p->setFont(tf);
    p->setPen(m_theme.text);
    const int textX = iconRect.right() + 10;
    const QRect textRect(textX, rowRect.top(), std::max(20, rightEdge - textX), rowRect.height());
    p->drawText(textRect, Qt::AlignLeft | Qt::AlignVCenter, QFontMetrics(tf).elidedText(item.title, Qt::ElideRight, textRect.width()));
}

void ResultDelegate::paintStandardRow(QPainter *p, const QRect &rect, const KiteResultItem &item, bool selected, bool hovered) const
{
    const int halfGap = m_theme.resGap / 2;
    const QRect rowRect = rect.adjusted(0, halfGap, 0, -halfGap);
    const QColor bg = selected ? m_theme.selected : (hovered ? KiteTheme::withAlpha(m_theme.selected, 0.65) : Qt::transparent);
    if (bg.alpha() > 0) {
        drawRoundedCardBg(p, rowRect, 6, bg);
    }

    const int pad = m_theme.resPadding;
    const bool hideIcon = (item.actionType == QLatin1String("dmenu") && item.icon.isEmpty() && item.glyph.isEmpty());
    const int iconBox = std::max(22, m_theme.iconSize);
    const QRect iconRect(rowRect.left() + pad, rowRect.center().y() - iconBox / 2, iconBox, iconBox);

    if (!hideIcon) {
        if ((item.id.startsWith(QLatin1String("emoji:")) || item.id.startsWith(QLatin1String("plugin:emoji:")))
            && !item.actionValue.isEmpty()) {
            p->setFont(KiteUiUtil::glyphFont(item.actionValue, 17));
            p->setPen(m_theme.text);
            p->drawText(iconRect, Qt::AlignCenter, item.actionValue);
        } else if (!item.glyph.isEmpty()) {
            p->setFont(KiteUiUtil::glyphFont(item.glyph, 19));
            p->setPen(m_theme.text);
            p->drawText(iconRect, Qt::AlignCenter, item.glyph);
        } else {
            KiteUiUtil::themedIcon(item.icon).paint(p, iconRect);
        }
    }

    // Measure right accessories (favorite star + type label)
    int rightEdge = rowRect.right() - pad;
    if (!item.typeLabel.isEmpty()) {
        const QFont typeFont = KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::DemiBold);
        p->setFont(typeFont);
        const int tw = QFontMetrics(typeFont).horizontalAdvance(item.typeLabel);
        const QRect typeRect(rightEdge - tw, rowRect.top(), tw, rowRect.height());
        p->setPen(selected ? KiteTheme::withAlpha(m_theme.text, 0.85) : KiteTheme::withAlpha(m_theme.text, 0.60));
        p->drawText(typeRect, Qt::AlignRight | Qt::AlignVCenter, item.typeLabel);
        rightEdge = typeRect.left() - 10;
    }

    if (item.isFavorite) {
        const QString star = QStringLiteral("\uf005");
        p->setFont(KiteUiUtil::glyphFont(star, 14));
        p->setPen(m_theme.text);
        const QRect starRect(rightEdge - 16, rowRect.top(), 16, rowRect.height());
        p->drawText(starRect, Qt::AlignCenter, star);
        rightEdge = starRect.left() - 8;
    }

    const int textLeft = hideIcon ? (rowRect.left() + pad + 2) : (iconRect.right() + 10);
    const int availW = std::max(20, rightEdge - textLeft);

    const QFont titleFont = KiteTheme::pixelFont(m_theme.resFontFamily, m_theme.resFontSize, QFont::DemiBold);
    const QFont subFont = KiteTheme::pixelFont(m_theme.resFontFamily, std::max(11, m_theme.resFontSize - 2), QFont::Medium);
    const QFontMetrics tfm(titleFont);
    const QFontMetrics sfm(subFont);

    if (m_theme.inlineLayout || item.subtitle.isEmpty()) {
        // Inline mode matches GTK result_row.rs: title + typeLabel/star only (no inline description)
        const QString tElided = tfm.elidedText(item.title, Qt::ElideRight, availW);
        p->setFont(titleFont);
        p->setPen(m_theme.text);
        p->drawText(QRect(textLeft, rowRect.top(), availW, rowRect.height()), Qt::AlignLeft | Qt::AlignVCenter, tElided);
    } else {
        const int th = tfm.height();
        const int sh = sfm.height();
        const int topY = rowRect.top() + std::max(2, (rowRect.height() - th - sh - 2) / 2);
        p->setFont(titleFont);
        p->setPen(m_theme.text);
        p->drawText(QRect(textLeft, topY, availW, th), Qt::AlignLeft | Qt::AlignVCenter,
                    tfm.elidedText(item.title, Qt::ElideRight, availW));
        p->setFont(subFont);
        p->setPen(m_theme.muted);
        p->drawText(QRect(textLeft, topY + th + 2, availW, sh), Qt::AlignLeft | Qt::AlignVCenter,
                    sfm.elidedText(item.subtitle, Qt::ElideRight, availW));
    }
}
