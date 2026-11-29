#include "popup_overlay.h"
#include "kite_models.h"

#include <QGraphicsDropShadowEffect>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QVBoxLayout>
#include <algorithm>

namespace {

class PopupSurfaceCard : public QFrame {
public:
    explicit PopupSurfaceCard(const KiteTheme &theme, QWidget *parent = nullptr)
        : QFrame(parent), m_theme(theme)
    {
        setAttribute(Qt::WA_TranslucentBackground);
        auto *shadow = new QGraphicsDropShadowEffect(this);
        shadow->setBlurRadius(28);
        shadow->setOffset(0, 10);
        shadow->setColor(QColor(0, 0, 0, 165));
        setGraphicsEffect(shadow);
    }

    void setTheme(const KiteTheme &theme)
    {
        m_theme = theme;
        update();
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        const QRectF r = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
        QPainterPath path;
        path.addRoundedRect(r, 8, 8);
        p.fillPath(path, m_theme.popupBackground());
        p.setPen(QPen(KiteTheme::withAlpha(m_theme.text, 0.149), 1.0));
        p.drawPath(path);
    }

private:
    KiteTheme m_theme;
};

} // namespace

ToastPopup::ToastPopup(const KiteTheme &theme, QWidget *parent)
    : QFrame(parent), m_theme(theme)
{
    setVisible(false);
    setAttribute(Qt::WA_TranslucentBackground);

    auto *shadow = new QGraphicsDropShadowEffect(this);
    shadow->setBlurRadius(24);
    shadow->setOffset(0, 8);
    shadow->setColor(QColor(0, 0, 0, 160));
    setGraphicsEffect(shadow);

    auto *lay = new QHBoxLayout(this);
    lay->setContentsMargins(14, 10, 16, 10);
    lay->setSpacing(10);

    m_iconLbl = new QLabel(this);
    m_iconLbl->setFixedSize(20, 20);
    m_iconLbl->setAlignment(Qt::AlignCenter);
    lay->addWidget(m_iconLbl, 0, Qt::AlignVCenter);

    auto *txtCol = new QVBoxLayout();
    txtCol->setContentsMargins(0, 0, 0, 0);
    txtCol->setSpacing(1);

    m_titleLbl = new QLabel(this);
    m_titleLbl->setStyleSheet(QStringLiteral("background: transparent; border: none;"));
    txtCol->addWidget(m_titleLbl);

    m_bodyLbl = new QLabel(this);
    m_bodyLbl->setWordWrap(true);
    m_bodyLbl->setStyleSheet(QStringLiteral("background: transparent; border: none;"));
    txtCol->addWidget(m_bodyLbl);

    lay->addLayout(txtCol, 1);

    m_timer = new QTimer(this);
    m_timer->setSingleShot(true);
    m_timer->setInterval(2600);
    connect(m_timer, &QTimer::timeout, this, &QWidget::hide);

    applyTheme(theme);
}

void ToastPopup::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    m_iconLbl->setFont(KiteUiUtil::glyphFont(QStringLiteral("\uf058"), 15));
    m_titleLbl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 13, QFont::DemiBold));
    m_bodyLbl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 12, QFont::Normal));

    const QString iconCol = m_isError ? QStringLiteral("#f28b82") : QStringLiteral("#8ce09a");
    m_iconLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent; border: none;").arg(iconCol));
    m_titleLbl->setStyleSheet(
        QStringLiteral("color: %1; background: transparent; border: none;")
            .arg(m_isError ? QStringLiteral("#ff9a9a") : m_theme.text.name()));
    m_bodyLbl->setStyleSheet(
        QStringLiteral("color: %1; background: transparent; border: none;")
            .arg(m_theme.muted.name()));
    update();
}

