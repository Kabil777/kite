#include "footer_bar.h"

#include <QDir>
#include <QHBoxLayout>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPixmap>
#include <QStandardPaths>

FooterActionButton::FooterActionButton(QWidget *parent)
    : QWidget(parent)
{
    setAttribute(Qt::WA_TranslucentBackground);
    setCursor(Qt::PointingHandCursor);
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
}

void FooterActionButton::setColors(const QColor &hoverBg, const QColor &pressedBg)
{
    m_hoverBg = hoverBg;
    m_pressedBg = pressedBg;
    update();
}

void FooterActionButton::paintEvent(QPaintEvent *)
{
    if (!m_hovered && !m_pressed) return;
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);
    QPainterPath path;
    path.addRoundedRect(QRectF(rect()), 6, 6);
    p.fillPath(path, m_pressed ? m_pressedBg : m_hoverBg);
}

void FooterActionButton::enterEvent(QEnterEvent *)
{
    m_hovered = true;
    update();
}

void FooterActionButton::leaveEvent(QEvent *)
{
    m_hovered = false;
    m_pressed = false;
    update();
}

void FooterActionButton::mousePressEvent(QMouseEvent *ev)
{
    if (ev->button() == Qt::LeftButton) {
        m_pressed = true;
        update();
    }
}

void FooterActionButton::mouseReleaseEvent(QMouseEvent *ev)
{
    const bool inside = rect().contains(ev->pos());
    m_pressed = false;
    update();
    if (ev->button() == Qt::LeftButton && inside) {
        emit clicked();
    }
}

QLabel *FooterBar::makeKeyBadge(const QString &text, QWidget *parent)
{
    auto *lbl = new QLabel(text, parent);
    lbl->setProperty("kiteKeyBadge", true);
    lbl->setAlignment(Qt::AlignCenter);
    lbl->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
    return lbl;
}

FooterBar::FooterBar(const KiteTheme &theme, QWidget *parent)
    : QWidget(parent), m_theme(theme)
{
    setAttribute(Qt::WA_TranslucentBackground);
    auto *lay = new QHBoxLayout(this);
    lay->setContentsMargins(16, 0, 14, 0);
    lay->setSpacing(8);

    m_logo = new QLabel(this);
    m_logo->setFixedSize(22, 22);
    QPixmap logoPx;
    const QStringList dataRoots = QStandardPaths::standardLocations(QStandardPaths::GenericDataLocation);
    for (const QString &root : dataRoots) {
        for (const QString &sub : {QStringLiteral("/kite-shell/assets/icons/kite.png"),
                                   QStringLiteral("/kite/assets/icons/kite.png")}) {
            const QString cand = root + sub;
            if (QPixmap px(cand); !px.isNull()) {
                logoPx = px;
                break;
            }
        }
        if (!logoPx.isNull()) break;
    }
    if (!logoPx.isNull()) {
        m_logo->setPixmap(logoPx.scaled(22, 22, Qt::KeepAspectRatio, Qt::SmoothTransformation));
    }
    lay->addWidget(m_logo, 0, Qt::AlignVCenter);

    m_details = new QLabel(QStringLiteral("Ready"), this);
    lay->addWidget(m_details, 1, Qt::AlignVCenter);

    // Input mode badge button
    m_modeBtn = new FooterActionButton(this);
    auto *modeLay = new QHBoxLayout(m_modeBtn);
    modeLay->setContentsMargins(4, 3, 4, 3);
    modeLay->setSpacing(0);
    m_modeBadge = makeKeyBadge(QString(), m_modeBtn);
    m_modeBadge->setMinimumWidth(24);
    modeLay->addWidget(m_modeBadge, 0, Qt::AlignVCenter);
    m_modeBtn->setVisible(false);
    connect(m_modeBtn, &FooterActionButton::clicked, this, &FooterBar::modeClicked);
    lay->addWidget(m_modeBtn, 0, Qt::AlignVCenter);

    m_modeSep = new QWidget(this);
    m_modeSep->setFixedSize(1, 14);
    m_modeSep->setVisible(false);
    lay->addWidget(m_modeSep, 0, Qt::AlignVCenter);

    // Primary button
    m_primaryBtn = new FooterActionButton(this);
    auto *primLay = new QHBoxLayout(m_primaryBtn);
    primLay->setContentsMargins(7, 4, 7, 4);
    primLay->setSpacing(8);
    m_primaryLabel = new QLabel(QStringLiteral("Open"), m_primaryBtn);
    primLay->addWidget(m_primaryLabel, 0, Qt::AlignVCenter);
    primLay->addWidget(makeKeyBadge(QStringLiteral("↩"), m_primaryBtn), 0, Qt::AlignVCenter);
    connect(m_primaryBtn, &FooterActionButton::clicked, this, &FooterBar::primaryClicked);
    lay->addWidget(m_primaryBtn, 0, Qt::AlignVCenter);

    m_actionsSep = new QWidget(this);
    m_actionsSep->setFixedSize(1, 14);
    m_actionsSep->setProperty("kiteDivider", true);
    lay->addWidget(m_actionsSep, 0, Qt::AlignVCenter);

    // Actions button
    m_actionsBtn = new FooterActionButton(this);
    auto *actLay = new QHBoxLayout(m_actionsBtn);
    actLay->setContentsMargins(7, 4, 7, 4);
    actLay->setSpacing(8);
    auto *actLbl = new QLabel(QStringLiteral("Actions"), m_actionsBtn);
    actLbl->setProperty("kiteActLbl", true);
    actLay->addWidget(actLbl, 0, Qt::AlignVCenter);
    auto *keys = new QHBoxLayout();
    keys->setContentsMargins(0, 0, 0, 0);
    keys->setSpacing(3);
    keys->addWidget(makeKeyBadge(QStringLiteral("⌃"), m_actionsBtn), 0, Qt::AlignVCenter);
    keys->addWidget(makeKeyBadge(QStringLiteral("K"), m_actionsBtn), 0, Qt::AlignVCenter);
    actLay->addLayout(keys);
    connect(m_actionsBtn, &FooterActionButton::clicked, this, &FooterBar::actionsClicked);
    lay->addWidget(m_actionsBtn, 0, Qt::AlignVCenter);

    applyTheme(theme);
}

