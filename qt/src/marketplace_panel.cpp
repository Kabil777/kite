#include "marketplace_panel.h"
#include "kite_models.h"

#include <QAbstractItemView>
#include <QCheckBox>
#include <QComboBox>
#include <QFrame>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QScrollArea>
#include <QStandardPaths>
#include <QVBoxLayout>
#include <algorithm>
#include <vector>

namespace {

class KiteToggleSwitch : public QWidget {
    Q_OBJECT
public:
    explicit KiteToggleSwitch(bool checked, const QColor &accent, const QColor &textCol, QWidget *parent = nullptr)
        : QWidget(parent), m_checked(checked), m_accent(accent), m_textCol(textCol)
    {
        setFixedSize(38, 20);
        setCursor(Qt::PointingHandCursor);
        setFocusPolicy(Qt::NoFocus);
        setAttribute(Qt::WA_TranslucentBackground);
    }

    bool isChecked() const { return m_checked; }
    void setChecked(bool on)
    {
        if (m_checked != on) {
            m_checked = on;
            update();
        }
    }

signals:
    void toggled(bool checked);

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);

        const QRectF trackRect(0.5, 0.5, width() - 1.0, height() - 1.0);
        const QColor trackBg = m_checked
            ? KiteTheme::withAlpha(m_accent, 0.88)
            : KiteTheme::withAlpha(m_textCol, m_hovered ? 0.16 : 0.11);
        const QColor borderCol = m_checked
            ? KiteTheme::withAlpha(m_accent, 0.95)
            : KiteTheme::withAlpha(m_textCol, 0.22);

        QPainterPath trackPath;
        trackPath.addRoundedRect(trackRect, height() / 2.0, height() / 2.0);
        p.fillPath(trackPath, trackBg);
        p.setPen(QPen(borderCol, 1.0));
        p.drawPath(trackPath);

        const qreal thumbD = 14.0;
        const qreal thumbY = (height() - thumbD) / 2.0;
        const qreal thumbX = m_checked ? (width() - thumbD - 3.0) : 3.0;
        p.setPen(Qt::NoPen);
        p.setBrush(m_checked ? QColor(255, 255, 255) : KiteTheme::withAlpha(m_textCol, 0.85));
        p.drawEllipse(QRectF(thumbX, thumbY, thumbD, thumbD));
    }

    void enterEvent(QEnterEvent *) override { m_hovered = true; update(); }
    void leaveEvent(QEvent *) override { m_hovered = false; update(); }
    void mousePressEvent(QMouseEvent *ev) override
    {
        if (ev->button() == Qt::LeftButton) {
            m_checked = !m_checked;
            update();
            emit toggled(m_checked);
        }
    }

private:
    bool m_checked = false;
    bool m_hovered = false;
    QColor m_accent;
    QColor m_textCol;
};

class ColorSwatchWidget : public QWidget {
public:
    explicit ColorSwatchWidget(const QColor &c, QWidget *parent = nullptr)
        : QWidget(parent), m_color(c)
    {
        setFixedSize(20, 20);
        setAttribute(Qt::WA_TranslucentBackground);
    }

    void setColor(const QColor &c)
    {
        if (c.isValid()) {
            m_color = c;
            update();
        }
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        p.setBrush(m_color);
        p.setPen(QPen(QColor(255, 255, 255, 64), 1.0));
        p.drawEllipse(QRectF(2.0, 2.0, width() - 4.0, height() - 4.0));
    }

private:
    QColor m_color;
};

class HoverFieldRow : public QWidget {
public:
    explicit HoverFieldRow(const QColor &hoverBg, QWidget *parent = nullptr)
        : QWidget(parent), m_hoverBg(hoverBg)
    {
        setAttribute(Qt::WA_TranslucentBackground);
    }

protected:
    void enterEvent(QEnterEvent *) override { m_hovered = true; update(); }
    void leaveEvent(QEvent *) override { m_hovered = false; update(); }
    void paintEvent(QPaintEvent *) override
    {
        if (!m_hovered) return;
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        QPainterPath path;
        path.addRoundedRect(QRectF(rect()), 6.0, 6.0);
        p.fillPath(path, m_hoverBg);
    }

private:
    QColor m_hoverBg;
    bool m_hovered = false;
};

QString valueToDisplayString(const QJsonValue &v)
{
    if (v.isNull() || v.isUndefined()) return QString();
    if (v.isString()) return v.toString();
    if (v.isBool()) return v.toBool() ? QStringLiteral("true") : QStringLiteral("false");
    if (v.isDouble()) {
        const double d = v.toDouble();
        if (d == double(qint64(d))) return QString::number(qint64(d));
        return QString::number(d);
    }
    return QString::fromUtf8(QJsonDocument(v.isArray() ? QJsonDocument(v.toArray()) : QJsonDocument(v.toObject())).toJson(QJsonDocument::Compact));
}

QStringList parseStringListValue(const QJsonValue &val)
{
    QStringList out;
    if (val.isArray()) {
        for (const auto &el : val.toArray()) {
            const QString s = el.toString().trimmed();
            if (!s.isEmpty()) out.append(s);
        }
        return out;
    }
    if (val.isString()) {
        const QString s = val.toString().trimmed();
        const auto doc = QJsonDocument::fromJson(s.toUtf8());
        if (doc.isArray()) {
            for (const auto &el : doc.array()) {
                const QString item = el.toString().trimmed();
                if (!item.isEmpty()) out.append(item);
            }
            return out;
        }
        if (!s.isEmpty()) out.append(s);
    }
    return out;
}

} // namespace

MarketplacePanel::MarketplacePanel(const KiteTheme &theme, QWidget *parent)
    : QWidget(parent), m_theme(theme)
{
    setAttribute(Qt::WA_TranslucentBackground);
    auto *lay = new QVBoxLayout(this);
    lay->setContentsMargins(0, 0, 0, 0);
    lay->setSpacing(0);
    applyTheme(theme);
}

void MarketplacePanel::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    if (!m_current.isEmpty()) {
        m_draftValues = currentConfigValues();
        rebuildContent(true);
    }
}

