#include "node_view.h"
#include "kite_models.h"

#include <QAbstractItemView>
#include <QComboBox>
#include <QFrame>
#include <QHBoxLayout>
#include <QImageReader>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QPushButton>
#include <QScrollArea>
#include <QTextBrowser>
#include <QVBoxLayout>
#include <algorithm>

NodeView::NodeView(const KiteTheme &theme, QWidget *parent)
    : QWidget(parent), m_theme(theme)
{
    auto *outer = new QVBoxLayout(this);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(0);

    m_scroll = new QScrollArea(this);
    m_scroll->setFrameShape(QFrame::NoFrame);
    m_scroll->setWidgetResizable(true);
    m_scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_scroll->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    m_scroll->setAttribute(Qt::WA_TranslucentBackground);
    m_scroll->viewport()->setAutoFillBackground(false);
    m_scroll->setStyleSheet(QStringLiteral(
        "QScrollArea { background: transparent; border: none; }"
        "QScrollBar:vertical { background: transparent; width: 6px; margin: 4px 2px; }"
        "QScrollBar::handle:vertical { background: rgba(255,255,255,0.18); border-radius: 3px; min-height: 24px; }"
        "QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical { height: 0; }"));

    m_canvas = new QWidget(m_scroll);
    m_canvas->setAttribute(Qt::WA_TranslucentBackground);
    m_rootLayout = new QVBoxLayout(m_canvas);
    m_rootLayout->setContentsMargins(20, 16, 20, 16);
    m_rootLayout->setSpacing(10);
    m_scroll->setWidget(m_canvas);

    outer->addWidget(m_scroll, 1);
}

void NodeView::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    rebuild();
}

void NodeView::clear()
{
    m_nodes = QJsonArray();
    rebuild();
}

void NodeView::setNodes(const QJsonArray &nodes, bool compact)
{
    m_nodes = nodes;
    m_compact = compact;
    rebuild();
}

QJsonObject NodeView::collectInputs() const
{
    QJsonObject out;
    for (auto it = m_inputGetters.constBegin(); it != m_inputGetters.constEnd(); ++it) {
        out.insert(it.key(), it.value()());
    }
    return out;
}

void NodeView::focusFirstInput()
{
    if (m_firstFocusable) {
        m_firstFocusable->setFocus();
    } else {
        setFocus();
    }
}

void NodeView::rebuild()
{
    m_inputGetters.clear();
    m_firstFocusable = nullptr;
    m_nodeCount = 0;

    while (QLayoutItem *li = m_rootLayout->takeAt(0)) {
        if (QWidget *w = li->widget()) {
            w->deleteLater();
        }
        delete li;
    }

    const int padX = m_compact ? 12 : 24;
    const int padY = m_compact ? 10 : 18;
    m_rootLayout->setContentsMargins(padX, padY, padX, padY);
    m_rootLayout->setSpacing(m_compact ? 8 : 12);

    for (const auto &v : m_nodes) {
        if (!v.isObject()) continue;
        if (QWidget *w = buildNode(v.toObject(), QString(), m_canvas)) {
            m_rootLayout->addWidget(w);
        }
    }
    m_rootLayout->addStretch(1);
}