void FooterBar::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    setFixedHeight(theme.footerHeight);
    setVisible(theme.footerVisible);

    m_details->setFont(KiteTheme::pixelFont(theme.resFontFamily, 12, QFont::Medium));
    m_details->setStyleSheet(QStringLiteral("color: %1; background: transparent;")
                                 .arg(KiteTheme::withAlpha(theme.text, 0.70).name(QColor::HexArgb)));

    m_primaryLabel->setFont(KiteTheme::pixelFont(theme.resFontFamily, 12, QFont::DemiBold));
    m_primaryLabel->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(theme.text.name()));

    const QColor hoverBg = KiteTheme::withAlpha(theme.text, 0.08);
    m_modeBtn->setColors(hoverBg, theme.selected);
    m_primaryBtn->setColors(hoverBg, theme.selected);
    m_actionsBtn->setColors(hoverBg, theme.selected);

    const QString divCss = QStringLiteral("background: %1; border: none;")
                               .arg(KiteTheme::withAlpha(theme.text, 0.20).name(QColor::HexArgb));
    m_modeSep->setStyleSheet(divCss);
    for (auto *w : findChildren<QWidget *>()) {
        if (w->property("kiteDivider").toBool()) {
            w->setStyleSheet(divCss);
        }
        if (auto *lbl = qobject_cast<QLabel *>(w)) {
            if (lbl->property("kiteKeyBadge").toBool()) {
                lbl->setFont(KiteTheme::pixelFont(theme.resFontFamily, 11, QFont::Bold));
                lbl->setStyleSheet(QStringLiteral(
                    "background: %1; color: %2; border: 1px solid %3; border-radius: 5px; padding: 2px 6px;")
                                       .arg(KiteTheme::withAlpha(theme.text, 0.09).name(QColor::HexArgb),
                                            KiteTheme::withAlpha(theme.text, 0.88).name(QColor::HexArgb),
                                            KiteTheme::withAlpha(theme.text, 0.12).name(QColor::HexArgb)));
            } else if (lbl->property("kiteActLbl").toBool()) {
                lbl->setFont(KiteTheme::pixelFont(theme.resFontFamily, 12, QFont::Medium));
                lbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;")
                                       .arg(KiteTheme::withAlpha(theme.text, 0.82).name(QColor::HexArgb)));
            }
        }
    }
    update();
}

