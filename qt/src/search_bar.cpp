#include "search_bar.h"
#include "kite_models.h"

#include <QHBoxLayout>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QProxyStyle>
#include <QStyleFactory>
#include <QStyleOptionFrame>
#include <QTextLayout>
#include <algorithm>
#include <cmath>

class KiteLineEditStyle : public QProxyStyle {
public:
    explicit KiteLineEditStyle()
        : QProxyStyle(QStyleFactory::create(QStringLiteral("Fusion")))
    {
    }

    bool hideCaret = false;

    int pixelMetric(PixelMetric metric, const QStyleOption *opt, const QWidget *w) const override
    {
        if (metric == PM_TextCursorWidth) {
            return hideCaret ? 0 : 2;
        }
        if (metric == PM_DefaultFrameWidth) {
            return 0;
        }
        return QProxyStyle::pixelMetric(metric, opt, w);
    }

    int styleHint(StyleHint hint, const QStyleOption *opt, const QWidget *w, QStyleHintReturn *ret) const override
    {
        if (hint == SH_LineEdit_PasswordCharacter) {
            return 0x2022;
        }
        return QProxyStyle::styleHint(hint, opt, w, ret);
    }

    void drawPrimitive(PrimitiveElement pe, const QStyleOption *opt, QPainter *p, const QWidget *w) const override
    {
        if (pe == PE_PanelLineEdit || pe == PE_FrameLineEdit || pe == PE_FrameFocusRect) {
            return;
        }
        QProxyStyle::drawPrimitive(pe, opt, p, w);
    }
};

KiteLineEdit::KiteLineEdit(QWidget *parent)
    : QLineEdit(parent)
{
    setFrame(false);
    setTextMargins(0, 0, 0, 0);
    setAttribute(Qt::WA_MacShowFocusRect, false);
    setAttribute(Qt::WA_TranslucentBackground);
    setAutoFillBackground(false);
    m_style = new KiteLineEditStyle();
    m_style->setParent(this);
    setStyle(m_style);

    connect(this, &QLineEdit::cursorPositionChanged, this, [this](int, int) {
        if (m_cursorStyle != QLatin1String("caret")) update();
    });
    connect(this, &QLineEdit::textChanged, this, [this](const QString &) {
        if (m_cursorStyle != QLatin1String("caret")) update();
    });
    connect(this, &QLineEdit::selectionChanged, this, [this]() {
        if (m_cursorStyle != QLatin1String("caret")) update();
    });
}

void KiteLineEdit::setTheme(const KiteTheme &theme)
{
    m_accent = theme.accent;
    m_textCol = theme.text;
    m_bgCol = theme.searchBg;
    setFont(KiteTheme::pixelFont(theme.searchFontFamily, theme.searchFontSize, QFont::Medium));
    QPalette pal = palette();
    pal.setColor(QPalette::Text, theme.text);
    pal.setColor(QPalette::PlaceholderText, KiteTheme::withAlpha(theme.text, 0.45));
    pal.setColor(QPalette::Highlight, KiteTheme::withAlpha(theme.text, 0.20));
    pal.setColor(QPalette::HighlightedText, theme.text);
    pal.setColor(QPalette::Base, Qt::transparent);
    pal.setColor(QPalette::Window, Qt::transparent);
    setPalette(pal);
    update();
}

void KiteLineEdit::setKeyInterceptor(std::function<bool(QKeyEvent *)> cb)
{
    m_keyInterceptor = std::move(cb);
}

void KiteLineEdit::setCursorVisualMode(const QString &cursorStyle, const QColor &accent, const QColor &textCol, const QColor &bgCol)
{
    const QString clean = cursorStyle.isEmpty() ? QStringLiteral("caret") : cursorStyle;
    const bool nextHide = (clean != QLatin1String("caret"));
    if (m_style) {
        m_style->hideCaret = nextHide;
    }
    if (m_cursorStyle != clean || m_accent != accent || m_textCol != textCol || m_bgCol != bgCol) {
        m_cursorStyle = clean;
        m_accent = accent;
        m_textCol = textCol;
        m_bgCol = bgCol;
    }
    update();
}

