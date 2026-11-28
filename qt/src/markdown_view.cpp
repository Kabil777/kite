#include "markdown_view.h"
#include "kite_core.h"

#include <QAbstractTextDocumentLayout>
#include <QDesktopServices>
#include <QFontMetricsF>
#include <QFrame>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QMimeData>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QResizeEvent>
#include <QScrollArea>
#include <QScrollBar>
#include <QShowEvent>
#include <QTextBlockFormat>
#include <QTextBrowser>
#include <QTextCharFormat>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextFragment>
#include <QTextObjectInterface>
#include <QTimer>
#include <QUrl>
#include <QVBoxLayout>
#include <QVariantAnimation>
#include <algorithm>
#include <cmath>
#include <functional>

namespace {

constexpr int kInlineCodeObjectType = QTextFormat::UserObject + 1;
constexpr int kPropCodeText = QTextFormat::UserProperty + 10;
constexpr int kPropMonoSize = QTextFormat::UserProperty + 12;

int countScalarsIn(const QString &s)
{
    int c = 0;
    for (int i = 0; i < s.size(); ++i) {
        if (!s.at(i).isLowSurrogate()) ++c;
    }
    return c;
}

int visibleTextLen(const QString &md)
{
    return KiteMarkdown::inlinePlainText(md).size();
}

class MdInlineCodeHandler : public QObject, public QTextObjectInterface {
    Q_OBJECT
    Q_INTERFACES(QTextObjectInterface)
public:
    explicit MdInlineCodeHandler(const KiteTheme &theme, QObject *parent = nullptr)
        : QObject(parent), m_theme(theme)
    {
    }

    QSizeF intrinsicSize(QTextDocument *doc, int, const QTextFormat &format) override
    {
        const QString code = format.property(kPropCodeText).toString();
        const int monoPx = std::max(10, format.property(kPropMonoSize).toInt());
        const QFont mono = KiteTheme::pixelFont(m_theme.resFontFamily, monoPx, QFont::Medium);
        const QFontMetricsF mfm(mono);
        const QFontMetricsF pfm(doc->defaultFont());
        const qreal w = std::ceil(mfm.horizontalAdvance(code)) + 14.0;
        const qreal h = std::ceil(std::max(mfm.height(), pfm.height())) + 1.0;
        return QSizeF(w, h);
    }

    void drawObject(
        QPainter *painter,
        const QRectF &rect,
        QTextDocument *,
        int,
        const QTextFormat &format) override
    {
        const QString code = format.property(kPropCodeText).toString();
        const int monoPx = std::max(10, format.property(kPropMonoSize).toInt());

        const QRectF pill = rect.adjusted(1.5, 1.0, -1.5, -0.5);
        QPainterPath path;
        path.addRoundedRect(pill, 4.5, 4.5);

        painter->save();
        painter->setRenderHint(QPainter::Antialiasing, true);
        painter->fillPath(path, KiteTheme::withAlpha(m_theme.text, 0.075));
        painter->setPen(QPen(KiteTheme::withAlpha(m_theme.text, 0.13), 1.0));
        painter->drawPath(path);

        painter->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, monoPx, QFont::Medium));
        painter->setPen(KiteTheme::withAlpha(m_theme.text, 0.92));
        painter->drawText(pill, Qt::AlignCenter, code);
        painter->restore();
    }

private:
    KiteTheme m_theme;
};

void appendSpansToCursor(
    QTextCursor &cur,
    const QVector<MdInlineSpan> &spans,
    const QTextCharFormat &baseFmt,
    const KiteTheme &theme,
    int monoPx)
{
    for (const auto &sp : spans) {
        switch (sp.kind) {
        case MdInlineSpan::Kind::Text: {
            cur.insertText(sp.text, baseFmt);
            break;
        }
        case MdInlineSpan::Kind::Code: {
            const QString &code = sp.text;
            const int len = countScalarsIn(code);
            if (len <= 44 && !code.contains(QLatin1Char('\n'))) {
                QTextCharFormat objFmt = baseFmt;
                objFmt.setObjectType(kInlineCodeObjectType);
                objFmt.setVerticalAlignment(QTextCharFormat::AlignMiddle);
                objFmt.setProperty(kPropCodeText, code);
                objFmt.setProperty(kPropMonoSize, monoPx);
                cur.insertText(QString(QChar::ObjectReplacementCharacter), objFmt);
            } else {
                QTextCharFormat cf = baseFmt;
                cf.setFont(KiteTheme::pixelFont(theme.resFontFamily, monoPx, QFont::Medium));
                cf.setBackground(KiteTheme::withAlpha(theme.text, 0.075));
                cf.setForeground(KiteTheme::withAlpha(theme.text, 0.92));
                cur.insertText(code, cf);
            }
            break;
        }
        case MdInlineSpan::Kind::Bold: {
            QTextCharFormat bf = baseFmt;
            bf.setFontWeight(QFont::Bold);
            appendSpansToCursor(cur, sp.children, bf, theme, monoPx);
            break;
        }
        case MdInlineSpan::Kind::Italic: {
            QTextCharFormat itf = baseFmt;
            itf.setFontItalic(true);
            appendSpansToCursor(cur, sp.children, itf, theme, monoPx);
            break;
        }
        case MdInlineSpan::Kind::Strike: {
            QTextCharFormat sf = baseFmt;
            sf.setFontStrikeOut(true);
            sf.setForeground(theme.muted);
            appendSpansToCursor(cur, sp.children, sf, theme, monoPx);
            break;
        }
        case MdInlineSpan::Kind::Link: {
            QTextCharFormat lf = baseFmt;
            lf.setAnchor(true);
            lf.setAnchorHref(sp.href);
            lf.setForeground(theme.accent);
            lf.setFontUnderline(true);
            appendSpansToCursor(cur, sp.children, lf, theme, monoPx);
            break;
        }
        }
    }
}

class RichTextBlock : public QTextBrowser {
public:
    explicit RichTextBlock(
        const QFont &font,
        const QColor &color,
        const KiteTheme &theme,
        const std::function<void(const QString &)> &linkCb,
        QWidget *parent = nullptr)
        : QTextBrowser(parent)
    {
        setFrameShape(QFrame::NoFrame);
        setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        setOpenLinks(false);
        setFocusPolicy(Qt::NoFocus);
        setAttribute(Qt::WA_TranslucentBackground);
        viewport()->setAutoFillBackground(false);
        viewport()->setAttribute(Qt::WA_TranslucentBackground);
        setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
        setMinimumWidth(0);

        document()->setDocumentMargin(0);
        document()->setDefaultFont(font);
        document()->documentLayout()->registerHandler(
            kInlineCodeObjectType, new MdInlineCodeHandler(theme, document()));

        setStyleSheet(QStringLiteral("QTextBrowser { background: transparent; color: %1; border: none; }")
                          .arg(color.name(QColor::HexArgb)));

        if (linkCb) {
            connect(this, &QTextBrowser::anchorClicked, this, [linkCb](const QUrl &url) {
                linkCb(url.toString());
            });
        }
    }