void FooterBar::updateForItem(std::optional<KiteResultItem> item, const QString &countSummary)
{
    if (item.has_value()) {
        const QString &at = item->actionType;
        QString actText = QStringLiteral("Open");
        if (at == QLatin1String("app")) actText = QStringLiteral("Open Application");
        else if (at == QLatin1String("copy") || at == QLatin1String("clip")) actText = QStringLiteral("Copy");
        else if (at == QLatin1String("plugin") || at == QLatin1String("mode")) actText = QStringLiteral("Open Plugin");
        else if (at == QLatin1String("directory")) actText = QStringLiteral("Open Folder");
        else if (at == QLatin1String("open")) actText = QStringLiteral("Open File");
        else if (at == QLatin1String("exec")) actText = QStringLiteral("Run Command");
        else if (at == QLatin1String("plugin_action") || at == QLatin1String("activate") || at == QLatin1String("event")) actText = QStringLiteral("Select");
        else if (at == QLatin1String("insert")) actText = QStringLiteral("Insert");
        else if (at == QLatin1String("query")) actText = QStringLiteral("Run Query");
        else if (at == QLatin1String("focus")) actText = QStringLiteral("Focus Window");
        else if (at == QLatin1String("web")) actText = QStringLiteral("Search Google");
        else if (at == QLatin1String("settings")) actText = QStringLiteral("Open Settings");
        else if (at == QLatin1String("marketplace")) actText = QStringLiteral("Open Marketplace");
        else if (at == QLatin1String("mp_plugin")) actText = QStringLiteral("View Details");
        else if (at == QLatin1String("dmenu")) actText = QStringLiteral("Select");
        m_primaryLabel->setText(actText);
        m_details->setText(!item->subtitle.isEmpty() ? item->subtitle : item->title);
    } else {
        m_primaryLabel->setText(QStringLiteral("Open"));
        m_details->setText(countSummary);
    }
}

void FooterBar::setDetailsText(const QString &text)
{
    m_details->setText(text);
}

void FooterBar::setPrimaryLabel(const QString &text)
{
    m_primaryLabel->setText(text);
}

void FooterBar::setPrimaryVisible(bool visible)
{
    m_primaryBtn->setVisible(visible);
}

void FooterBar::setActionsVisible(bool visible)
{
    if (m_actionsSep) m_actionsSep->setVisible(visible);
    if (m_actionsBtn) m_actionsBtn->setVisible(visible);
}

void FooterBar::setModeBadge(const QString &label, const QString &tooltip)
{
    if (label.isEmpty()) {
        m_modeBtn->setToolTip(QString());
        m_modeBtn->setVisible(false);
        m_modeSep->setVisible(false);
        return;
    }
    m_modeBadge->setText(label);
    m_modeBtn->setToolTip(tooltip.trimmed().isEmpty()
                              ? QStringLiteral("Input mode: %1 (click to toggle)").arg(label)
                              : tooltip);
    m_modeBtn->setVisible(true);
    m_modeSep->setVisible(true);
}

void FooterBar::paintEvent(QPaintEvent *ev)
{
    Q_UNUSED(ev);
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);

    QPainterPath path;
    const int r = std::max(0, m_theme.winRadius - 2);
    const int x0 = 2;
    const int x1 = width() - 2;
    const int y1 = height() - 2;
    path.moveTo(x0, 0);
    path.lineTo(x1, 0);
    path.lineTo(x1, y1 - r);
    path.quadTo(x1, y1, x1 - r, y1);
    path.lineTo(x0 + r, y1);
    path.quadTo(x0, y1, x0, y1 - r);
    path.closeSubpath();
    p.fillPath(path, KiteTheme::withAlpha(m_theme.text, 0.04));

    p.fillRect(x0, 0, std::max(0, width() - 4), 1, KiteTheme::withAlpha(m_theme.text, 0.12));
}