void MarketplacePanel::showMessage(const QString &msg)
{
    m_current = QJsonObject();
    m_baselineValues = QJsonObject();
    m_draftValues = QJsonObject();
    m_readers.clear();
    m_unsavedBadge = nullptr;
    if (m_root) {
        layout()->removeWidget(m_root);
        m_root->deleteLater();
        m_root = nullptr;
    }
    auto *w = new QWidget(this);
    w->setAttribute(Qt::WA_TranslucentBackground);
    auto *lay = new QVBoxLayout(w);
    auto *lbl = new QLabel(msg, w);
    lbl->setAlignment(Qt::AlignCenter);
    lbl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 14, QFont::Medium));
    lbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.muted.name()));
    lay->addWidget(lbl);
    m_root = w;
    layout()->addWidget(m_root);
}

void MarketplacePanel::showPluginJson(const QJsonObject &info)
{
    m_current = info;
    m_baselineValues = QJsonObject();
    m_draftValues = QJsonObject();
    rebuildContent(false);
}

QJsonObject MarketplacePanel::defaultConfigValues() const
{
    return m_current.value(QStringLiteral("default_config")).toObject();
}

QJsonObject MarketplacePanel::currentConfigValues() const
{
    QJsonObject next = m_draftValues.isEmpty()
        ? m_current.value(QStringLiteral("merged_config")).toObject()
        : m_draftValues;
    for (const auto &entry : m_readers) {
        next.insert(entry.first, entry.second());
    }
    return next;
}

bool MarketplacePanel::hasUnsavedChanges() const
{
    if (m_current.isEmpty() || !m_current.value(QStringLiteral("installed")).toBool(false) || m_readers.empty()) {
        return false;
    }
    const QJsonObject cur = currentConfigValues();
    for (const auto &entry : m_readers) {
        if (cur.value(entry.first) != m_baselineValues.value(entry.first)) {
            return true;
        }
    }
    for (auto it = m_draftValues.constBegin(); it != m_draftValues.constEnd(); ++it) {
        if (m_baselineValues.contains(it.key()) && cur.value(it.key()) != m_baselineValues.value(it.key())) {
            return true;
        }
    }
    return false;
}

void MarketplacePanel::saveCurrentConfig()
{
    const QString pid = m_current.value(QStringLiteral("id")).toString();
    if (pid.isEmpty()) return;
    emit saveConfigRequested(pid, currentConfigValues(), defaultConfigValues());
}

void MarketplacePanel::updateDirtyBadge()
{
    const bool dirty = hasUnsavedChanges();
    if (m_unsavedBadge) {
        m_unsavedBadge->setVisible(dirty);
    }
    emit dirtyChanged(dirty);
}

bool MarketplacePanel::eventFilter(QObject *obj, QEvent *ev)
{
    if (ev->type() == QEvent::KeyPress) {
        auto *ke = static_cast<QKeyEvent *>(ev);
        if (ke->key() == Qt::Key_Escape) {
            if (auto *cb = qobject_cast<QComboBox *>(obj)) {
                if (cb->view() && cb->view()->isVisible()) {
                    return false;
                }
            }
            emit escapePressed();
            return true;
        }
    }
    return QWidget::eventFilter(obj, ev);
}

void MarketplacePanel::installEscFilterRecursively(QWidget *root)
{
    if (!root) return;
    if (qobject_cast<QLineEdit *>(root) || qobject_cast<QComboBox *>(root)) {
        root->installEventFilter(this);
    }
    for (auto *child : root->findChildren<QWidget *>()) {
        if (qobject_cast<QLineEdit *>(child) || qobject_cast<QComboBox *>(child)) {
            child->installEventFilter(this);
        }
    }
}