    void setInlineMarkdown(
        const QString &raw,
        const KiteTheme &theme,
        const QColor &fg,
        int monoPx,
        qreal lineHeightPct,
        Qt::Alignment align)
    {
        document()->clear();
        QTextCursor cur(document());
        QTextBlockFormat bfmt;
        bfmt.setAlignment(align);
        bfmt.setLineHeight(lineHeightPct, QTextBlockFormat::ProportionalHeight);
        cur.setBlockFormat(bfmt);

        QTextCharFormat baseFmt;
        baseFmt.setFont(document()->defaultFont());
        baseFmt.setForeground(fg);

        const auto spans = KiteMarkdown::parseInlineSpans(raw);
        appendSpansToCursor(cur, spans, baseFmt, theme, monoPx);
        syncHeight();
    }

    void setCodeHtmlContent(const QString &html)
    {
        document()->setHtml(html);
        syncHeight();
    }

    QSize sizeHint() const override
    {
        const int w = std::max(40, int(std::ceil(document()->idealWidth())));
        return QSize(w, std::max(16, m_lastHeight));
    }

    QSize minimumSizeHint() const override
    {
        return QSize(32, std::max(16, m_lastHeight));
    }

    bool hasHeightForWidth() const override { return true; }

    int heightForWidth(int w) const override
    {
        if (w <= 0) return m_lastHeight;
        const qreal prevW = document()->textWidth();
        document()->setTextWidth(w);
        const int h = std::max(16, int(std::ceil(document()->size().height())));
        document()->setTextWidth(prevW);
        return h;
    }

protected:
    void resizeEvent(QResizeEvent *ev) override
    {
        QTextBrowser::resizeEvent(ev);
        syncHeight();
    }

    void showEvent(QShowEvent *ev) override
    {
        QTextBrowser::showEvent(ev);
        syncHeight();
    }

    QMimeData *createMimeDataFromSelection() const override
    {
        const QTextCursor c = textCursor();
        if (!c.hasSelection()) return QTextBrowser::createMimeDataFromSelection();

        const int selStart = c.selectionStart();
        const int selEnd = c.selectionEnd();
        QString plain;
        QTextBlock blk = document()->findBlock(selStart);
        while (blk.isValid() && blk.position() < selEnd) {
            if (!plain.isEmpty()) plain += QLatin1Char('\n');
            for (auto it = blk.begin(); !it.atEnd(); ++it) {
                const QTextFragment frag = it.fragment();
                if (!frag.isValid()) continue;
                const int fStart = frag.position();
                const int fEnd = fStart + frag.length();
                if (fEnd <= selStart || fStart >= selEnd) continue;

                const QTextCharFormat fmt = frag.charFormat();
                if (fmt.objectType() == kInlineCodeObjectType) {
                    plain += fmt.property(kPropCodeText).toString();
                } else {
                    const int s = std::max(selStart, fStart) - fStart;
                    const int e = std::min(selEnd, fEnd) - fStart;
                    plain += frag.text().mid(s, e - s);
                }
            }
            blk = blk.next();
        }
        auto *md = new QMimeData();
        md->setText(plain);
        return md;
    }

private:
    void syncHeight()
    {
        const int w = std::max(40, viewport()->width() > 0 ? viewport()->width() : width());
        document()->setTextWidth(w);
        const int h = std::max(16, int(std::ceil(document()->size().height())));
        if (h != m_lastHeight) {
            m_lastHeight = h;
            setFixedHeight(h);
            updateGeometry();
        }
    }

    int m_lastHeight = 20;
};

class MdProgressLine : public QWidget {
public:
    explicit MdProgressLine(QWidget *parent = nullptr)
        : QWidget(parent)
    {
        setFixedHeight(2);
        setAttribute(Qt::WA_TranslucentBackground);
    }

    void setState(double ratio, const QColor &trackCol, const QColor &fillCol)
    {
        m_ratio = std::clamp(ratio, 0.0, 1.0);
        m_track = trackCol;
        m_fill = fillCol;
        update();
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.fillRect(QRectF(0, height() - 1, width(), 1), m_track);
        if (m_ratio > 0.005) {
            const qreal w = std::max(12.0, width() * m_ratio);
            p.fillRect(QRectF(0, 0, w, height()), m_fill);
        }
    }

private:
    double m_ratio = 0.0;
    QColor m_track;
    QColor m_fill;
};

class MdRuleWidget : public QWidget {
public:
    explicit MdRuleWidget(const QColor &lineCol, QWidget *parent = nullptr)
        : QWidget(parent), m_lineCol(lineCol)
    {
        setFixedHeight(16);
        setAttribute(Qt::WA_TranslucentBackground);
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.fillRect(0, height() / 2, width(), 1, m_lineCol);
    }

private:
    QColor m_lineCol;
};

class MdHeadingWidget : public QWidget {
public:
    explicit MdHeadingWidget(
        int level,
        const QString &rawText,
        const KiteTheme &theme,
        const std::function<void(const QString &)> &linkCb,
        QWidget *parent = nullptr)
        : QWidget(parent), m_level(level), m_theme(theme)
    {
        setAttribute(Qt::WA_TranslucentBackground);
        auto *lay = new QHBoxLayout(this);

        const int topPad = (level == 1) ? 2 : (level == 2 ? 14 : 8);
        const int botPad = (level <= 2) ? 9 : 2;
        const int leftPad = (level == 3) ? 10 : 0;
        lay->setContentsMargins(leftPad, topPad, 0, botPad);
        lay->setSpacing(0);

        const int px = (level == 1) ? 22 : (level == 2 ? 16 : (level == 3 ? 14 : 13));
        const QFont::Weight weight = (level <= 2) ? QFont::Bold : QFont::DemiBold;
        const QColor col = (level == 4) ? KiteTheme::withAlpha(theme.text, 0.78) : theme.text;

        const QFont f = KiteTheme::pixelFont(theme.searchFontFamily, px, weight);
        auto *rt = new RichTextBlock(f, col, theme, linkCb, this);
        rt->setInlineMarkdown(rawText, theme, col, std::max(11, px - 2), 130.0, Qt::AlignLeft);
        lay->addWidget(rt);
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        if (m_level == 1) {
            p.fillRect(0, height() - 1, width(), 1, KiteTheme::withAlpha(m_theme.text, 0.14));
        } else if (m_level == 2) {
            p.fillRect(0, height() - 1, width(), 1, KiteTheme::withAlpha(m_theme.text, 0.08));
        } else if (m_level == 3) {
            QPainterPath bar;
            bar.addRoundedRect(QRectF(0, 10, 2.5, std::max(10.0, height() - 14.0)), 1.25, 1.25);
            p.fillPath(bar, KiteTheme::withAlpha(m_theme.text, 0.42));
        }
    }

private:
    int m_level = 1;
    KiteTheme m_theme;
};