bool KiteLineEdit::event(QEvent *ev)
{
    if (ev->type() == QEvent::ShortcutOverride && m_keyInterceptor) {
        auto *ke = static_cast<QKeyEvent *>(ev);
        if (ke->key() == Qt::Key_Escape
            || ke->modifiers().testFlag(Qt::ControlModifier)
            || ke->modifiers().testFlag(Qt::AltModifier)) {
            ke->accept();
            return true;
        }
    }
    if (ev->type() == QEvent::KeyPress && m_keyInterceptor) {
        auto *ke = static_cast<QKeyEvent *>(ev);
        if (m_keyInterceptor(ke)) {
            ke->accept();
            return true;
        }
    }
    return QLineEdit::event(ev);
}

void KiteLineEdit::keyPressEvent(QKeyEvent *ev)
{
    QLineEdit::keyPressEvent(ev);
}

void KiteLineEdit::paintEvent(QPaintEvent *ev)
{
    QLineEdit::paintEvent(ev);

    if (m_cursorStyle != QLatin1String("block") || isReadOnly()) {
        return;
    }

    QStyleOptionFrame opt;
    initStyleOption(&opt);
    const QRect contents = style()->subElementRect(QStyle::SE_LineEditContents, &opt, this);
    const QRect inner = contents.adjusted(2, 1, -2, -1);
    if (!inner.isValid()) {
        return;
    }

    const QString t = (echoMode() == QLineEdit::Normal) ? text() : displayText();
    const QFont f = font();
    const QFontMetricsF fm(f);

    QTextLayout tl(t, f);
    tl.beginLayout();
    QTextLine line = tl.createLine();
    tl.endLayout();

    const qreal lineH = std::max<qreal>(fm.height(), line.isValid() ? line.height() : fm.height());
    const qreal textY = inner.y() + std::max<qreal>(0.0, (inner.height() - lineH) / 2.0);
    const int by = int(std::max<qreal>(inner.y(), textY + std::round(fm.ascent() * 0.05)));
    const int bottom = int(std::min<qreal>(height() - 1.0, textY + std::round(fm.ascent() + fm.descent() * 0.75)));
    const int bh = std::max(14, bottom - by);

    QColor blockColor = m_textCol.isValid() ? m_textCol.darker(122) : QColor(QStringLiteral("#c8cad0"));
    blockColor.setAlpha(135);
    QColor outlineColor = blockColor;
    outlineColor.setAlpha(120);
    const double lum = 0.2126 * blockColor.redF() + 0.7152 * blockColor.greenF() + 0.0722 * blockColor.blueF();
    QColor ink = (lum > 0.45)
        ? (m_bgCol.isValid() ? m_bgCol.darker(140) : QColor(QStringLiteral("#141519")))
        : QColor(QStringLiteral("#f1f2f5"));
    ink.setAlpha(255);

    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, false);

    if (t.isEmpty()) {
        const QString ph = placeholderText();
        const qreal firstW = !ph.isEmpty()
            ? fm.horizontalAdvance(ph.at(0))
            : fm.horizontalAdvance(QLatin1Char('n'));
        const int bw = std::max(10, int(std::round(firstW)));
        const QRect blockRect(inner.x(), by, bw, bh);
        if (!hasFocus()) {
            p.setPen(QPen(outlineColor, 1));
            p.drawRect(blockRect.adjusted(0, 0, -1, -1));
            return;
        }
        p.fillRect(blockRect, blockColor);
        if (!ph.isEmpty()) {
            QTextLayout ptl(ph, f);
            ptl.beginLayout();
            ptl.createLine();
            ptl.endLayout();
            p.setClipRect(blockRect);
            p.setPen(ink);
            ptl.draw(&p, QPointF(inner.x(), textY));
        }
        return;
    }

    const int tLen = int(t.size());
    const int pos = std::clamp(cursorPosition(), 0, tLen);
    int nextPos = pos;
    if (pos < tLen) {
        nextPos = pos + (t.at(pos).isHighSurrogate() && pos + 1 < tLen ? 2 : 1);
    }

    const qreal xStart = line.isValid() ? line.cursorToX(pos) : 0.0;
    const qreal xEnd = (pos < tLen && line.isValid())
        ? line.cursorToX(nextPos)
        : (xStart + fm.horizontalAdvance(QLatin1Char('n')));

    qreal textOriginX = inner.x();
    if (line.isValid() && line.naturalTextWidth() > inner.width()) {
        const QRect cr = cursorRect();
        const qreal curCenterX = cr.x() + (cr.width() / 2.0) + 0.5;
        textOriginX = curCenterX - xStart;
    }

    qreal gx0 = textOriginX + xStart;
    qreal gx1 = textOriginX + xEnd;
    if (gx1 < gx0) std::swap(gx0, gx1);
    const qreal rawW = gx1 - gx0;
    const qreal minW = 8.0;
    if (rawW < minW) {
        const qreal pad = (minW - rawW) * 0.5;
        gx0 -= pad;
        gx1 += pad;
    }
    const int bx = std::max(inner.x() - 1, int(std::floor(gx0)));
    const int bw = std::max(8, int(std::ceil(gx1)) - bx);
    const QRect blockRect(bx, by, bw, bh);

    p.setClipRect(inner.adjusted(-2, 0, 2, 0));
    if (!hasFocus()) {
        p.setPen(QPen(outlineColor, 1));
        p.drawRect(blockRect.adjusted(0, 0, -1, -1));
        return;
    }

    p.fillRect(blockRect, blockColor);
    p.setClipRect(blockRect);
    p.setPen(ink);
    tl.draw(&p, QPointF(textOriginX, textY));
}