void ToastPopup::showMessage(const QString &title, const QString &body, bool isError, int bottomReservePx)
{
    m_isError = isError;
    m_bottomReservePx = bottomReservePx;
    const QString glyph = isError ? QStringLiteral("\uf06a") : QStringLiteral("\uf058");
    m_iconLbl->setText(glyph);
    m_titleLbl->setText(title);
    const bool hasBody = !body.trimmed().isEmpty();
    m_bodyLbl->setVisible(hasBody);
    m_bodyLbl->setText(body.trimmed());

    applyTheme(m_theme);
    repositionInParent();
    setVisible(true);
    raise();
    m_timer->start();
}

void ToastPopup::repositionInParent()
{
    if (!parentWidget()) return;
    const int maxW = std::max(240, parentWidget()->width() - 48);
    m_bodyLbl->setMaximumWidth(std::max(160, maxW - 60));
    adjustSize();
    const int w = std::clamp(sizeHint().width(), 200, maxW);
    const int h = std::max(40, sizeHint().height());
    setGeometry((parentWidget()->width() - w) / 2,
                std::max(12, parentWidget()->height() - m_bottomReservePx - h - 10),
                w, h);
}

void ToastPopup::paintEvent(QPaintEvent *ev)
{
    Q_UNUSED(ev);
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);
    const QRectF r = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    QPainterPath path;
    path.addRoundedRect(r, 8, 8);
    p.fillPath(path, m_theme.popupBackground());
    const QColor borderCol = m_isError
        ? QColor(235, 95, 85, 165)
        : KiteTheme::withAlpha(m_theme.text, 0.149);
    p.setPen(QPen(borderCol, 1.0));
    p.drawPath(path);
}

ConfirmPopup::ConfirmPopup(const KiteTheme &theme, QWidget *parent)
    : QWidget(parent), m_theme(theme)
{
    setVisible(false);
    setFocusPolicy(Qt::StrongFocus);
    setAttribute(Qt::WA_TranslucentBackground);

    auto *outer = new QVBoxLayout(this);
    outer->setContentsMargins(24, 24, 24, 24);
    outer->addStretch(1);

    auto *card = new PopupSurfaceCard(theme, this);
    card->setFixedWidth(410);
    m_card = card;

    auto *cardLay = new QVBoxLayout(card);
    cardLay->setContentsMargins(0, 0, 0, 0);
    cardLay->setSpacing(0);

    auto *hdrBox = new QWidget(card);
    hdrBox->setAttribute(Qt::WA_TranslucentBackground);
    auto *hdrLay = new QHBoxLayout(hdrBox);
    hdrLay->setContentsMargins(18, 14, 18, 12);
    hdrLay->setSpacing(10);

    m_glyphLbl = new QLabel(hdrBox);
    m_glyphLbl->setFixedSize(22, 22);
    m_glyphLbl->setAlignment(Qt::AlignCenter);
    m_glyphLbl->setStyleSheet(QStringLiteral("background: transparent; border: none;"));
    hdrLay->addWidget(m_glyphLbl, 0, Qt::AlignVCenter);

    m_titleLbl = new QLabel(hdrBox);
    m_titleLbl->setWordWrap(true);
    hdrLay->addWidget(m_titleLbl, 1, Qt::AlignVCenter);
    cardLay->addWidget(hdrBox);

    m_headerSep = new QWidget(card);
    m_headerSep->setFixedHeight(1);
    cardLay->addWidget(m_headerSep);

    auto *bodyBox = new QWidget(card);
    bodyBox->setAttribute(Qt::WA_TranslucentBackground);
    auto *bodyLay = new QVBoxLayout(bodyBox);
    bodyLay->setContentsMargins(18, 14, 18, 16);
    bodyLay->setSpacing(0);

    m_bodyLbl = new QLabel(bodyBox);
    m_bodyLbl->setWordWrap(true);
    bodyLay->addWidget(m_bodyLbl);
    cardLay->addWidget(bodyBox);

    m_footerSep = new QWidget(card);
    m_footerSep->setFixedHeight(1);
    cardLay->addWidget(m_footerSep);

    m_btnRowHost = new QWidget(card);
    m_btnRowHost->setAttribute(Qt::WA_TranslucentBackground);
    auto *btnLay = new QHBoxLayout(m_btnRowHost);
    btnLay->setContentsMargins(16, 12, 16, 12);
    btnLay->setSpacing(8);
    cardLay->addWidget(m_btnRowHost);

    outer->addWidget(card, 0, Qt::AlignCenter);
    outer->addStretch(1);

    applyTheme(theme);
}