class MdCodeBlockWidget : public QWidget {
public:
    explicit MdCodeBlockWidget(
        const QString &code,
        const QString &lang,
        const KiteTheme &theme,
        const std::function<void(const QString &)> &copiedCb,
        QWidget *parent = nullptr)
        : QWidget(parent), m_rawCode(code), m_theme(theme)
    {
        setAttribute(Qt::WA_TranslucentBackground);

        auto *root = new QVBoxLayout(this);
        root->setContentsMargins(1, 1, 1, 1);
        root->setSpacing(0);

        auto *hdr = new QWidget(this);
        hdr->setFixedHeight(30);
        hdr->setAttribute(Qt::WA_TranslucentBackground);
        auto *hdrLay = new QHBoxLayout(hdr);
        hdrLay->setContentsMargins(12, 6, 8, 0);
        hdrLay->setSpacing(8);

        const QString langLabel = lang.trimmed().isEmpty() ? QStringLiteral("code") : lang.trimmed().toLower();
        auto *langLbl = new QLabel(langLabel, hdr);
        langLbl->setFont(KiteTheme::pixelFont(theme.resFontFamily, 11, QFont::Medium));
        langLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(theme.muted.name()));
        hdrLay->addWidget(langLbl, 0, Qt::AlignVCenter);
        hdrLay->addStretch(1);

        auto *copyBtn = new QPushButton(QStringLiteral("Copy"), hdr);
        copyBtn->setFocusPolicy(Qt::NoFocus);
        copyBtn->setCursor(Qt::PointingHandCursor);
        copyBtn->setFont(KiteTheme::pixelFont(theme.searchFontFamily, 11, QFont::DemiBold));

        const QString normalCss = QStringLiteral(
            "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 2px 10px; min-height: 20px; }"
            "QPushButton:hover { background: %4; border-color: %5; color: %6; }"
            "QPushButton:pressed { background: %7; }")
                                      .arg(KiteTheme::withAlpha(theme.text, 0.05).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(theme.text, 0.84).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(theme.text, 0.13).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(theme.text, 0.11).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(theme.text, 0.24).name(QColor::HexArgb),
                                           theme.text.name(),
                                           theme.selected.name());

        const QString copiedCss = QStringLiteral(
            "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 2px 10px; min-height: 20px; }")
                                      .arg(KiteTheme::withAlpha(theme.text, 0.11).name(QColor::HexArgb),
                                           theme.text.name(),
                                           KiteTheme::withAlpha(theme.text, 0.24).name(QColor::HexArgb));
        copyBtn->setStyleSheet(normalCss);

        connect(copyBtn, &QPushButton::clicked, this, [this, copyBtn, normalCss, copiedCss, copiedCb]() {
            kite_clipboard_copy_text(m_rawCode.toUtf8().constData());
            copyBtn->setText(QStringLiteral("Copied"));
            copyBtn->setStyleSheet(copiedCss);
            if (copiedCb) {
                const QString firstLine = m_rawCode.section(QLatin1Char('\n'), 0, 0).trimmed();
                copiedCb(firstLine.size() > 42 ? (firstLine.left(42) + QStringLiteral("…")) : firstLine);
            }
            QTimer::singleShot(1400, copyBtn, [copyBtn, normalCss]() {
                copyBtn->setText(QStringLiteral("Copy"));
                copyBtn->setStyleSheet(normalCss);
            });
        });
        hdrLay->addWidget(copyBtn, 0, Qt::AlignVCenter);
        root->addWidget(hdr);

        auto *bodyWrap = new QWidget(this);
        bodyWrap->setAttribute(Qt::WA_TranslucentBackground);
        auto *bodyLay = new QVBoxLayout(bodyWrap);
        bodyLay->setContentsMargins(12, 4, 12, 11);
        bodyLay->setSpacing(0);

        const QString html = KiteMarkdown::codeToHtml(code, lang, theme);
        auto *codeView = new RichTextBlock(
            KiteTheme::pixelFont(theme.resFontFamily, 12, QFont::Normal),
            KiteTheme::withAlpha(theme.text, 0.94),
            theme,
            nullptr,
            bodyWrap);
        codeView->setCodeHtmlContent(html);
        bodyLay->addWidget(codeView);
        root->addWidget(bodyWrap);
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);

        const QRectF r = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
        QPainterPath outer;
        outer.addRoundedRect(r, 6.0, 6.0);
        p.fillPath(outer, KiteTheme::withAlpha(m_theme.text, 0.04));
        p.setPen(QPen(KiteTheme::withAlpha(m_theme.text, 0.08), 1.0));
        p.drawPath(outer);
    }

private:
    QString m_rawCode;
    KiteTheme m_theme;
};

class MdQuoteWidget : public QWidget {
public:
    explicit MdQuoteWidget(
        const MdBlock &block,
        const KiteTheme &theme,
        const std::function<void(const QString &)> &linkCb,
        QWidget *parent = nullptr)
        : QWidget(parent), m_theme(theme)
    {
        setAttribute(Qt::WA_TranslucentBackground);

        QString title;
        switch (block.callout) {
        case MdBlock::Callout::Note:
            m_barColor = theme.accent;
            title = QStringLiteral("Note");
            break;
        case MdBlock::Callout::Tip:
            m_barColor = QColor(QStringLiteral("#8ce09a"));
            title = QStringLiteral("Tip");
            break;
        case MdBlock::Callout::Important:
            m_barColor = QColor(QStringLiteral("#c6a0f6"));
            title = QStringLiteral("Important");
            break;
        case MdBlock::Callout::Warning:
            m_barColor = QColor(QStringLiteral("#eed49f"));
            title = QStringLiteral("Warning");
            break;
        case MdBlock::Callout::Caution:
            m_barColor = QColor(QStringLiteral("#f28b82"));
            title = QStringLiteral("Caution");
            break;
        case MdBlock::Callout::None:
            m_barColor = KiteTheme::withAlpha(theme.text, 0.30);
            break;
        }

        auto *lay = new QVBoxLayout(this);
        lay->setContentsMargins(16, 10, 14, 10);
        lay->setSpacing(4);

        if (!title.isEmpty()) {
            auto *tLbl = new QLabel(title, this);
            tLbl->setFont(KiteTheme::pixelFont(theme.searchFontFamily, 12, QFont::Bold));
            tLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_barColor.name()));
            lay->addWidget(tLbl);
        }

        const QFont qf = KiteTheme::pixelFont(theme.searchFontFamily, 13, QFont::Normal);
        const QColor qcol = KiteTheme::withAlpha(theme.text, 0.86);
        auto *rt = new RichTextBlock(qf, qcol, theme, linkCb, this);
        rt->setInlineMarkdown(block.text, theme, qcol, 11, 152.0, Qt::AlignLeft);
        lay->addWidget(rt);
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);

        const QRectF r = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
        QPainterPath card;
        card.addRoundedRect(r, 6.0, 6.0);
        p.fillPath(card, KiteTheme::withAlpha(m_barColor, 0.065));

        p.save();
        p.setClipPath(card);
        p.fillRect(QRectF(0, 0, 3.0, height()), m_barColor);
        p.restore();
    }