SearchLeadButton::SearchLeadButton(QWidget *parent)
    : QWidget(parent)
{
    setFixedSize(28, 28);
    setAttribute(Qt::WA_TranslucentBackground);
}

void SearchLeadButton::setIconState(
    const QString &glyph, const QFont &font, const QColor &color, bool interactive, const QColor &hoverBg, const QColor &hoverFg)
{
    m_glyph = glyph;
    m_font = font;
    m_color = color;
    m_interactive = interactive;
    m_hoverBg = hoverBg;
    m_hoverFg = hoverFg;
    setCursor(interactive ? Qt::PointingHandCursor : Qt::ArrowCursor);
    update();
}

void SearchLeadButton::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);
    if (m_interactive && m_hovered) {
        QPainterPath path;
        path.addRoundedRect(QRectF(rect()), 6, 6);
        p.fillPath(path, m_hoverBg);
    }
    p.setFont(m_font);
    p.setPen((m_interactive && m_hovered) ? m_hoverFg : m_color);
    p.drawText(rect(), Qt::AlignCenter, m_glyph);
}

void SearchLeadButton::enterEvent(QEnterEvent *)
{
    m_hovered = true;
    if (m_interactive) update();
}

void SearchLeadButton::leaveEvent(QEvent *)
{
    m_hovered = false;
    if (m_interactive) update();
}

void SearchLeadButton::mousePressEvent(QMouseEvent *ev)
{
    if (m_interactive && ev->button() == Qt::LeftButton) {
        emit clicked();
    }
}

FilterButton::FilterButton(QWidget *parent)
    : QWidget(parent)
{
    setAttribute(Qt::WA_TranslucentBackground);
    setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::NoFocus);
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
}

void FilterButton::setState(
    const QString &label, const QFont &textFont, const QColor &textCol,
    const QColor &mutedCol, const QColor &accentCol, bool menuOpen)
{
    m_label = label;
    m_font = textFont;
    m_textCol = textCol;
    m_mutedCol = mutedCol;
    m_accentCol = accentCol;
    m_menuOpen = menuOpen;
    updateGeometry();
    update();
}

void FilterButton::setMenuOpen(bool open)
{
    if (m_menuOpen != open) {
        m_menuOpen = open;
        update();
    }
}

QSize FilterButton::sizeHint() const
{
    const QFontMetrics fm(m_font);
    const int textW = fm.horizontalAdvance(m_label.isEmpty() ? QStringLiteral("All Types") : m_label);
    return QSize(std::clamp(textW + 42, 126, 190), 32);
}