void ConfirmPopup::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    if (auto *card = static_cast<PopupSurfaceCard *>(m_card)) {
        card->setTheme(theme);
    }
    const QString glyphCol = m_isDanger ? QStringLiteral("#f28b82") : m_theme.accent.name();
    m_glyphLbl->setFont(KiteUiUtil::glyphFont(m_glyph, 15));
    m_glyphLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent; border: none;").arg(glyphCol));
    m_titleLbl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 14, QFont::Bold));
    m_titleLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent; border: none;").arg(m_theme.text.name()));
    m_bodyLbl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 13, QFont::Normal));
    m_bodyLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent; border: none;").arg(KiteTheme::withAlpha(m_theme.text, 0.78).name(QColor::HexArgb)));
    const QString sepCss = QStringLiteral("background: %1;").arg(KiteTheme::withAlpha(m_theme.text, 0.098).name(QColor::HexArgb));
    m_headerSep->setStyleSheet(sepCss);
    m_footerSep->setStyleSheet(sepCss);
    if (isVisible()) {
        rebuildCard();
    }
    update();
}

void ConfirmPopup::openConfirm(
    const QString &title,
    const QString &body,
    const QVector<ConfirmAction> &actions,
    std::function<void(const QString &actionId)> onDecision,
    const QString &glyph,
    bool isDanger)
{
    m_title = title;
    m_body = body;
    m_actions = actions;
    m_onDecision = std::move(onDecision);
    m_glyph = glyph.isEmpty() ? QStringLiteral("\uf071") : glyph;
    m_isDanger = isDanger;

    m_glyphLbl->setText(m_glyph);
    m_titleLbl->setText(m_title);
    m_bodyLbl->setText(m_body);
    m_bodyLbl->setVisible(!m_body.trimmed().isEmpty());

    applyTheme(m_theme);
    repositionInParent();
    rebuildCard();
    setVisible(true);
    raise();

    if (!m_buttons.isEmpty()) {
        m_buttons.last()->setFocus();
    } else {
        setFocus();
    }
}

void ConfirmPopup::closePopup()
{
    if (!isVisible()) return;
    setVisible(false);
    m_onDecision = nullptr;
    emit closed();
}

void ConfirmPopup::repositionInParent()
{
    if (parentWidget()) {
        setGeometry(parentWidget()->rect());
    }
}