private:
    KiteTheme m_theme;
    QColor m_barColor;
};

class MdListMarker : public QWidget {
public:
    explicit MdListMarker(
        const MdListItem &item,
        const KiteTheme &theme,
        QWidget *parent = nullptr)
        : QWidget(parent), m_item(item), m_theme(theme)
    {
        setAttribute(Qt::WA_TranslucentBackground);
        const int gutter = item.ordered ? 24 : 18;
        setFixedWidth(gutter);
        setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Expanding);
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        const qreal cy = 11.0;

        if (m_item.taskState >= 0) {
            const qreal sz = 13.0;
            const QRectF box((width() - sz) / 2.0, cy - sz / 2.0, sz, sz);
            QPainterPath path;
            path.addRoundedRect(box, 3.5, 3.5);
            if (m_item.taskState == 1) {
                p.fillPath(path, KiteTheme::withAlpha(m_theme.text, 0.78));
                p.setPen(QPen(m_theme.bg, 1.8, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                p.drawLine(QPointF(box.left() + 3.2, box.center().y()),
                           QPointF(box.center().x() - 0.5, box.bottom() - 3.3));
                p.drawLine(QPointF(box.center().x() - 0.5, box.bottom() - 3.3),
                           QPointF(box.right() - 2.8, box.top() + 3.5));
            } else {
                p.setPen(QPen(KiteTheme::withAlpha(m_theme.text, 0.35), 1.3));
                p.drawPath(path);
            }
            return;
        }

        if (m_item.ordered) {
            p.setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 12, QFont::DemiBold));
            p.setPen(m_theme.muted);
            p.drawText(QRect(0, 1, width() - 4, 20), Qt::AlignRight | Qt::AlignVCenter,
                       QString::number(m_item.number) + QLatin1Char('.'));
            return;
        }

        const qreal cx = width() / 2.0;
        if (m_item.indent == 0) {
            p.setPen(Qt::NoPen);
            p.setBrush(KiteTheme::withAlpha(m_theme.text, 0.58));
            p.drawEllipse(QPointF(cx, cy), 2.4, 2.4);
        } else {
            p.setPen(QPen(KiteTheme::withAlpha(m_theme.muted, 0.85), 1.2));
            p.setBrush(Qt::NoBrush);
            p.drawEllipse(QPointF(cx, cy), 2.3, 2.3);
        }
    }

private:
    MdListItem m_item;
    KiteTheme m_theme;
};

class MdListWidget : public QWidget {
public:
    explicit MdListWidget(
        const MdBlock &block,
        const KiteTheme &theme,
        const std::function<void(const QString &)> &linkCb,
        QWidget *parent = nullptr)
        : QWidget(parent)
    {
        setAttribute(Qt::WA_TranslucentBackground);
        auto *lay = new QVBoxLayout(this);
        lay->setContentsMargins(0, 0, 0, 0);
        lay->setSpacing(6);

        const QFont bodyFont = KiteTheme::pixelFont(theme.searchFontFamily, 14, QFont::Normal);
        const QColor bodyCol = KiteTheme::withAlpha(theme.text, 0.90);

        for (const auto &it : block.listItems) {
            auto *row = new QWidget(this);
            row->setAttribute(Qt::WA_TranslucentBackground);
            auto *rl = new QHBoxLayout(row);
            rl->setContentsMargins(4 + std::min(it.indent, 4) * 18, 0, 0, 0);
            rl->setSpacing(6);

            auto *marker = new MdListMarker(it, theme, row);
            rl->addWidget(marker);

            auto *rt = new RichTextBlock(bodyFont, bodyCol, theme, linkCb, row);
            rt->setInlineMarkdown(it.text, theme, bodyCol, 12, 152.0, Qt::AlignLeft);
            rl->addWidget(rt, 1);
            lay->addWidget(row);
        }
    }
};

class MdTableWidget : public QWidget {
public:
    explicit MdTableWidget(
        const MdBlock &block,
        const KiteTheme &theme,
        const std::function<void(const QString &)> &linkCb,
        QWidget *parent = nullptr)
        : QWidget(parent), m_theme(theme), m_cols(block.table.headers.size())
    {
        setAttribute(Qt::WA_TranslucentBackground);
        const MdTable &table = block.table;
        if (m_cols <= 0) return;

        auto *grid = new QGridLayout(this);
        grid->setContentsMargins(1, 1, 1, 1);
        grid->setSpacing(0);

        QVector<int> maxLens(m_cols, 6);
        for (int c = 0; c < m_cols; ++c) {
            maxLens[c] = std::max(maxLens[c], visibleTextLen(table.headers.at(c)));
        }
        for (const auto &row : table.rows) {
            for (int c = 0; c < m_cols && c < row.size(); ++c) {
                maxLens[c] = std::max(maxLens[c], visibleTextLen(row.at(c)));
            }
        }
        for (int c = 0; c < m_cols; ++c) {
            const int stretch = std::clamp(int(std::round(std::sqrt(double(maxLens[c])))), 2, 7);
            grid->setColumnStretch(c, stretch);
        }

        auto alignFlag = [](MdTable::Align a) -> Qt::Alignment {
            if (a == MdTable::Align::Center) return Qt::AlignHCenter;
            if (a == MdTable::Align::Right) return Qt::AlignRight;
            return Qt::AlignLeft;
        };

        const QFont hdrFont = KiteTheme::pixelFont(theme.searchFontFamily, 13, QFont::Bold);
        const QFont cellFont = KiteTheme::pixelFont(theme.searchFontFamily, 13, QFont::Normal);
        const QColor hdrCol = theme.text;
        const QColor cellCol = KiteTheme::withAlpha(theme.text, 0.89);

        for (int c = 0; c < m_cols; ++c) {
            auto *cellWrap = new QWidget(this);
            cellWrap->setAttribute(Qt::WA_TranslucentBackground);
            auto *cl = new QVBoxLayout(cellWrap);
            cl->setContentsMargins(12, 9, 12, 9);
            cl->setSpacing(0);

            const MdTable::Align al = c < table.alignments.size() ? table.alignments.at(c) : MdTable::Align::Left;
            auto *rt = new RichTextBlock(hdrFont, hdrCol, theme, linkCb, cellWrap);
            rt->setInlineMarkdown(table.headers.at(c), theme, hdrCol, 11, 140.0, alignFlag(al));
            cl->addWidget(rt);
            grid->addWidget(cellWrap, 0, c);
            m_headerCells.append(cellWrap);
        }

        for (int r = 0; r < table.rows.size(); ++r) {
            QVector<QWidget *> rowWidgets;
            for (int c = 0; c < m_cols; ++c) {
                auto *cellWrap = new QWidget(this);
                cellWrap->setAttribute(Qt::WA_TranslucentBackground);
                auto *cl = new QVBoxLayout(cellWrap);
                cl->setContentsMargins(12, 8, 12, 8);
                cl->setSpacing(0);

                const QString rawCell = c < table.rows.at(r).size() ? table.rows.at(r).at(c) : QString();
                const MdTable::Align al = c < table.alignments.size() ? table.alignments.at(c) : MdTable::Align::Left;
                auto *rt = new RichTextBlock(cellFont, cellCol, theme, linkCb, cellWrap);
                rt->setInlineMarkdown(rawCell, theme, cellCol, 11, 146.0, alignFlag(al));
                cl->addWidget(rt);
                grid->addWidget(cellWrap, r + 1, c);
                rowWidgets.append(cellWrap);
            }
            m_rowCells.append(std::move(rowWidgets));
        }
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        if (m_cols <= 0) return;
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);