void FilterButton::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);

    const qreal bgAlpha = m_menuOpen ? 0.11 : (m_hovered ? 0.08 : 0.045);
    const QColor borderCol = KiteTheme::withAlpha(m_textCol, m_menuOpen ? 0.18 : 0.13);

    const QRectF r = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    QPainterPath path;
    path.addRoundedRect(r, 6.0, 6.0);
    p.fillPath(path, KiteTheme::withAlpha(m_textCol, bgAlpha));
    p.setPen(QPen(borderCol, 1.0));
    p.drawPath(path);

    p.setFont(m_font);
    p.setPen(m_textCol);
    p.drawText(QRect(11, 0, width() - 32, height()), Qt::AlignLeft | Qt::AlignVCenter, m_label);

    const QString chev = m_menuOpen ? QStringLiteral("\uf077") : QStringLiteral("\uf078");
    p.setFont(KiteUiUtil::glyphFont(chev, 11));
    p.setPen(m_mutedCol);
    p.drawText(QRect(width() - 24, 0, 16, height()), Qt::AlignCenter, chev);
}

void FilterButton::enterEvent(QEnterEvent *) { m_hovered = true; update(); }
void FilterButton::leaveEvent(QEvent *) { m_hovered = false; update(); }
void FilterButton::mousePressEvent(QMouseEvent *ev)
{
    if (ev->button() == Qt::LeftButton) {
        emit clicked();
    }
}

SearchBar::SearchBar(const KiteTheme &theme, QWidget *parent)
    : QWidget(parent), m_theme(theme)
{
    setAttribute(Qt::WA_TranslucentBackground);
    auto *layout = new QHBoxLayout(this);
    layout->setContentsMargins(theme.searchPadding, 0, std::max(8, theme.searchPadding - 2), 0);
    layout->setSpacing(12);

    m_leadBtn = new SearchLeadButton(this);
    connect(m_leadBtn, &SearchLeadButton::clicked, this, [this]() {
        if (m_isStage) emit backClicked();
    });
    layout->addWidget(m_leadBtn, 0, Qt::AlignVCenter);

    m_entry = new KiteLineEdit(this);
    m_entry->setPlaceholderText(theme.searchPlaceholder);
    connect(m_entry, &QLineEdit::textEdited, this, &SearchBar::textEditedByUser);
    layout->addWidget(m_entry, 1);

    m_filterBtn = new FilterButton(this);
    m_filterBtn->setVisible(false);
    connect(m_filterBtn, &FilterButton::clicked, this, &SearchBar::filterClicked);
    layout->addWidget(m_filterBtn, 0, Qt::AlignVCenter);

    m_animTimer = new QTimer(this);
    m_animTimer->setTimerType(Qt::PreciseTimer);
    m_animTimer->setInterval(16);
    connect(m_animTimer, &QTimer::timeout, this, [this]() {
        const qint64 elapsed = m_animClock.elapsed();
        if (elapsed < 45) return;
        const double cycleMs = 950.0;
        const double t = std::fmod(double(elapsed - 45) / cycleMs, 1.0);
        // Smooth ease-in-out glide across the track
        m_progressPhase = 0.5 - 0.5 * std::cos(t * 3.14159265358979323846);
        update(0, height() - 4, width(), 4);
    });

    applyTheme(theme);
    setBackMode(false);
}

void SearchBar::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    setFixedHeight(theme.searchHeight);
    if (auto *lay = qobject_cast<QHBoxLayout *>(layout())) {
        lay->setContentsMargins(theme.searchPadding, 0, std::max(8, theme.searchPadding - 2), 0);
        lay->setSpacing(12);
    }
    m_entry->setTheme(theme);
    setBackMode(m_isStage, m_isDetail);

    m_filterBtn->setState(
        m_filterLabel,
        KiteTheme::pixelFont(theme.resFontFamily, 13, QFont::Medium),
        theme.text,
        theme.muted,
        theme.accent,
        m_filterBtn->isMenuOpen());
    update();
}

void SearchBar::setBackMode(bool isStage, bool isDetail)
{
    m_isStage = isStage;
    m_isDetail = isDetail;
    const QString glyph = isStage ? QStringLiteral("\uf060") : QStringLiteral("\uf002");
    m_leadBtn->setIconState(
        glyph,
        KiteUiUtil::glyphFont(glyph, m_theme.searchIconSize),
        m_theme.muted,
        isStage,
        KiteTheme::withAlpha(m_theme.text, isDetail ? 0.10 : 0.08),
        m_theme.text);
}

void SearchBar::setEditable(bool editable)
{
    m_entry->setReadOnly(!editable);
    m_entry->update();
}

void SearchBar::setPlaceholder(const QString &text)
{
    m_entry->setPlaceholderText(text);
}