void ConfirmPopup::rebuildCard()
{
    auto *lay = static_cast<QHBoxLayout *>(m_btnRowHost->layout());
    while (QLayoutItem *li = lay->takeAt(0)) {
        if (QWidget *w = li->widget()) w->deleteLater();
        delete li;
    }
    m_buttons.clear();
    lay->addStretch(1);

    const QString btnSubtleCss = QStringLiteral(
        "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 5px 14px; min-height: 28px; font-size: 12px; font-weight: 600; outline: none; }"
        "QPushButton:hover { background: %4; border-color: %5; color: %6; }"
        "QPushButton:focus { background: %7; border-color: %8; color: %6; }")
                                     .arg(KiteTheme::withAlpha(m_theme.text, 0.05).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.86).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.13).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.11).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.24).name(QColor::HexArgb),
                                          m_theme.text.name(),
                                          m_theme.selected.name(),
                                          KiteTheme::withAlpha(m_theme.text, 0.34).name(QColor::HexArgb));

    const QString btnPrimaryCss = QStringLiteral(
        "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 5px 15px; min-height: 28px; font-size: 12px; font-weight: 600; outline: none; }"
        "QPushButton:hover, QPushButton:focus { background: %4; border-color: %5; }")
                                      .arg(KiteTheme::withAlpha(m_theme.accent, 0.14).name(QColor::HexArgb),
                                           m_theme.text.name(),
                                           KiteTheme::withAlpha(m_theme.accent, 0.38).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(m_theme.accent, 0.24).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(m_theme.accent, 0.70).name(QColor::HexArgb));

    const QString btnDangerCss = QStringLiteral(
        "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 5px 14px; min-height: 28px; font-size: 12px; font-weight: 600; outline: none; }"
        "QPushButton:hover, QPushButton:focus { background: rgba(235, 95, 85, 0.18); border-color: rgba(235, 95, 85, 0.52); color: #f28b82; }")
                                     .arg(KiteTheme::withAlpha(m_theme.text, 0.04).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.80).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.14).name(QColor::HexArgb));

    for (const auto &act : m_actions) {
        auto *btn = new QPushButton(act.label, m_btnRowHost);
        btn->setCursor(Qt::PointingHandCursor);
        btn->setFocusPolicy(Qt::StrongFocus);
        btn->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 12, QFont::DemiBold));
        if (act.role == ConfirmAction::Primary) btn->setStyleSheet(btnPrimaryCss);
        else if (act.role == ConfirmAction::Danger) btn->setStyleSheet(btnDangerCss);
        else btn->setStyleSheet(btnSubtleCss);

        const QString id = act.id;
        connect(btn, &QPushButton::clicked, this, [this, id]() { triggerDecision(id); });
        btn->installEventFilter(this);
        lay->addWidget(btn);
        m_buttons.append(btn);
    }
}

void ConfirmPopup::triggerDecision(const QString &actionId)
{
    auto cb = std::move(m_onDecision);
    closePopup();
    if (cb) {
        cb(actionId);
    }
}

void ConfirmPopup::paintEvent(QPaintEvent *ev)
{
    Q_UNUSED(ev);
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);
    QPainterPath path;
    path.addRoundedRect(QRectF(rect()), m_theme.winRadius, m_theme.winRadius);
    p.fillPath(path, QColor(0, 0, 0, 115));
}

void ConfirmPopup::mousePressEvent(QMouseEvent *ev)
{
    if (m_card && !m_card->geometry().contains(ev->pos())) {
        triggerDecision(QStringLiteral("cancel"));
        return;
    }
    QWidget::mousePressEvent(ev);
}

void ConfirmPopup::keyPressEvent(QKeyEvent *ev)
{
    if (ev->key() == Qt::Key_Escape) {
        triggerDecision(QStringLiteral("cancel"));
        return;
    }
    QWidget::keyPressEvent(ev);
}

bool ConfirmPopup::eventFilter(QObject *obj, QEvent *ev)
{
    if (ev->type() == QEvent::KeyPress) {
        auto *ke = static_cast<QKeyEvent *>(ev);
        const int k = ke->key();
        if (k == Qt::Key_Escape) {
            triggerDecision(QStringLiteral("cancel"));
            return true;
        }
        if (auto *btn = qobject_cast<QPushButton *>(obj)) {
            if (k == Qt::Key_Return || k == Qt::Key_Enter) {
                btn->click();
                return true;
            }
            if ((k == Qt::Key_Left || k == Qt::Key_Right || k == Qt::Key_Tab || k == Qt::Key_Backtab) && !m_buttons.isEmpty()) {
                const int idx = m_buttons.indexOf(btn);
                if (idx >= 0) {
                    const int step = (k == Qt::Key_Left || k == Qt::Key_Backtab) ? -1 : 1;
                    const int next = (idx + step + m_buttons.size()) % m_buttons.size();
                    m_buttons[next]->setFocus();
                    return true;
                }
            }
        }
    }
    return QWidget::eventFilter(obj, ev);
}