        const QRectF outerR = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
        QPainterPath outer;
        outer.addRoundedRect(outerR, 6.0, 6.0);
        p.fillPath(outer, KiteTheme::withAlpha(m_theme.text, 0.025));

        p.save();
        p.setClipPath(outer);

        if (!m_headerCells.isEmpty()) {
            const int hdrBottom = m_headerCells.first()->geometry().bottom() + 1;
            p.fillRect(QRectF(0, 0, width(), hdrBottom), KiteTheme::withAlpha(m_theme.text, 0.045));
            p.fillRect(QRectF(0, hdrBottom, width(), 1), KiteTheme::withAlpha(m_theme.text, 0.09));
        }

        for (int r = 0; r < m_rowCells.size(); ++r) {
            if (m_rowCells.at(r).isEmpty()) continue;
            const QRect rowG = m_rowCells.at(r).first()->geometry();
            if (r % 2 == 1) {
                p.fillRect(QRectF(0, rowG.top(), width(), rowG.height() + 1),
                           KiteTheme::withAlpha(m_theme.text, 0.02));
            }
            if (r + 1 < m_rowCells.size()) {
                p.fillRect(QRectF(0, rowG.bottom() + 1, width(), 1),
                           KiteTheme::withAlpha(m_theme.text, 0.06));
            }
        }

        for (int c = 0; c + 1 < m_headerCells.size(); ++c) {
            const int x = m_headerCells.at(c)->geometry().right() + 1;
            p.fillRect(QRectF(x, 0, 1, height()), KiteTheme::withAlpha(m_theme.text, 0.06));
        }

        p.restore();
        p.setPen(QPen(KiteTheme::withAlpha(m_theme.text, 0.085), 1.0));
        p.drawPath(outer);
    }

private:
    KiteTheme m_theme;
    int m_cols = 0;
    QVector<QWidget *> m_headerCells;
    QVector<QVector<QWidget *>> m_rowCells;
};

} // namespace

MarkdownView::MarkdownView(const KiteTheme &theme, QWidget *parent)
    : QWidget(parent), m_theme(theme)
{
    setAttribute(Qt::WA_TranslucentBackground);
    setFocusPolicy(Qt::StrongFocus);
    buildUi();
    applyTheme(theme);
}