QWidget *NodeView::buildNode(const QJsonObject &node, const QString &formId, QWidget *parent)
{
    ++m_nodeCount;
    const QString type = node.value(QStringLiteral("type")).toString();
    const QString id = node.value(QStringLiteral("id")).toString();
    const QJsonObject props = node.value(QStringLiteral("props")).toObject();
    const QJsonObject events = node.value(QStringLiteral("events")).toObject();
    const QJsonArray children = node.value(QStringLiteral("children")).toArray();

    const QString inputCss = QStringLiteral(
        "QLineEdit, QComboBox, QListWidget { background: %1; color: %2; border: 1px solid %3; border-radius: 7px; padding: 6px 10px; font-size: 13px; }"
        "QLineEdit:focus, QComboBox:focus, QListWidget:focus { border-color: %4; background: %5; }"
        "QComboBox::drop-down { border: none; width: 18px; }"
        "QComboBox QAbstractItemView { background: %6; color: %2; selection-background-color: %7; border: 1px solid %3; }")
                                 .arg(KiteTheme::withAlpha(m_theme.text, 0.05).name(QColor::HexArgb),
                                      m_theme.text.name(),
                                      KiteTheme::withAlpha(m_theme.text, 0.16).name(QColor::HexArgb),
                                      m_theme.accent.name(),
                                      KiteTheme::withAlpha(m_theme.accent, 0.07).name(QColor::HexArgb),
                                      m_theme.popupBackground().name(QColor::HexArgb),
                                      m_theme.selected.name());

    if (type == QLatin1String("column") || type == QLatin1String("row")) {
        auto *wrap = new QWidget(parent);
        wrap->setAttribute(Qt::WA_TranslucentBackground);
        const int sp = std::clamp(props.value(QStringLiteral("spacing")).toInt(8), 0, 48);
        const bool isRow = (type == QLatin1String("row"));
        QBoxLayout *lay = isRow
            ? static_cast<QBoxLayout *>(new QHBoxLayout(wrap))
            : static_cast<QBoxLayout *>(new QVBoxLayout(wrap));
        lay->setContentsMargins(0, 0, 0, 0);
        lay->setSpacing(sp);

        bool allButtons = !children.isEmpty();
        bool hasExpanding = false;
        for (const auto &ch : children) {
            if (!ch.isObject()) continue;
            const QString ct = ch.toObject().value(QStringLiteral("type")).toString();
            if (ct != QLatin1String("button")) {
                allButtons = false;
            }
            if (ct == QLatin1String("text_input") || ct == QLatin1String("select")
                || ct == QLatin1String("list") || ct == QLatin1String("markdown")
                || ct == QLatin1String("shortcut_hint") || ct == QLatin1String("row")) {
                hasExpanding = true;
            }
        }
        const QString align = props.value(QStringLiteral("align")).toString();
        if (isRow && (align == QLatin1String("right") || (align.isEmpty() && allButtons))) {
            lay->addStretch(1);
        }
        for (const auto &ch : children) {
            if (!ch.isObject()) continue;
            if (QWidget *w = buildNode(ch.toObject(), formId, wrap)) {
                lay->addWidget(w);
            }
        }
        if (isRow && (align == QLatin1String("left") || (align.isEmpty() && !allButtons && !hasExpanding))) {
            lay->addStretch(1);
        }
        return wrap;
    }

    if (type == QLatin1String("form")) {
        auto *card = new QFrame(parent);
        card->setObjectName(QStringLiteral("kiteNodeForm"));
        card->setStyleSheet(QStringLiteral("#kiteNodeForm { background: %1; border: 1px solid %2; border-radius: 10px; }")
                                .arg(KiteTheme::withAlpha(m_theme.text, 0.03).name(QColor::HexArgb),
                                     KiteTheme::withAlpha(m_theme.text, 0.11).name(QColor::HexArgb)));
        auto *lay = new QVBoxLayout(card);
        lay->setContentsMargins(18, 16, 18, 16);
        lay->setSpacing(10);

        const QString title = props.value(QStringLiteral("title")).toString();
        const QString desc = props.value(QStringLiteral("description")).toString();
        const QString err = props.value(QStringLiteral("error")).toString();
        const QString submitText = props.value(QStringLiteral("submit_text")).toString(QStringLiteral("Submit"));

        if (!title.isEmpty()) {
            auto *tl = new QLabel(title, card);
            tl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 16, QFont::DemiBold));
            tl->setStyleSheet(QStringLiteral("color: %1; background: transparent; border: none;").arg(m_theme.text.name()));
            tl->setWordWrap(true);
            lay->addWidget(tl);
        }
        if (!desc.isEmpty()) {
            auto *dl = new QLabel(desc, card);
            dl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Normal));
            dl->setStyleSheet(QStringLiteral("color: %1; background: transparent; border: none;").arg(m_theme.muted.name()));
            dl->setWordWrap(true);
            lay->addWidget(dl);
        }
        if (!err.isEmpty()) {
            auto *el = new QLabel(err, card);
            el->setWordWrap(true);
            el->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 12, QFont::Medium));
            el->setStyleSheet(QStringLiteral("background: rgba(220,76,76,0.16); color: #ff9a9a; border: 1px solid rgba(220,76,76,0.45); border-radius: 6px; padding: 6px 10px;"));
            lay->addWidget(el);
        }

        for (const auto &ch : children) {
            if (!ch.isObject()) continue;
            if (QWidget *w = buildNode(ch.toObject(), id, card)) {
                lay->addWidget(w);
            }
        }

        auto *btnRow = new QHBoxLayout();
        btnRow->addStretch(1);
        auto *submitBtn = new QPushButton(submitText, card);
        submitBtn->setCursor(Qt::PointingHandCursor);
        submitBtn->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::DemiBold));
        const QColor fg = m_theme.accent.lightnessF() > 0.55 ? QColor(QStringLiteral("#111318")) : QColor(QStringLiteral("#ffffff"));
        submitBtn->setStyleSheet(QStringLiteral(
            "QPushButton { background: %1; color: %2; border: none; border-radius: 7px; padding: 7px 16px; }"
            "QPushButton:hover { background: %3; }")
                                     .arg(m_theme.accent.name(), fg.name(), m_theme.accent.lighter(110).name()));
        connect(submitBtn, &QPushButton::clicked, this, [this, id]() {
            emit nodeEventTriggered(id, QStringLiteral("submit"), QJsonValue(), collectInputs());
        });
        btnRow->addWidget(submitBtn);
        lay->addSpacing(4);
        lay->addLayout(btnRow);
        if (!m_firstFocusable) {
            m_firstFocusable = submitBtn;
        }
        return card;
    }

    if (type == QLatin1String("label")) {
        auto *lbl = new QLabel(props.value(QStringLiteral("text")).toString(), parent);
        lbl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Medium));
        lbl->setStyleSheet(QStringLiteral("color: %1; background: transparent; border: none;").arg(m_theme.text.name()));
        lbl->setWordWrap(props.value(QStringLiteral("wrap")).toBool(true));
        return lbl;
    }

    if (type == QLatin1String("type_label")) {
        auto *lbl = new QLabel(props.value(QStringLiteral("text")).toString(), parent);
        lbl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 11, QFont::DemiBold));
        lbl->setStyleSheet(QStringLiteral("background: %1; color: %2; border-radius: 5px; padding: 2px 8px;")
                               .arg(KiteTheme::withAlpha(m_theme.text, 0.08).name(QColor::HexArgb), m_theme.muted.name()));
        lbl->setSizePolicy(QSizePolicy::Maximum, QSizePolicy::Preferred);
        return lbl;
    }

    if (type == QLatin1String("shortcut_hint")) {
        const QString keys = props.value(QStringLiteral("keys")).toString();
        auto *row = new QWidget(parent);
        row->setAttribute(Qt::WA_TranslucentBackground);
        auto *rl = new QHBoxLayout(row);
        rl->setContentsMargins(0, 0, 0, 0);
        rl->setSpacing(4);
        for (const QString &part : keys.split(QLatin1Char('+'), Qt::SkipEmptyParts)) {
            auto *cap = new QLabel(part.trimmed(), row);
            cap->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 11, QFont::DemiBold));
            cap->setStyleSheet(QStringLiteral("background: %1; color: %2; border: 1px solid %3; border-radius: 4px; padding: 1px 6px;")
                                   .arg(KiteTheme::withAlpha(m_theme.text, 0.08).name(QColor::HexArgb),
                                        m_theme.text.name(),
                                        KiteTheme::withAlpha(m_theme.text, 0.16).name(QColor::HexArgb)));
            rl->addWidget(cap);
        }
        rl->addStretch(1);
        return row;
    }

    if (type == QLatin1String("icon")) {
        const int sz = std::clamp(props.value(QStringLiteral("size")).toInt(28), 12, 128);
        auto *lbl = new QLabel(parent);
        lbl->setFixedSize(sz, sz);
        lbl->setPixmap(KiteUiUtil::themedIcon(props.value(QStringLiteral("name")).toString()).pixmap(sz, sz));
        return lbl;
    }

    if (type == QLatin1String("image_preview")) {
        const QString src = props.value(QStringLiteral("source")).toString();
        const QString alt = props.value(QStringLiteral("alt")).toString();
        auto *box = new QWidget(parent);
        box->setAttribute(Qt::WA_TranslucentBackground);
        auto *bl = new QVBoxLayout(box);
        bl->setContentsMargins(0, 0, 0, 0);
        bl->setSpacing(6);
        auto *imgLbl = new QLabel(box);
        imgLbl->setAlignment(Qt::AlignCenter);
        QImageReader reader(src);
        reader.setAutoTransform(true);
        const QImage img = reader.read();
        if (!img.isNull()) {
            const int maxW = m_compact ? 360 : 560;
            const int maxH = m_compact ? 240 : 320;
            imgLbl->setPixmap(QPixmap::fromImage(img).scaled(maxW, maxH, Qt::KeepAspectRatio, Qt::SmoothTransformation));
        } else {
            imgLbl->setText(alt.isEmpty() ? QStringLiteral("Image unavailable") : alt);
            imgLbl->setStyleSheet(QStringLiteral("color: %1;").arg(m_theme.muted.name()));
        }
        bl->addWidget(imgLbl);
        if (!alt.isEmpty() && !img.isNull()) {
            auto *cap = new QLabel(alt, box);
            cap->setAlignment(Qt::AlignCenter);
            cap->setWordWrap(true);
            cap->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 12, QFont::Normal));
            cap->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.muted.name()));
            bl->addWidget(cap);
        }
        return box;
    }

    if (type == QLatin1String("markdown")) {
        auto *tb = new QTextBrowser(parent);
        tb->setOpenExternalLinks(true);
        tb->setFrameShape(QFrame::NoFrame);
        tb->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::Normal));
        tb->setStyleSheet(QStringLiteral("QTextBrowser { background: transparent; color: %1; }").arg(m_theme.text.name()));
        tb->document()->setDocumentMargin(2);
        tb->setMarkdown(props.value(QStringLiteral("text")).toString());
        if (m_compact) {
            tb->setMinimumHeight(140);
        } else {
            tb->setMinimumHeight(200);
        }
        return tb;
    }

    if (type == QLatin1String("text_input")) {
        auto *le = new QLineEdit(props.value(QStringLiteral("text")).toString(), parent);
        le->setPlaceholderText(props.value(QStringLiteral("placeholder")).toString());
        if (props.value(QStringLiteral("password")).toBool(false)) {
            le->setEchoMode(QLineEdit::Password);
        }
        le->setMinimumHeight(34);
        le->setStyleSheet(inputCss);
        m_inputGetters.insert(id, [le]() { return le->text(); });
        if (!formId.isEmpty()) {
            connect(le, &QLineEdit::returnPressed, this, [this, formId]() {
                emit nodeEventTriggered(formId, QStringLiteral("submit"), QJsonValue(), collectInputs());
            });
        }
        if (events.contains(QStringLiteral("change"))) {
            connect(le, &QLineEdit::textEdited, this, [this, id](const QString &txt) {
                emit nodeEventTriggered(id, QStringLiteral("change"), txt, collectInputs());
            });
        }
        if (!m_firstFocusable || !qobject_cast<QLineEdit *>(m_firstFocusable)) {
            m_firstFocusable = le;
        }
        return le;
    }

    if (type == QLatin1String("select")) {
        auto *cb = new QComboBox(parent);
        cb->setStyleSheet(inputCss);
        cb->setMinimumHeight(34);
        for (const auto &opt : props.value(QStringLiteral("options")).toArray()) {
            cb->addItem(opt.toString());
        }
        const QString curVal = props.value(QStringLiteral("value")).toString();
        if (!curVal.isEmpty()) {
            const int idx = cb->findText(curVal);
            if (idx >= 0) cb->setCurrentIndex(idx);
        }
        m_inputGetters.insert(id, [cb]() { return cb->currentText(); });
        if (events.contains(QStringLiteral("change"))) {
            connect(cb, &QComboBox::currentTextChanged, this, [this, id](const QString &txt) {
                emit nodeEventTriggered(id, QStringLiteral("change"), txt, collectInputs());
            });
        }
        if (!m_firstFocusable) {
            m_firstFocusable = cb;
        }
        return cb;
    }

    if (type == QLatin1String("list")) {
        auto *lw = new QListWidget(parent);
        lw->setStyleSheet(inputCss);
        lw->setMinimumHeight(120);
        for (const auto &it : props.value(QStringLiteral("items")).toArray()) {
            lw->addItem(it.toString());
        }
        const QString curVal = props.value(QStringLiteral("value")).toString();
        if (!curVal.isEmpty()) {
            const auto found = lw->findItems(curVal, Qt::MatchExactly);
            if (!found.isEmpty()) lw->setCurrentItem(found.first());
        }
        m_inputGetters.insert(id, [lw]() {
            return lw->currentItem() ? lw->currentItem()->text() : QString();
        });
        if (events.contains(QStringLiteral("activate"))) {
            connect(lw, &QListWidget::itemActivated, this, [this, id](QListWidgetItem *item) {
                emit nodeEventTriggered(id, QStringLiteral("activate"), item ? item->text() : QString(), collectInputs());
            });
        }
        if (!m_firstFocusable) {
            m_firstFocusable = lw;
        }
        return lw;
    }

    if (type == QLatin1String("button")) {
        auto *btn = new QPushButton(props.value(QStringLiteral("text")).toString(id), parent);
        btn->setCursor(Qt::PointingHandCursor);
        btn->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 13, QFont::DemiBold));
        const QString variant = props.value(QStringLiteral("variant")).toString();
        if (variant == QLatin1String("primary")) {
            const QColor fg = m_theme.accent.lightnessF() > 0.55 ? QColor(QStringLiteral("#111318")) : QColor(QStringLiteral("#ffffff"));
            btn->setStyleSheet(QStringLiteral(
                "QPushButton { background: %1; color: %2; border: none; border-radius: 7px; padding: 7px 14px; }"
                "QPushButton:hover { background: %3; }")
                                   .arg(m_theme.accent.name(), fg.name(), m_theme.accent.lighter(110).name()));
        } else if (variant == QLatin1String("danger")) {
            btn->setStyleSheet(QStringLiteral(
                "QPushButton { background: rgba(220,76,76,0.22); color: #ff9a9a; border: 1px solid rgba(220,76,76,0.45); border-radius: 7px; padding: 7px 14px; }"
                "QPushButton:hover { background: rgba(220,76,76,0.34); }"));
        } else {
            btn->setStyleSheet(QStringLiteral(
                "QPushButton { background: %1; color: %2; border: 1px solid %3; border-radius: 7px; padding: 7px 14px; }"
                "QPushButton:hover { background: %4; }")
                                   .arg(KiteTheme::withAlpha(m_theme.text, 0.06).name(QColor::HexArgb),
                                        m_theme.text.name(),
                                        KiteTheme::withAlpha(m_theme.text, 0.14).name(QColor::HexArgb),
                                        KiteTheme::withAlpha(m_theme.text, 0.12).name(QColor::HexArgb)));
        }
        connect(btn, &QPushButton::clicked, this, [this, id]() {
            emit nodeEventTriggered(id, QStringLiteral("activate"), QJsonValue(), collectInputs());
        });
        if (!m_firstFocusable) {
            m_firstFocusable = btn;
        }
        return btn;
    }

    return nullptr;
}