void MarketplacePanel::rebuildContent(bool preserveDraft)
{
    m_readers.clear();
    m_unsavedBadge = nullptr;
    if (m_root) {
        layout()->removeWidget(m_root);
        m_root->deleteLater();
        m_root = nullptr;
    }

    auto *page = new QWidget(this);
    page->setAttribute(Qt::WA_TranslucentBackground);
    page->setStyleSheet(QStringLiteral("color: %1;").arg(m_theme.text.name()));
    auto *pageLay = new QVBoxLayout(page);
    pageLay->setContentsMargins(0, 0, 0, 0);
    pageLay->setSpacing(0);

    const QString pid = m_current.value(QStringLiteral("id")).toString();
    const QString name = m_current.value(QStringLiteral("name")).toString(pid);
    const QString desc = m_current.value(QStringLiteral("description")).toString();
    const QString version = m_current.value(QStringLiteral("version")).toString();
    const QString author = m_current.value(QStringLiteral("author")).toString();
    const QString sourceName = m_current.value(QStringLiteral("source_name")).toString();
    const QString glyphRaw = m_current.value(QStringLiteral("glyph")).toString();
    const QString glyph = glyphRaw.isEmpty() ? QStringLiteral("\uf1e6") : glyphRaw;
    const bool installed = m_current.value(QStringLiteral("installed")).toBool(false);
    const bool enabled = m_current.value(QStringLiteral("enabled")).toBool(true);
    const bool isSymlink = m_current.value(QStringLiteral("is_symlink")).toBool(false);
    const QString updateAvail = m_current.value(QStringLiteral("update_available")).toString();
    const QString catalogTarget = m_current.value(QStringLiteral("catalog_target")).toString();
    const QJsonObject defaultCfg = m_current.value(QStringLiteral("default_config")).toObject();
    const QJsonObject diskMergedCfg = m_current.value(QStringLiteral("merged_config")).toObject();
    const QJsonObject mergedCfg = (preserveDraft && !m_draftValues.isEmpty()) ? m_draftValues : diskMergedCfg;
    const QJsonArray fields = m_current.value(QStringLiteral("fields")).toArray();
    const QJsonArray requiresArr = m_current.value(QStringLiteral("requires")).toArray();

    bool anyOverridden = false;
    for (const auto &fv : fields) {
        const QString k = fv.toObject().value(QStringLiteral("key")).toString();
        if (mergedCfg.contains(k) && mergedCfg.value(k) != defaultCfg.value(k)) {
            anyOverridden = true;
            break;
        }
    }

    const QString btnSubtleCss = QStringLiteral(
        "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 5px 12px; min-height: 28px; font-size: 12px; font-weight: 600; outline: none; }"
        "QPushButton:hover { background: %4; border-color: %5; color: %6; }"
        "QPushButton:pressed { background: %7; }")
                                     .arg(KiteTheme::withAlpha(m_theme.text, 0.05).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.86).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.13).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.11).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.24).name(QColor::HexArgb),
                                          m_theme.text.name(),
                                          m_theme.selected.name());

    const QString btnPrimaryCss = QStringLiteral(
        "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 5px 15px; min-height: 28px; font-size: 12px; font-weight: 600; outline: none; }"
        "QPushButton:hover { background: %4; border-color: %5; }"
        "QPushButton:pressed { background: %6; }")
                                      .arg(KiteTheme::withAlpha(m_theme.text, 0.11).name(QColor::HexArgb),
                                           m_theme.text.name(),
                                           KiteTheme::withAlpha(m_theme.text, 0.24).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(m_theme.accent, 0.16).name(QColor::HexArgb),
                                           KiteTheme::withAlpha(m_theme.accent, 0.52).name(QColor::HexArgb),
                                           m_theme.selected.name());

    const QString btnDangerCss = QStringLiteral(
        "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 6px; padding: 5px 12px; min-height: 28px; font-size: 12px; font-weight: 600; outline: none; }"
        "QPushButton:hover { background: rgba(235, 95, 85, 0.16); border-color: rgba(235, 95, 85, 0.45); color: #f28b82; }"
        "QPushButton:pressed { background: rgba(235, 95, 85, 0.24); }")
                                     .arg(KiteTheme::withAlpha(m_theme.text, 0.04).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.80).name(QColor::HexArgb),
                                          KiteTheme::withAlpha(m_theme.text, 0.14).name(QColor::HexArgb));

    auto makeHLine = [&](const QColor &col) {
        auto *line = new QWidget(page);
        line->setFixedHeight(1);
        line->setStyleSheet(QStringLiteral("background: %1;").arg(col.name(QColor::HexArgb)));
        return line;
    };

    // ── HERO BANNER ──────────────────────────────────────────────────────────
    auto *heroWrap = new QWidget(page);
    heroWrap->setAttribute(Qt::WA_TranslucentBackground);
    auto *hero = new QHBoxLayout(heroWrap);
    hero->setContentsMargins(24, 20, 24, 18);
    hero->setSpacing(14);

    auto *iconLbl = new QLabel(glyph, heroWrap);
    iconLbl->setFixedSize(56, 56);
    iconLbl->setAlignment(Qt::AlignCenter);
    iconLbl->setFont(KiteUiUtil::glyphFont(glyph, 30));
    iconLbl->setStyleSheet(QStringLiteral("background: transparent; border: none; color: %1;").arg(m_theme.text.name()));
    hero->addWidget(iconLbl, 0, Qt::AlignVCenter);

    auto *titleLbl = new QLabel(name, heroWrap);
    titleLbl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 19, QFont::Bold));
    titleLbl->setStyleSheet(QStringLiteral("background: transparent; color: %1;").arg(m_theme.text.name()));
    hero->addWidget(titleLbl, 1, Qt::AlignVCenter);

    auto *heroActions = new QHBoxLayout();
    heroActions->setSpacing(10);
    if (installed) {
        auto *pill = new QLabel(enabled ? QStringLiteral("\uf058  Installed") : QStringLiteral("\uf05e  Disabled"), heroWrap);
        pill->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 12, QFont::DemiBold));
        if (enabled) {
            pill->setStyleSheet(QStringLiteral(
                "background: rgba(120, 200, 130, 0.14); border: 1px solid rgba(120, 200, 130, 0.42); color: #8ce09a; border-radius: 7px; padding: 4px 11px;"));
        } else {
            pill->setStyleSheet(QStringLiteral(
                "background: %1; border: 1px solid %2; color: %3; border-radius: 7px; padding: 4px 11px;")
                                    .arg(KiteTheme::withAlpha(m_theme.text, 0.06).name(QColor::HexArgb),
                                         KiteTheme::withAlpha(m_theme.text, 0.14).name(QColor::HexArgb),
                                         m_theme.muted.name()));
        }
        heroActions->addWidget(pill, 0, Qt::AlignVCenter);

        auto *sw = new KiteToggleSwitch(enabled, m_theme.accent, m_theme.text, heroWrap);
        sw->setToolTip(QStringLiteral("Enable or disable plugin"));
        connect(sw, &KiteToggleSwitch::toggled, this, [this, pid](bool on) { emit toggleEnabledRequested(pid, on); });
        heroActions->addWidget(sw, 0, Qt::AlignVCenter);

        if (!updateAvail.isEmpty()) {
            auto *updBtn = new QPushButton(QStringLiteral("Update v") + updateAvail, heroWrap);
            updBtn->setFocusPolicy(Qt::NoFocus);
            updBtn->setCursor(Qt::PointingHandCursor);
            updBtn->setStyleSheet(btnPrimaryCss);
            connect(updBtn, &QPushButton::clicked, this, [this, pid]() { emit updateRequested(pid); });
            heroActions->addWidget(updBtn, 0, Qt::AlignVCenter);
        }
    } else if (!catalogTarget.isEmpty()) {
        auto *instBtn = new QPushButton(QStringLiteral("Install Plugin"), heroWrap);
        instBtn->setFocusPolicy(Qt::NoFocus);
        instBtn->setCursor(Qt::PointingHandCursor);
        instBtn->setStyleSheet(btnPrimaryCss);
        connect(instBtn, &QPushButton::clicked, this, [this, catalogTarget]() { emit installRequested(catalogTarget); });
        heroActions->addWidget(instBtn, 0, Qt::AlignVCenter);
    }
    hero->addLayout(heroActions);
    pageLay->addWidget(heroWrap);
    pageLay->addWidget(makeHLine(KiteTheme::withAlpha(m_theme.text, 0.10)));

    // ── TWO-COLUMN CONTENT AREA ──────────────────────────────────────────────
    auto *colsWrap = new QWidget(page);
    colsWrap->setAttribute(Qt::WA_TranslucentBackground);
    auto *colsLay = new QHBoxLayout(colsWrap);
    colsLay->setContentsMargins(0, 0, 0, 0);
    colsLay->setSpacing(0);

    auto makeScroll = [&]() {
        auto *sa = new QScrollArea(colsWrap);
        sa->setFrameShape(QFrame::NoFrame);
        sa->setWidgetResizable(true);
        sa->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        sa->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
        sa->setFocusPolicy(Qt::NoFocus);
        sa->viewport()->setAutoFillBackground(false);
        sa->viewport()->setAttribute(Qt::WA_TranslucentBackground);
        sa->setStyleSheet(QStringLiteral(
            "QScrollArea { background: transparent; border: none; }"
            "QScrollBar:vertical { width: 4px; background: transparent; margin: 4px 1px; }"
            "QScrollBar::handle:vertical { background: %1; border-radius: 2px; min-height: 24px; }"
            "QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical { height: 0px; }")
                              .arg(KiteTheme::withAlpha(m_theme.text, 0.18).name(QColor::HexArgb)));
        return sa;
    };

    // LEFT COLUMN
    auto *leftScroll = makeScroll();
    auto *leftBox = new QWidget();
    leftBox->setAttribute(Qt::WA_TranslucentBackground);
    auto *leftLay = new QVBoxLayout(leftBox);
    leftLay->setContentsMargins(24, 18, 24, 22);
    leftLay->setSpacing(0);

    const QColor headingCol = KiteTheme::withAlpha(m_theme.text, 0.56);

    auto *descHdr = new QLabel(QStringLiteral("Description"), leftBox);
    descHdr->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Bold));
    descHdr->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(headingCol.name(QColor::HexArgb)));
    leftLay->addWidget(descHdr);
    leftLay->addSpacing(6);

    auto *descLbl = new QLabel(desc.isEmpty() ? QStringLiteral("No description provided.") : desc, leftBox);
    descLbl->setWordWrap(true);
    descLbl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 14, QFont::Normal));
    descLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.text.name()));
    leftLay->addWidget(descLbl);
    leftLay->addSpacing(16);
    leftLay->addWidget(makeHLine(KiteTheme::withAlpha(m_theme.text, 0.10)));
    leftLay->addSpacing(16);

    // Commands
    auto *cmdHdr = new QLabel(QStringLiteral("Commands"), leftBox);
    cmdHdr->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Bold));
    cmdHdr->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(headingCol.name(QColor::HexArgb)));
    leftLay->addWidget(cmdHdr);
    leftLay->addSpacing(8);

    auto *cmdRow = new QHBoxLayout();
    cmdRow->setContentsMargins(4, 4, 4, 4);
    cmdRow->setSpacing(12);
    auto *cmdIcon = new QLabel(glyph, leftBox);
    cmdIcon->setFixedSize(24, 24);
    cmdIcon->setAlignment(Qt::AlignCenter);
    cmdIcon->setFont(KiteUiUtil::glyphFont(glyph, 16));
    cmdIcon->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.text.name()));
    cmdRow->addWidget(cmdIcon);
    auto *cmdTitle = new QLabel(QStringLiteral("Search ") + name, leftBox);
    cmdTitle->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 14, QFont::DemiBold));
    cmdTitle->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.text.name()));
    cmdRow->addWidget(cmdTitle, 1);
    leftLay->addLayout(cmdRow);
    leftLay->addSpacing(14);

    if (installed) {
        leftLay->addWidget(makeHLine(KiteTheme::withAlpha(m_theme.text, 0.10)));

        if (fields.isEmpty()) {
            leftLay->addSpacing(14);
            auto *noneLbl = new QLabel(QStringLiteral("This plugin has no configurable options."), leftBox);
            noneLbl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 13, QFont::Normal));
            noneLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(KiteTheme::withAlpha(m_theme.text, 0.50).name(QColor::HexArgb)));
            leftLay->addWidget(noneLbl);
        } else {
            leftLay->addSpacing(16);
            auto *prefHdr = new QHBoxLayout();
            prefHdr->setSpacing(8);
            auto *prefTitle = new QLabel(QStringLiteral("Preferences"), leftBox);
            prefTitle->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Bold));
            prefTitle->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(headingCol.name(QColor::HexArgb)));
            prefHdr->addWidget(prefTitle);

            auto *cap = new QLabel(QStringLiteral("· config.yaml"), leftBox);
            cap->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 12, QFont::Medium));
            cap->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(KiteTheme::withAlpha(m_theme.text, 0.42).name(QColor::HexArgb)));
            prefHdr->addWidget(cap, 1);

            bool hasAdv = false;
            for (const auto &fv : fields) {
                if (fv.toObject().value(QStringLiteral("advanced")).toBool(false)) hasAdv = true;
            }
            if (hasAdv) {
                auto *advChk = new QCheckBox(QStringLiteral("Show advanced"), leftBox);
                advChk->setChecked(m_showAdvanced);
                advChk->setFocusPolicy(Qt::NoFocus);
                advChk->setCursor(Qt::PointingHandCursor);
                advChk->setStyleSheet(QStringLiteral("QCheckBox { color: %1; background: transparent; font-size: 12px; } QCheckBox:hover { color: %2; }")
                                          .arg(KiteTheme::withAlpha(m_theme.text, 0.65).name(QColor::HexArgb), m_theme.text.name()));
                connect(advChk, &QCheckBox::toggled, this, [this](bool on) {
                    m_draftValues = currentConfigValues();
                    m_showAdvanced = on;
                    rebuildContent(true);
                });
                prefHdr->addWidget(advChk);
            }
            leftLay->addLayout(prefHdr);
            leftLay->addSpacing(8);

            struct ReaderEntry {
                QString key;
                std::function<QJsonValue()> read;
            };
            auto readers = std::make_shared<std::vector<ReaderEntry>>();

            const QString inputCss = QStringLiteral(
                "QLineEdit, QComboBox { background: %1; color: %2; border: 1px solid %3; border-radius: 7px; padding: 4px 10px; min-height: 24px; font-size: 13px; }"
                "QLineEdit:focus, QComboBox:focus { border-color: %4; background: %5; }"
                "QComboBox::drop-down { border: none; width: 18px; }"
                "QComboBox QAbstractItemView { background: %6; color: %2; selection-background-color: %7; border: 1px solid %3; }")
                                         .arg(KiteTheme::withAlpha(m_theme.text, 0.05).name(QColor::HexArgb),
                                              m_theme.text.name(),
                                              KiteTheme::withAlpha(m_theme.text, 0.14).name(QColor::HexArgb),
                                              m_theme.accent.name(),
                                              KiteTheme::withAlpha(m_theme.accent, 0.07).name(QColor::HexArgb),
                                              m_theme.popupBackground().name(QColor::HexArgb),
                                              m_theme.selected.name());

            QString lastGroup;
            bool firstInGroup = true;
            const QColor rowHoverBg = KiteTheme::withAlpha(m_theme.text, 0.03);
            const QColor rowSepCol = KiteTheme::withAlpha(m_theme.text, 0.06);

            for (const auto &fv : fields) {
                const QJsonObject f = fv.toObject();
                if (f.value(QStringLiteral("advanced")).toBool(false) && !m_showAdvanced) continue;

                const QString key = f.value(QStringLiteral("key")).toString();
                const QString label = f.value(QStringLiteral("label")).toString(key);
                const QString ftype = f.value(QStringLiteral("type")).toString(QStringLiteral("text"));
                const QString help = f.value(QStringLiteral("help")).toString();
                const QString group = f.value(QStringLiteral("group")).toString();
                const QString placeholder = f.value(QStringLiteral("placeholder")).toString();
                const bool optional = f.value(QStringLiteral("optional")).toBool(false);

                if (group != lastGroup) {
                    lastGroup = group;
                    firstInGroup = true;
                    if (!group.isEmpty()) {
                        leftLay->addSpacing(12);
                        auto *gLbl = new QLabel(group, leftBox);
                        gLbl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::DemiBold));
                        gLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(KiteTheme::withAlpha(m_theme.text, 0.78).name(QColor::HexArgb)));
                        leftLay->addWidget(gLbl);
                        leftLay->addSpacing(4);
                    }
                }
                if (!firstInGroup) {
                    leftLay->addWidget(makeHLine(rowSepCol));
                }
                firstInGroup = false;

                const QJsonValue defVal = defaultCfg.contains(key) ? defaultCfg.value(key) : f.value(QStringLiteral("default"));
                const QJsonValue curVal = mergedCfg.contains(key) ? mergedCfg.value(key) : defVal;
                const bool isOverridden = mergedCfg.contains(key) && mergedCfg.value(key) != defaultCfg.value(key);

                auto *rowWidget = new HoverFieldRow(rowHoverBg, leftBox);
                auto *rowV = new QVBoxLayout(rowWidget);
                rowV->setContentsMargins(6, 10, 6, 10);
                rowV->setSpacing(8);

                auto *top = new QHBoxLayout();
                top->setSpacing(14);

                auto *leftCol = new QVBoxLayout();
                leftCol->setSpacing(2);
                auto *lblRow = new QHBoxLayout();
                lblRow->setSpacing(8);
                auto *lbl = new QLabel(label, rowWidget);
                lbl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 14, QFont::DemiBold));
                lbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.text.name()));
                lbl->setWordWrap(true);
                lblRow->addWidget(lbl);
                if (isOverridden) {
                    auto *mod = new QLabel(QStringLiteral("Modified"), rowWidget);
                    mod->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 11, QFont::DemiBold));
                    mod->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.accent.name()));
                    lblRow->addWidget(mod);
                }
                lblRow->addStretch(1);
                leftCol->addLayout(lblRow);

                if (!help.isEmpty()) {
                    auto *hl = new QLabel(help, rowWidget);
                    hl->setWordWrap(true);
                    hl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 12, QFont::Normal));
                    hl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(KiteTheme::withAlpha(m_theme.text, 0.50).name(QColor::HexArgb)));
                    leftCol->addWidget(hl);
                }
                top->addLayout(leftCol, 1);

                if (ftype == QLatin1String("boolean") || ftype == QLatin1String("bool")) {
                    auto *sw = new KiteToggleSwitch(curVal.toBool(false), m_theme.accent, m_theme.text, rowWidget);
                    connect(sw, &KiteToggleSwitch::toggled, this, [this](bool) { updateDirtyBadge(); });
                    const bool wasNull = curVal.isNull();
                    const bool defIsNull = defVal.isNull();
                    readers->push_back({key, [sw, optional, wasNull, defIsNull]() {
                        const bool b = sw->isChecked();
                        if (optional && wasNull && !b && defIsNull) {
                            return QJsonValue(QJsonValue::Null);
                        }
                        return QJsonValue(b);
                    }});
                    top->addWidget(sw, 0, Qt::AlignVCenter);
                    rowV->addLayout(top);
                } else if (ftype == QLatin1String("choice") || ftype == QLatin1String("select")) {
                    auto *cb = new QComboBox(rowWidget);
                    cb->setStyleSheet(inputCss);
                    cb->setMinimumWidth(164);
                    cb->setFocusPolicy(Qt::ClickFocus);
                    if (optional) cb->addItem(QStringLiteral("(Default)"));
                    for (const auto &opt : f.value(QStringLiteral("options")).toArray()) {
                        cb->addItem(opt.toString());
                    }
                    if (curVal.isNull() && optional) {
                        cb->setCurrentIndex(0);
                    } else {
                        const int idx = cb->findText(curVal.toString());
                        if (idx >= 0) cb->setCurrentIndex(idx);
                    }
                    connect(cb, &QComboBox::currentIndexChanged, this, [this](int) { updateDirtyBadge(); });
                    readers->push_back({key, [cb, optional]() {
                        if (optional && cb->currentIndex() == 0) return QJsonValue(QJsonValue::Null);
                        return QJsonValue(cb->currentText());
                    }});
                    top->addWidget(cb, 0, Qt::AlignVCenter);
                    rowV->addLayout(top);
                } else if (ftype == QLatin1String("number")) {
                    auto *le = new QLineEdit(curVal.isNull() ? QString() : valueToDisplayString(curVal), rowWidget);
                    le->setStyleSheet(inputCss);
                    le->setFixedWidth(120);
                    le->setPlaceholderText(optional ? QStringLiteral("Default") : valueToDisplayString(defVal));
                    connect(le, &QLineEdit::textChanged, this, [this](const QString &) { updateDirtyBadge(); });
                    const bool isInt = f.value(QStringLiteral("integer")).toBool(false);
                    const bool hasMin = f.contains(QStringLiteral("min"));
                    const bool hasMax = f.contains(QStringLiteral("max"));
                    const double minV = f.value(QStringLiteral("min")).toDouble(0.0);
                    const double maxV = f.value(QStringLiteral("max")).toDouble(0.0);
                    readers->push_back({key, [le, optional, isInt, hasMin, hasMax, minV, maxV, defVal]() {
                        const QString raw = le->text().trimmed();
                        if (raw.isEmpty()) {
                            return optional ? QJsonValue(QJsonValue::Null) : defVal;
                        }
                        if (isInt) {
                            bool ok = false;
                            qint64 n = raw.toLongLong(&ok);
                            if (ok) {
                                if (hasMin) n = std::max(n, qint64(minV));
                                if (hasMax) n = std::min(n, qint64(maxV));
                                return QJsonValue(n);
                            }
                        }
                        bool okD = false;
                        double d = raw.toDouble(&okD);
                        if (okD) {
                            if (hasMin) d = std::max(d, minV);
                            if (hasMax) d = std::min(d, maxV);
                            return QJsonValue(d);
                        }
                        return defVal;
                    }});
                    top->addWidget(le, 0, Qt::AlignVCenter);
                    rowV->addLayout(top);
                } else if (ftype == QLatin1String("directory_list") || ftype == QLatin1String("string_list") || ftype == QLatin1String("list")) {
                    rowV->addLayout(top);
                    auto stateList = std::make_shared<QStringList>(parseStringListValue(curVal));
                    auto *itemsContainer = new QWidget(rowWidget);
                    itemsContainer->setAttribute(Qt::WA_TranslucentBackground);
                    auto *itemsLay = new QVBoxLayout(itemsContainer);
                    itemsLay->setContentsMargins(0, 0, 0, 0);
                    itemsLay->setSpacing(4);

                    auto rebuildChips = std::make_shared<std::function<void()>>();
                    *rebuildChips = [this, itemsContainer, itemsLay, stateList, rebuildChips]() {
                        while (QLayoutItem *li = itemsLay->takeAt(0)) {
                            if (QWidget *w = li->widget()) w->deleteLater();
                            delete li;
                        }
                        const QString chipBg = KiteTheme::withAlpha(m_theme.text, 0.04).name(QColor::HexArgb);
                        const QString chipBorder = KiteTheme::withAlpha(m_theme.text, 0.09).name(QColor::HexArgb);
                        for (int i = 0; i < stateList->size(); ++i) {
                            auto *chip = new QFrame(itemsContainer);
                            chip->setStyleSheet(QStringLiteral("QFrame { background: %1; border: 1px solid %2; border-radius: 6px; }")
                                                    .arg(chipBg, chipBorder));
                            auto *cLay = new QHBoxLayout(chip);
                            cLay->setContentsMargins(10, 3, 4, 3);
                            cLay->setSpacing(6);
                            auto *pLbl = new QLabel(stateList->at(i), chip);
                            pLbl->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 12, QFont::Normal));
                            pLbl->setStyleSheet(QStringLiteral("background: transparent; border: none; color: %1;")
                                                    .arg(KiteTheme::withAlpha(m_theme.text, 0.88).name(QColor::HexArgb)));
                            cLay->addWidget(pLbl, 1);

                            auto *rm = new QPushButton(QStringLiteral("×"), chip);
                            rm->setFixedSize(22, 22);
                            rm->setFocusPolicy(Qt::NoFocus);
                            rm->setCursor(Qt::PointingHandCursor);
                            rm->setStyleSheet(QStringLiteral(
                                "QPushButton { background: transparent; border: none; border-radius: 5px; color: %1; font-size: 14px; font-weight: 600; }"
                                "QPushButton:hover { background: rgba(235, 95, 85, 0.16); color: #f28b82; }")
                                                  .arg(KiteTheme::withAlpha(m_theme.text, 0.50).name(QColor::HexArgb)));
                            connect(rm, &QPushButton::clicked, itemsContainer, [this, stateList, rebuildChips, i]() {
                                if (i >= 0 && i < stateList->size()) {
                                    stateList->removeAt(i);
                                    (*rebuildChips)();
                                    updateDirtyBadge();
                                }
                            });
                            cLay->addWidget(rm);
                            itemsLay->addWidget(chip);
                        }
                    };
                    (*rebuildChips)();
                    rowV->addWidget(itemsContainer);

                    auto *addRow = new QHBoxLayout();
                    addRow->setSpacing(8);
                    auto *addLe = new QLineEdit(rowWidget);
                    addLe->setStyleSheet(inputCss);
                    addLe->setPlaceholderText(placeholder.isEmpty() ? QStringLiteral("~/Pictures/Wallpapers") : placeholder);
                    connect(addLe, &QLineEdit::textChanged, this, [this](const QString &) { updateDirtyBadge(); });
                    addRow->addWidget(addLe, 1);

                    auto *addBtn = new QPushButton(QStringLiteral("Add"), rowWidget);
                    addBtn->setFocusPolicy(Qt::NoFocus);
                    addBtn->setCursor(Qt::PointingHandCursor);
                    addBtn->setStyleSheet(btnSubtleCss);
                    connect(addBtn, &QPushButton::clicked, rowWidget, [this, addLe, stateList, rebuildChips]() {
                        const QString t = addLe->text().trimmed();
                        if (!t.isEmpty()) {
                            if (!stateList->contains(t)) stateList->append(t);
                            addLe->clear();
                            (*rebuildChips)();
                            updateDirtyBadge();
                        }
                    });
                    addRow->addWidget(addBtn);
                    rowV->addLayout(addRow);

                    readers->push_back({key, [stateList, addLe]() {
                        QJsonArray arr;
                        for (const QString &s : *stateList) arr.append(s);
                        const QString pending = addLe->text().trimmed();
                        if (!pending.isEmpty() && !stateList->contains(pending)) arr.append(pending);
                        return QJsonValue(arr);
                    }});
                } else if (ftype == QLatin1String("color")) {
                    auto *cWrap = new QHBoxLayout();
                    cWrap->setSpacing(8);
                    const QString curHex = valueToDisplayString(curVal);
                    const QColor initCol = KiteUiUtil::parseColorString(curHex).value_or(QColor(76, 76, 76));
                    auto *swatch = new ColorSwatchWidget(initCol, rowWidget);
                    cWrap->addWidget(swatch);

                    auto *le = new QLineEdit(curHex, rowWidget);
                    le->setStyleSheet(inputCss);
                    le->setFixedWidth(120);
                    le->setPlaceholderText(placeholder.isEmpty() ? QStringLiteral("#RRGGBB") : placeholder);
                    connect(le, &QLineEdit::textChanged, swatch, [this, swatch](const QString &txt) {
                        if (auto c = KiteUiUtil::parseColorString(txt.trimmed())) {
                            swatch->setColor(*c);
                        }
                        updateDirtyBadge();
                    });
                    cWrap->addWidget(le);
                    top->addLayout(cWrap);
                    rowV->addLayout(top);

                    readers->push_back({key, [le, optional]() {
                        const QString t = le->text().trimmed();
                        if (t.isEmpty() && optional) return QJsonValue(QJsonValue::Null);
                        return QJsonValue(t);
                    }});
                } else {
                    auto *le = new QLineEdit(curVal.isNull() ? QString() : valueToDisplayString(curVal), rowWidget);
                    le->setStyleSheet(inputCss);
                    le->setMinimumWidth(190);
                    if (!placeholder.isEmpty()) le->setPlaceholderText(placeholder);
                    else if (optional) le->setPlaceholderText(QStringLiteral("Default"));
                    if (ftype == QLatin1String("password")) {
                        le->setEchoMode(QLineEdit::Password);
                    }
                    connect(le, &QLineEdit::textChanged, this, [this](const QString &) { updateDirtyBadge(); });
                    readers->push_back({key, [le, optional]() {
                        const QString t = le->text().trimmed();
                        if (t.isEmpty() && optional) return QJsonValue(QJsonValue::Null);
                        return QJsonValue(t);
                    }});
                    top->addWidget(le, 0, Qt::AlignVCenter);
                    rowV->addLayout(top);
                }

                leftLay->addWidget(rowWidget);
            }

            for (const auto &entry : *readers) {
                m_readers.emplace_back(entry.key, entry.read);
                if (!preserveDraft || !m_baselineValues.contains(entry.key)) {
                    m_baselineValues.insert(entry.key, entry.read());
                }
            }

            leftLay->addSpacing(12);
            leftLay->addWidget(makeHLine(KiteTheme::withAlpha(m_theme.text, 0.10)));
            leftLay->addSpacing(14);

            auto *btns = new QHBoxLayout();
            btns->setSpacing(10);
            auto *saveBtn = new QPushButton(QStringLiteral("Save Changes"), leftBox);
            saveBtn->setFocusPolicy(Qt::NoFocus);
            saveBtn->setCursor(Qt::PointingHandCursor);
            saveBtn->setStyleSheet(btnPrimaryCss);
            connect(saveBtn, &QPushButton::clicked, this, [this]() { saveCurrentConfig(); });
            btns->addWidget(saveBtn);

            if (anyOverridden) {
                auto *resetBtn = new QPushButton(QStringLiteral("Reset to Defaults"), leftBox);
                resetBtn->setFocusPolicy(Qt::NoFocus);
                resetBtn->setCursor(Qt::PointingHandCursor);
                resetBtn->setStyleSheet(btnSubtleCss);
                connect(resetBtn, &QPushButton::clicked, this, [this, pid]() { emit resetConfigRequested(pid); });
                btns->addWidget(resetBtn);
            }

            auto *openYamlBtn = new QPushButton(QStringLiteral("Open config.yaml"), leftBox);
            openYamlBtn->setFocusPolicy(Qt::NoFocus);
            openYamlBtn->setCursor(Qt::PointingHandCursor);
            openYamlBtn->setStyleSheet(btnSubtleCss);
            connect(openYamlBtn, &QPushButton::clicked, this, [this]() { emit openConfigFileRequested(); });
            btns->addWidget(openYamlBtn);

            m_unsavedBadge = new QLabel(QStringLiteral("Unsaved changes"), leftBox);
            m_unsavedBadge->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 11, QFont::DemiBold));
            m_unsavedBadge->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.accent.name()));
            m_unsavedBadge->setVisible(false);
            btns->addWidget(m_unsavedBadge);

            btns->addStretch(1);
            leftLay->addLayout(btns);
            updateDirtyBadge();
        }
    } else {
        leftLay->addWidget(makeHLine(KiteTheme::withAlpha(m_theme.text, 0.10)));
        leftLay->addSpacing(14);
        auto *note = new QLabel(QStringLiteral("Install this plugin to customize its preferences in config.yaml."), leftBox);
        note->setWordWrap(true);
        note->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 12, QFont::Normal));
        note->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(KiteTheme::withAlpha(m_theme.text, 0.50).name(QColor::HexArgb)));
        leftLay->addWidget(note);
    }

    leftLay->addStretch(1);
    leftScroll->setWidget(leftBox);
    colsLay->addWidget(leftScroll, 1);

    // Vertical hairline divider
    auto *vSep = new QWidget(colsWrap);
    vSep->setFixedWidth(1);
    vSep->setStyleSheet(QStringLiteral("background: %1;").arg(KiteTheme::withAlpha(m_theme.text, 0.10).name(QColor::HexArgb)));
    colsLay->addWidget(vSep);

    // RIGHT SIDEBAR (fixed 256px)
    auto *rightScroll = makeScroll();
    rightScroll->setFixedWidth(256);
    auto *rightBox = new QWidget();
    rightBox->setAttribute(Qt::WA_TranslucentBackground);
    auto *rightLay = new QVBoxLayout(rightBox);
    rightLay->setContentsMargins(20, 20, 20, 20);
    rightLay->setSpacing(16);

    auto addMetaBlock = [&](const QString &title, const QString &val) {
        auto *blk = new QVBoxLayout();
        blk->setSpacing(4);
        auto *h = new QLabel(title, rightBox);
        h->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Bold));
        h->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(headingCol.name(QColor::HexArgb)));
        blk->addWidget(h);

        auto *v = new QLabel(val, rightBox);
        v->setWordWrap(true);
        v->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 13, QFont::Medium));
        v->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.text.name()));
        blk->addWidget(v);
        rightLay->addLayout(blk);
    };

    const QString statusSummary = installed ? (enabled ? QStringLiteral("Enabled") : QStringLiteral("Disabled"))
                                            : QStringLiteral("Not installed");
    addMetaBlock(QStringLiteral("Status"), statusSummary);

    const QString typeLabel = m_current.value(QStringLiteral("plugin_type_label")).toString(QStringLiteral("Command"));
    addMetaBlock(QStringLiteral("Type"), typeLabel);

    const QString verVal = (version.isEmpty() || version.compare(QStringLiteral("local"), Qt::CaseInsensitive) == 0)
        ? QStringLiteral("Local")
        : (version.startsWith(QLatin1Char('v')) ? version : (QStringLiteral("v") + version));
    addMetaBlock(QStringLiteral("Version"), verVal);

    if (!author.isEmpty()) {
        auto *cBlk = new QVBoxLayout();
        cBlk->setSpacing(6);
        auto *h = new QLabel(QStringLiteral("Contributors"), rightBox);
        h->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Bold));
        h->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(headingCol.name(QColor::HexArgb)));
        cBlk->addWidget(h);

        auto *row = new QHBoxLayout();
        row->setSpacing(8);
        auto *av = new QLabel(QStringLiteral("\uf007"), rightBox);
        av->setFixedSize(18, 18);
        av->setAlignment(Qt::AlignCenter);
        av->setFont(KiteUiUtil::glyphFont(QStringLiteral("\uf007"), 13));
        av->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.muted.name()));
        row->addWidget(av);

        auto *n = new QLabel(author, rightBox);
        n->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 13, QFont::Medium));
        n->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.text.name()));
        row->addWidget(n, 1);
        cBlk->addLayout(row);
        rightLay->addLayout(cBlk);
    }

    QString srcLabel;
    if (isSymlink) {
        srcLabel = (sourceName.isEmpty() || sourceName.compare(QStringLiteral("linked"), Qt::CaseInsensitive) == 0)
            ? QStringLiteral("Linked locally")
            : (sourceName + QStringLiteral(" (linked locally)"));
    } else if (!sourceName.isEmpty()) {
        srcLabel = sourceName;
    } else {
        srcLabel = QStringLiteral("Local plugins directory");
    }
    addMetaBlock(QStringLiteral("Source Code"), srcLabel);

    if (!requiresArr.isEmpty()) {
        auto *reqBlk = new QVBoxLayout();
        reqBlk->setSpacing(5);
        auto *h = new QLabel(QStringLiteral("Requirements"), rightBox);
        h->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Bold));
        h->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(headingCol.name(QColor::HexArgb)));
        reqBlk->addWidget(h);

        QStringList parts;
        bool anyMissing = false;
        for (const auto &rv : requiresArr) {
            const QString req = rv.toString();
            const bool found = !QStandardPaths::findExecutable(req).isEmpty();
            if (!found) {
                anyMissing = true;
                parts.append(req + QStringLiteral(" (missing)"));
            } else {
                parts.append(req);
            }
        }
        auto *v = new QLabel(parts.join(QStringLiteral(", ")), rightBox);
        v->setWordWrap(true);
        v->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 13, QFont::Medium));
        v->setStyleSheet(QStringLiteral("color: %1; background: transparent;")
                             .arg(anyMissing ? QStringLiteral("#f28b82") : m_theme.text.name()));
        reqBlk->addWidget(v);

        if (anyMissing) {
            auto *hint = new QLabel(QStringLiteral("Install in terminal:\nkite plugin deps ") + pid + QStringLiteral(" --install"), rightBox);
            hint->setWordWrap(true);
            hint->setFont(KiteTheme::pixelFont(m_theme.sansFontFamily, 12, QFont::Normal));
            hint->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(KiteTheme::withAlpha(m_theme.text, 0.50).name(QColor::HexArgb)));
            reqBlk->addWidget(hint);
        }
        rightLay->addLayout(reqBlk);
    }

    auto *refreshBtn = new QPushButton(QStringLiteral("Refresh Catalogs"), rightBox);
    refreshBtn->setFocusPolicy(Qt::NoFocus);
    refreshBtn->setCursor(Qt::PointingHandCursor);
    refreshBtn->setStyleSheet(btnSubtleCss);
    connect(refreshBtn, &QPushButton::clicked, this, [this]() { emit refreshCatalogsRequested(); });
    rightLay->addWidget(refreshBtn, 0, Qt::AlignLeft);

    rightLay->addStretch(1);
    rightScroll->setWidget(rightBox);
    colsLay->addWidget(rightScroll);

    pageLay->addWidget(colsWrap, 1);

    m_root = page;
    layout()->addWidget(m_root);
    installEscFilterRecursively(m_root);
}

#include "marketplace_panel.moc"