void MarkdownView::buildUi()
{
    auto *rootLay = new QVBoxLayout(this);
    rootLay->setContentsMargins(0, 0, 0, 0);
    rootLay->setSpacing(0);

    // ── READER HEADER BAR ────────────────────────────────────────────────────
    m_toolbar = new QWidget(this);
    m_toolbar->setFixedHeight(48);
    m_toolbar->setAttribute(Qt::WA_TranslucentBackground);
    auto *tbLay = new QHBoxLayout(m_toolbar);
    tbLay->setContentsMargins(14, 0, 14, 0);
    tbLay->setSpacing(10);

    m_backBtn = new QPushButton(QStringLiteral("\uf060"), m_toolbar);
    m_backBtn->setFixedSize(28, 28);
    m_backBtn->setFocusPolicy(Qt::NoFocus);
    m_backBtn->setCursor(Qt::PointingHandCursor);
    m_backBtn->setToolTip(QStringLiteral("Back (Esc / q)"));
    connect(m_backBtn, &QPushButton::clicked, this, &MarkdownView::backRequested);
    tbLay->addWidget(m_backBtn, 0, Qt::AlignVCenter);

    m_contextLbl = new QLabel(QStringLiteral("HOWTO.md"), m_toolbar);
    tbLay->addWidget(m_contextLbl, 0, Qt::AlignVCenter);

    m_sectionLbl = new QLabel(m_toolbar);
    m_sectionLbl->setVisible(false);
    tbLay->addWidget(m_sectionLbl, 1, Qt::AlignVCenter);

    tbLay->addStretch(1);

    m_outlineToggleBtn = new QPushButton(QStringLiteral("\uf0cb  Outline"), m_toolbar);
    m_outlineToggleBtn->setFocusPolicy(Qt::NoFocus);
    m_outlineToggleBtn->setCursor(Qt::PointingHandCursor);
    m_outlineToggleBtn->setToolTip(QStringLiteral("Toggle section outline (o)"));
    connect(m_outlineToggleBtn, &QPushButton::clicked, this, &MarkdownView::toggleOutline);
    tbLay->addWidget(m_outlineToggleBtn, 0, Qt::AlignVCenter);

    rootLay->addWidget(m_toolbar);

    m_progressBar = new MdProgressLine(this);
    rootLay->addWidget(m_progressBar);

    // ── BODY: SCROLLABLE DOCUMENT + COLLAPSIBLE OUTLINE ──────────────────────
    m_bodyWrap = new QWidget(this);
    m_bodyWrap->setAttribute(Qt::WA_TranslucentBackground);
    auto *bodyLay = new QHBoxLayout(m_bodyWrap);
    bodyLay->setContentsMargins(0, 0, 0, 0);
    bodyLay->setSpacing(0);

    m_scrollArea = new QScrollArea(m_bodyWrap);
    m_scrollArea->setFrameShape(QFrame::NoFrame);
    m_scrollArea->setWidgetResizable(true);
    m_scrollArea->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_scrollArea->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    m_scrollArea->setFocusPolicy(Qt::NoFocus);
    m_scrollArea->viewport()->setAutoFillBackground(false);
    m_scrollArea->viewport()->setAttribute(Qt::WA_TranslucentBackground);
    connect(m_scrollArea->verticalScrollBar(), &QScrollBar::valueChanged, this, [this]() {
        updateScrollProgress();
        updateOutlineHighlight();
    });
    connect(m_scrollArea->verticalScrollBar(), &QScrollBar::rangeChanged, this, [this]() {
        updateScrollProgress();
        updateOutlineHighlight();
    });

    m_scrollCanvas = new QWidget(m_scrollArea);
    m_scrollCanvas->setAttribute(Qt::WA_TranslucentBackground);
    m_canvasLayout = new QVBoxLayout(m_scrollCanvas);
    m_canvasLayout->setContentsMargins(28, 18, 28, 28);
    m_canvasLayout->setSpacing(0);

    m_docColumn = new QWidget(m_scrollCanvas);
    m_docColumn->setAttribute(Qt::WA_TranslucentBackground);
    m_docLayout = new QVBoxLayout(m_docColumn);
    m_docLayout->setContentsMargins(0, 0, 0, 0);
    m_docLayout->setSpacing(12);

    m_canvasLayout->addWidget(m_docColumn);
    m_canvasLayout->addStretch(1);
    m_scrollArea->setWidget(m_scrollCanvas);
    bodyLay->addWidget(m_scrollArea, 1);

    // Standardized collapsible Outline sidebar
    m_outlinePanel = new QWidget(m_bodyWrap);
    m_outlinePanel->setObjectName(QStringLiteral("kiteOutlinePanel"));
    m_outlinePanel->setAttribute(Qt::WA_StyledBackground, true);
    m_outlinePanel->setFixedWidth(216);
    m_outlinePanel->setVisible(false);
    auto *outRoot = new QVBoxLayout(m_outlinePanel);
    outRoot->setContentsMargins(8, 12, 8, 12);
    outRoot->setSpacing(6);

    auto *outTitle = new QLabel(QStringLiteral("Outline"), m_outlinePanel);
    outTitle->setProperty("kiteOutlineHdr", true);
    outRoot->addWidget(outTitle);

    auto *outScroll = new QScrollArea(m_outlinePanel);
    outScroll->setFrameShape(QFrame::NoFrame);
    outScroll->setWidgetResizable(true);
    outScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    outScroll->setFocusPolicy(Qt::NoFocus);
    outScroll->viewport()->setAutoFillBackground(false);
    outScroll->viewport()->setAttribute(Qt::WA_TranslucentBackground);

    auto *outListWrap = new QWidget(outScroll);
    outListWrap->setAttribute(Qt::WA_TranslucentBackground);
    m_outlineLayout = new QVBoxLayout(outListWrap);
    m_outlineLayout->setContentsMargins(0, 0, 0, 0);
    m_outlineLayout->setSpacing(2);
    m_outlineLayout->addStretch(1);
    outScroll->setWidget(outListWrap);
    outRoot->addWidget(outScroll, 1);

    bodyLay->addWidget(m_outlinePanel);
    rootLay->addWidget(m_bodyWrap, 1);

    m_scrollAnim = new QVariantAnimation(this);
    m_scrollAnim->setDuration(115);
    m_scrollAnim->setEasingCurve(QEasingCurve::OutCubic);
    connect(m_scrollAnim, &QVariantAnimation::valueChanged, this, [this](const QVariant &v) {
        if (QScrollBar *vb = m_scrollArea->verticalScrollBar()) {
            vb->setValue(v.toInt());
        }
    });
}

void MarkdownView::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    setFont(KiteTheme::pixelFont(theme.searchFontFamily, 14, QFont::Normal));

    m_scrollArea->setStyleSheet(QStringLiteral(
        "QScrollArea { background: transparent; border: none; }"
        "QScrollBar:vertical { width: 5px; background: transparent; margin: 6px 2px; }"
        "QScrollBar::handle:vertical { background: %1; border-radius: 2px; min-height: 28px; }"
        "QScrollBar::handle:vertical:hover { background: %2; }"
        "QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical { height: 0px; }")
                                    .arg(KiteTheme::withAlpha(theme.text, 0.16).name(QColor::HexArgb),
                                         KiteTheme::withAlpha(theme.text, 0.30).name(QColor::HexArgb)));

    m_outlinePanel->setStyleSheet(QStringLiteral(
        "QWidget#kiteOutlinePanel { border-left: 1px solid %1; background: transparent; }")
                                      .arg(KiteTheme::withAlpha(theme.text, 0.08).name(QColor::HexArgb)));

    if (auto *outHdr = m_outlinePanel->findChild<QLabel *>()) {
        outHdr->setFont(KiteTheme::pixelFont(theme.resFontFamily, 12, QFont::Bold));
        outHdr->setStyleSheet(QStringLiteral("color: %1; padding: 0 8px 2px 8px; background: transparent;")
                                  .arg(KiteTheme::withAlpha(theme.text, 0.56).name(QColor::HexArgb)));
    }

    updateToolbarStyles();
    if (!m_rawMarkdown.isEmpty()) {
        rebuildDocumentWidgets();
        rebuildOutline();
    }
    updateScrollProgress();
}

void MarkdownView::updateToolbarStyles()
{
    m_backBtn->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 14, QFont::Normal));
    m_backBtn->setStyleSheet(QStringLiteral(
        "QPushButton { background: transparent; color: %1; border: none; border-radius: 6px; }"
        "QPushButton:hover { background: %2; color: %3; }")
                                 .arg(m_theme.muted.name(),
                                      KiteTheme::withAlpha(m_theme.text, 0.08).name(QColor::HexArgb),
                                      m_theme.text.name()));

    m_contextLbl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 12, QFont::Medium));
    m_contextLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.text.name()));

    m_sectionLbl->setFont(KiteTheme::pixelFont(m_theme.searchFontFamily, 12, QFont::Normal));
    m_sectionLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;")
                                    .arg(KiteTheme::withAlpha(m_theme.muted, 0.85).name(QColor::HexArgb)));

    // Standardized FilterButton-style surface — NO color change when Outline is active
    const qreal bgAlpha = m_outlineOpen ? 0.11 : 0.045;
    const qreal borderAlpha = m_outlineOpen ? 0.18 : 0.13;
    const QString outlineBtnCss = QStringLiteral(
        "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 3px 10px; min-height: 22px; }"
        "QPushButton:hover { background: %4; border-color: %5; color: %6; }"
        "QPushButton:pressed { background: %7; }")
                                      .arg(KiteTheme::withAlpha(m_theme.text, bgAlpha).name(QColor::HexArgb),
                                           (m_outlineOpen ? m_theme.text : KiteTheme::withAlpha(m_theme.text, 0.86)).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(m_theme.text, borderAlpha).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(m_theme.text, 0.09).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(m_theme.text, 0.18).name(QColor::HexArgb),
                                           m_theme.text.name(),
                                           m_theme.selected.name());

    m_outlineToggleBtn->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 12, QFont::Medium));
    m_outlineToggleBtn->setStyleSheet(outlineBtnCss);
}