void SearchBar::setFilterVisible(bool visible, int index)
{
    static const char *labels[] = {"All Types", "Text Only", "Images Only", "File Paths", "Links Only", "Colors Only", "Pinned Only"};
    if (visible) {
        const int clamped = std::clamp(index, 0, 6);
        setFilterLabel(QString::fromLatin1(labels[clamped]));
    }
    m_filterBtn->setVisible(visible);
    if (!visible) {
        m_filterBtn->setMenuOpen(false);
    }
}

void SearchBar::setFilterLabel(const QString &label)
{
    m_filterLabel = label;
    m_filterBtn->setState(
        m_filterLabel,
        KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Medium),
        m_theme.text,
        m_theme.muted,
        m_theme.accent,
        m_filterBtn->isMenuOpen());
}

void SearchBar::setFilterMenuOpen(bool open)
{
    m_filterBtn->setMenuOpen(open);
}

void SearchBar::setLoading(bool loading)
{
    if (m_loading == loading) return;
    m_loading = loading;
    if (loading) {
        m_progressPhase = 0.0;
        m_animClock.restart();
        m_animTimer->start();
    } else {
        m_animTimer->stop();
    }
    update(0, height() - 4, width(), 4);
}

int SearchBar::cursorPosition() const
{
    const QString t = m_entry->text();
    const int utf16Pos = std::clamp(m_entry->cursorPosition(), 0, int(t.size()));
    int scalars = 0;
    int i = 0;
    while (i < utf16Pos) {
        i += (t.at(i).isHighSurrogate() && i + 1 < utf16Pos) ? 2 : 1;
        ++scalars;
    }
    return scalars;
}

void SearchBar::applyInputState(const QString &mode, const QString &cursorStyle, int cursorPos, int selStart, int selEnd)
{
    const QString effective = cursorStyle.isEmpty()
        ? (mode == QLatin1String("normal") ? QStringLiteral("block") : (mode.startsWith(QLatin1String("visual")) ? QStringLiteral("selection") : QStringLiteral("caret")))
        : cursorStyle;
    m_entry->setCursorVisualMode(effective, m_theme.accent, m_theme.text, m_theme.searchBg);

    const QString t = m_entry->text();
    const auto utf16Offset = [&t](int charIdx) -> int {
        int c = 0;
        int i = 0;
        while (i < t.size() && c < charIdx) {
            i += (t.at(i).isHighSurrogate() && i + 1 < t.size()) ? 2 : 1;
            ++c;
        }
        return i;
    };

    const int len = t.size();
    const int cpos = std::clamp(utf16Offset(cursorPos), 0, len);
    if (selStart >= 0 && selEnd > selStart && effective == QLatin1String("selection")) {
        const int s = std::clamp(utf16Offset(selStart), 0, len);
        const int e = std::clamp(utf16Offset(selEnd), s, len);
        m_entry->setSelection(s, e - s);
    } else {
        m_entry->deselect();
        m_entry->setCursorPosition(cpos);
    }
    m_entry->update();
}

void SearchBar::clearSelection()
{
    const int pos = m_entry->cursorPosition();
    m_entry->deselect();
    m_entry->setCursorPosition(pos);
}

void SearchBar::paintEvent(QPaintEvent *ev)
{
    Q_UNUSED(ev);
    QPainter p(this);
    p.fillRect(2, height() - 1, std::max(0, width() - 4), 1, KiteTheme::withAlpha(m_theme.text, 0.12));

    if (m_loading && m_animClock.elapsed() >= 45) {
        const int trackW = std::max(0, width() - 4);
        const int barW = std::clamp(trackW / 4, 84, 160);
        const int rawLeft = 2 + int(std::round(m_progressPhase * (trackW + barW))) - barW;
        const int rawRight = rawLeft + barW;
        const int drawLeft = std::max(2, rawLeft);
        const int drawRight = std::min(width() - 2, rawRight);
        const int drawW = drawRight - drawLeft;
        if (drawW > 0) {
            p.setRenderHint(QPainter::Antialiasing, true);
            p.setPen(Qt::NoPen);
            p.setBrush(m_theme.accent);
            p.drawRoundedRect(QRectF(drawLeft, height() - 2.5, drawW, 2.5), 1.25, 1.25);
        }
    }
}