void MarkdownView::setMarkdownContent(const QString &md, const QString &docId)
{
    m_rawMarkdown = md;
    m_docId = docId.trimmed();
    m_pendingG = false;

    m_doc = KiteMarkdown::parse(md);
    m_contextLbl->setText(m_docId.isEmpty() ? QStringLiteral("HOWTO.md") : (m_docId + QStringLiteral(" / HOWTO.md")));
    m_sectionLbl->setVisible(false);

    rebuildDocumentWidgets();
    rebuildOutline();
    updateToolbarStyles();
    updateCanvasMargins();

    if (m_scrollAnim) m_scrollAnim->stop();
    if (QScrollBar *vb = m_scrollArea->verticalScrollBar()) {
        vb->setValue(0);
    }
    updateScrollProgress();
    updateOutlineHighlight();
}

void MarkdownView::rebuildDocumentWidgets()
{
    m_headings.clear();
    m_anchorMap.clear();

    while (QLayoutItem *item = m_docLayout->takeAt(0)) {
        if (QWidget *w = item->widget()) {
            w->deleteLater();
        }
        delete item;
    }

    auto linkHandler = [this](const QString &href) { handleLinkActivated(href); };
    auto copiedHandler = [this](const QString &preview) { emit copiedText(preview); };

    const QFont paraFont = KiteTheme::pixelFont(m_theme.searchFontFamily, 14, QFont::Normal);
    const QColor paraCol = KiteTheme::withAlpha(m_theme.text, 0.90);

    for (const auto &b : m_doc.blocks) {
        QWidget *w = nullptr;

        switch (b.kind) {
        case MdBlock::Kind::Heading: {
            w = new MdHeadingWidget(b.level, b.text, m_theme, linkHandler, m_docColumn);
            m_headings.append({b.level, b.text, b.slug, w});
            if (!b.slug.isEmpty()) {
                m_anchorMap.insert(b.slug, w);
            }
            break;
        }
        case MdBlock::Kind::Paragraph: {
            auto *rt = new RichTextBlock(paraFont, paraCol, m_theme, linkHandler, m_docColumn);
            rt->setInlineMarkdown(b.text, m_theme, paraCol, 12, 156.0, Qt::AlignLeft);
            w = rt;
            break;
        }
        case MdBlock::Kind::CodeBlock: {
            w = new MdCodeBlockWidget(b.text, b.lang, m_theme, copiedHandler, m_docColumn);
            break;
        }
        case MdBlock::Kind::Blockquote: {
            w = new MdQuoteWidget(b, m_theme, linkHandler, m_docColumn);
            break;
        }
        case MdBlock::Kind::List: {
            w = new MdListWidget(b, m_theme, linkHandler, m_docColumn);
            break;
        }
        case MdBlock::Kind::Table: {
            w = new MdTableWidget(b, m_theme, linkHandler, m_docColumn);
            break;
        }
        case MdBlock::Kind::HorizontalRule: {
            w = new MdRuleWidget(KiteTheme::withAlpha(m_theme.text, 0.10), m_docColumn);
            break;
        }
        }

        if (w) {
            m_docLayout->addWidget(w);
        }
    }

    m_outlineToggleBtn->setVisible(m_headings.size() >= 2);
    if (m_headings.size() < 2 && m_outlineOpen) {
        m_outlineOpen = false;
        m_outlinePanel->setVisible(false);
    }
}

void MarkdownView::rebuildOutline()
{
    m_outlineButtons.clear();
    m_activeHeadingIdx = -1;

    while (m_outlineLayout->count() > 1) {
        QLayoutItem *item = m_outlineLayout->takeAt(0);
        if (QWidget *w = item->widget()) {
            w->deleteLater();
        }
        delete item;
    }

    for (int i = 0; i < m_headings.size(); ++i) {
        const auto &h = m_headings.at(i);
        const QString label = KiteMarkdown::inlinePlainText(h.text);

        auto *btn = new QPushButton(label, m_outlinePanel);
        btn->setFocusPolicy(Qt::NoFocus);
        btn->setCursor(Qt::PointingHandCursor);
        btn->setToolTip(label);

        const int indent = std::max(0, h.level - 1) * 10;
        btn->setProperty("kiteOutlineIndent", indent);
        btn->setProperty("kiteOutlineLevel", h.level);

        connect(btn, &QPushButton::clicked, this, [this, i]() {
            if (i >= 0 && i < m_headings.size() && m_headings.at(i).widget) {
                const int targetY = std::max(0, m_headings.at(i).widget->y() - 12);
                smoothScrollTo(targetY);
            }
        });
        m_outlineLayout->insertWidget(m_outlineLayout->count() - 1, btn);
        m_outlineButtons.append(btn);
    }

    updateOutlineHighlight();
}

void MarkdownView::updateOutlineHighlight()
{
    if (m_headings.isEmpty()) return;

    const int scrollY = m_scrollArea->verticalScrollBar() ? m_scrollArea->verticalScrollBar()->value() : 0;
    int active = 0;
    for (int i = 0; i < m_headings.size(); ++i) {
        if (m_headings.at(i).widget && m_headings.at(i).widget->y() <= scrollY + 36) {
            active = i;
        }
    }

    m_activeHeadingIdx = active;
    if (scrollY > 44 && active >= 0 && active < m_headings.size()) {
        m_sectionLbl->setText(QStringLiteral("›  ") + KiteMarkdown::inlinePlainText(m_headings.at(active).text));
        m_sectionLbl->setVisible(true);
    } else {
        m_sectionLbl->setVisible(false);
    }

    if (m_outlineButtons.isEmpty()) return;

    const QString selBg = m_theme.selected.name();
    const QString hovBg = KiteTheme::withAlpha(m_theme.selected, 0.65).name(QColor::HexArgb);

    for (int i = 0; i < m_outlineButtons.size(); ++i) {
        auto *btn = m_outlineButtons.at(i);
        const int indent = btn->property("kiteOutlineIndent").toInt();
        const int lvl = btn->property("kiteOutlineLevel").toInt();
        const bool isActive = (i == active);

        btn->setFont(KiteTheme::pixelFont(
            m_theme.searchFontFamily,
            lvl == 1 ? 12 : 11,
            (isActive || lvl == 1) ? QFont::DemiBold : QFont::Normal));

        if (isActive) {
            btn->setStyleSheet(QStringLiteral(
                "QPushButton { text-align: left; background: %1; color: %2; border: none; "
                "border-radius: 6px; padding: 6px 8px 6px %3px; }")
                                   .arg(selBg, m_theme.text.name())
                                   .arg(8 + indent));
        } else {
            btn->setStyleSheet(QStringLiteral(
                "QPushButton { text-align: left; background: transparent; color: %1; border: none; "
                "border-radius: 6px; padding: 6px 8px 6px %2px; }"
                "QPushButton:hover { background: %3; color: %4; }")
                                   .arg(KiteTheme::withAlpha(m_theme.muted, lvl <= 2 ? 0.95 : 0.78).name(QColor::HexArgb))
                                   .arg(8 + indent)
                                   .arg(hovBg, m_theme.text.name()));
        }
    }
}

void MarkdownView::updateCanvasMargins()
{
    if (!m_scrollArea || !m_canvasLayout) return;
    const int avail = std::max(320, m_scrollArea->viewport()->width());
    const int maxCol = 690;
    const int sidePad = std::max(24, (avail - maxCol) / 2);
    m_canvasLayout->setContentsMargins(sidePad, 18, sidePad, 28);
}

void MarkdownView::updateScrollProgress()
{
    if (!m_scrollArea || !m_progressBar) return;
    QScrollBar *vb = m_scrollArea->verticalScrollBar();
    const int maxVal = vb ? vb->maximum() : 0;
    m_scrollRatio = (maxVal > 0) ? (double(vb->value()) / double(maxVal)) : 0.0;
    static_cast<MdProgressLine *>(m_progressBar)
        ->setState(m_scrollRatio,
                   KiteTheme::withAlpha(m_theme.text, 0.08),
                   KiteTheme::withAlpha(m_theme.text, 0.28));
}

void MarkdownView::smoothScrollTo(int targetY)
{
    QScrollBar *vb = m_scrollArea->verticalScrollBar();
    if (!vb) return;
    const int clamped = std::clamp(targetY, vb->minimum(), vb->maximum());
    if (!isVisible()) {
        vb->setValue(clamped);
        return;
    }
    m_scrollAnim->stop();
    m_scrollAnim->setStartValue(vb->value());
    m_scrollAnim->setEndValue(clamped);
    m_scrollAnim->start();
}

void MarkdownView::scrollByPixels(int deltaY)
{
    QScrollBar *vb = m_scrollArea->verticalScrollBar();
    if (!vb) return;
    const int baseY = m_scrollAnim->state() == QAbstractAnimation::Running
        ? m_scrollAnim->endValue().toInt()
        : vb->value();
    smoothScrollTo(baseY + deltaY);
}

void MarkdownView::scrollByPage(double fraction)
{
    const int step = int(std::round(std::max(140, m_scrollArea->viewport()->height()) * fraction));
    scrollByPixels(step);
}

void MarkdownView::scrollToEdge(bool toBottom)
{
    QScrollBar *vb = m_scrollArea->verticalScrollBar();
    if (!vb) return;
    smoothScrollTo(toBottom ? vb->maximum() : vb->minimum());
}

void MarkdownView::toggleOutline()
{
    if (m_headings.size() < 2) return;
    m_outlineOpen = !m_outlineOpen;
    m_outlinePanel->setVisible(m_outlineOpen);
    updateToolbarStyles();
    QTimer::singleShot(0, this, [this]() { updateCanvasMargins(); });
}

void MarkdownView::jumpSection(int delta)
{
    if (m_headings.isEmpty()) return;
    const int cur = (m_activeHeadingIdx < 0) ? 0 : m_activeHeadingIdx;
    const int next = std::clamp(cur + delta, 0, int(m_headings.size()) - 1);
    if (QWidget *w = m_headings.at(next).widget) {
        smoothScrollTo(std::max(0, w->y() - 12));
    }
}

bool MarkdownView::scrollToAnchor(const QString &slug)
{
    QString key = slug.trimmed();
    if (key.startsWith(QLatin1Char('#'))) key = key.mid(1);
    key = key.toLower();
    if (QWidget *target = m_anchorMap.value(key, nullptr)) {
        smoothScrollTo(std::max(0, target->y() - 12));
        return true;
    }
    return false;
}

void MarkdownView::handleLinkActivated(const QString &href)
{
    if (href.startsWith(QLatin1Char('#'))) {
        scrollToAnchor(href);
        return;
    }
    const QUrl url(href);
    if (url.isValid() && (url.scheme() == QLatin1String("http") || url.scheme() == QLatin1String("https"))) {
        QDesktopServices::openUrl(url);
    }
}

bool MarkdownView::handleReaderKey(QKeyEvent *ev)
{
    const int k = ev->key();
    const auto mods = ev->modifiers();
    const bool ctrl = mods.testFlag(Qt::ControlModifier);
    const bool shift = mods.testFlag(Qt::ShiftModifier);

    if (ctrl && k == Qt::Key_K) {
        m_pendingG = false;
        emit actionsRequested();
        return true;
    }
    if (k == Qt::Key_Escape || (k == Qt::Key_Q && !ctrl)) {
        m_pendingG = false;
        emit backRequested();
        return true;
    }
    if (k == Qt::Key_O && !ctrl) {
        m_pendingG = false;
        toggleOutline();
        return true;
    }
    if (k == Qt::Key_BracketRight && !ctrl) {
        m_pendingG = false;
        jumpSection(1);
        return true;
    }
    if (k == Qt::Key_BracketLeft && !ctrl) {
        m_pendingG = false;
        jumpSection(-1);
        return true;
    }

    if (m_pendingG) {
        m_pendingG = false;
        if (k == Qt::Key_G && !shift && !ctrl) {
            scrollToEdge(false);
            return true;
        }
    }
    if (k == Qt::Key_G && !ctrl) {
        if (shift) {
            scrollToEdge(true);
        } else {
            m_pendingG = true;
        }
        return true;
    }
    m_pendingG = false;

    if ((k == Qt::Key_J && !ctrl) || k == Qt::Key_Down) {
        scrollByPixels(56);
        return true;
    }
    if ((k == Qt::Key_K && !ctrl) || k == Qt::Key_Up) {
        scrollByPixels(-56);
        return true;
    }
    if ((ctrl && k == Qt::Key_D) || k == Qt::Key_PageDown) {
        scrollByPage(0.5);
        return true;
    }
    if ((ctrl && k == Qt::Key_U) || k == Qt::Key_PageUp) {
        scrollByPage(-0.5);
        return true;
    }
    if (k == Qt::Key_Space) {
        scrollByPage(shift ? -0.5 : 0.5);
        return true;
    }
    if (k == Qt::Key_Home) {
        scrollToEdge(false);
        return true;
    }
    if (k == Qt::Key_End) {
        scrollToEdge(true);
        return true;
    }
    return false;
}

void MarkdownView::resizeEvent(QResizeEvent *ev)
{
    QWidget::resizeEvent(ev);
    updateCanvasMargins();
    updateScrollProgress();
}

#include "markdown_view.moc"
