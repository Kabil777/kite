#include "filter_menu.h"
#include "kite_core.h"
#include "kite_models.h"

#include <QGraphicsDropShadowEffect>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeyEvent>
#include <QPainter>
#include <QPainterPath>
#include <QVBoxLayout>
#include <algorithm>

Q_DECLARE_METATYPE(KiteFilterOption)

FilterOptionModel::FilterOptionModel(QObject *parent)
    : QAbstractListModel(parent)
{
}

int FilterOptionModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : m_options.size();
}

QVariant FilterOptionModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_options.size()) {
        return {};
    }
    const auto &opt = m_options.at(index.row());
    if (role == Qt::DisplayRole) return opt.label;
    if (role == OptionRole) return QVariant::fromValue(opt);
    if (role == ActiveRole) return (opt.index == m_activeIdx);
    return {};
}

Qt::ItemFlags FilterOptionModel::flags(const QModelIndex &index) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_options.size()) {
        return Qt::NoItemFlags;
    }
    return Qt::ItemIsEnabled | Qt::ItemIsSelectable;
}

void FilterOptionModel::setOptions(QVector<KiteFilterOption> options, int activeIdx)
{
    beginResetModel();
    m_options = std::move(options);
    m_activeIdx = activeIdx;
    endResetModel();
}

const KiteFilterOption *FilterOptionModel::optionAt(int row) const
{
    if (row < 0 || row >= m_options.size()) return nullptr;
    return &m_options.at(row);
}

FilterOptionDelegate::FilterOptionDelegate(const KiteTheme &theme, QObject *parent)
    : QStyledItemDelegate(parent), m_theme(theme)
{
}

QSize FilterOptionDelegate::sizeHint(const QStyleOptionViewItem &, const QModelIndex &) const
{
    return QSize(0, 38);
}

void FilterOptionDelegate::paint(QPainter *p, const QStyleOptionViewItem &option, const QModelIndex &index) const
{
    const auto opt = index.data(FilterOptionModel::OptionRole).value<KiteFilterOption>();
    const bool isActive = index.data(FilterOptionModel::ActiveRole).toBool();

    p->save();
    p->setRenderHint(QPainter::Antialiasing, true);

    const bool sel = option.state.testFlag(QStyle::State_Selected);
    const bool hov = option.state.testFlag(QStyle::State_MouseOver);
    if (sel || hov) {
        QPainterPath path;
        path.addRoundedRect(QRectF(option.rect), 6, 6);
        p->fillPath(path, m_theme.selected);
    }

    int leftX = option.rect.left() + 10;
    if (!opt.glyph.isEmpty()) {
        p->setFont(KiteUiUtil::glyphFont(opt.glyph, 15));
        p->setPen(m_theme.text);
        p->drawText(QRect(leftX, option.rect.top(), 20, option.rect.height()), Qt::AlignCenter, opt.glyph);
        leftX += 28;
    }

    int rightReserve = 10;
    if (isActive) {
        const QString chk = QStringLiteral("\uf00c");
        p->setFont(KiteUiUtil::glyphFont(chk, 12));
        p->setPen(KiteTheme::withAlpha(m_theme.text, 0.85));
        p->drawText(QRect(option.rect.right() - 26, option.rect.top(), 18, option.rect.height()), Qt::AlignCenter, chk);
        rightReserve = 30;
    }

    const QFont tf = KiteTheme::pixelFont(m_theme.resFontFamily, 14, QFont::Medium);
    p->setFont(tf);
    p->setPen(m_theme.text);
    const QRect titleRect(leftX, option.rect.top(), std::max(20, option.rect.right() - rightReserve - leftX), option.rect.height());
    p->drawText(titleRect, Qt::AlignLeft | Qt::AlignVCenter,
                QFontMetrics(tf).elidedText(opt.label, Qt::ElideRight, titleRect.width()));
    p->restore();
}

FilterMenu::FilterMenu(const KiteTheme &theme, QWidget *parent)
    : QFrame(parent), m_theme(theme)
{
    setVisible(false);
    setAttribute(Qt::WA_TranslucentBackground);
    setFocusPolicy(Qt::StrongFocus);

    auto *shadow = new QGraphicsDropShadowEffect(this);
    shadow->setBlurRadius(28);
    shadow->setOffset(0, 10);
    shadow->setColor(QColor(0, 0, 0, 165));
    setGraphicsEffect(shadow);

    auto *lay = new QVBoxLayout(this);
    lay->setContentsMargins(5, 5, 5, 5);
    lay->setSpacing(0);

    m_model = new FilterOptionModel(this);
    m_delegate = new FilterOptionDelegate(theme, this);

    m_list = new QListView(this);
    m_list->setModel(m_model);
    m_list->setItemDelegate(m_delegate);
    m_list->setFrameShape(QFrame::NoFrame);
    m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_list->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_list->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
    m_list->setMouseTracking(true);
    m_list->setFocusPolicy(Qt::StrongFocus);
    m_list->setUniformItemSizes(true);
    m_list->viewport()->setAutoFillBackground(false);
    m_list->setStyleSheet(QStringLiteral("QListView { background: transparent; border: none; outline: none; }"));
    m_list->installEventFilter(this);

    connect(m_list, &QListView::entered, this, [this](const QModelIndex &idx) {
        if (idx.isValid()) {
            m_list->setCurrentIndex(idx);
        }
    });
    connect(m_list, &QListView::clicked, this, [this](const QModelIndex &idx) {
        if (const auto *opt = m_model->optionAt(idx.row())) {
            const int chosen = opt->index;
            closeMenu();
            emit optionSelected(chosen);
        }
    });
    lay->addWidget(m_list, 1);
}

void FilterMenu::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    m_delegate->setTheme(theme);
    update();
}

void FilterMenu::openMenu(const QVector<KiteFilterOption> &options, int activeIdx, const QRect &anchorRectInParent)
{
    m_pendingG = false;
    m_anchorRect = anchorRectInParent;
    m_model->setOptions(options, activeIdx);

    int targetRow = 0;
    for (int i = 0; i < options.size(); ++i) {
        if (options.at(i).index == activeIdx) {
            targetRow = i;
            break;
        }
    }
    if (!options.isEmpty()) {
        m_list->setCurrentIndex(m_model->index(targetRow, 0));
    }
    repositionInParent();
    setVisible(true);
    raise();
    m_list->setFocus();
}

void FilterMenu::closeMenu()
{
    m_pendingG = false;
    if (!isVisible()) return;
    setVisible(false);
    emit closed();
}

void FilterMenu::repositionInParent()
{
    if (!parentWidget()) return;
    const int pw = parentWidget()->width();
    const int ph = parentWidget()->height();
    const int w = std::max(196, m_anchorRect.width());
    const int listH = std::max(38, m_model->rowCount() * 38);
    const int h = std::min(listH + 10, std::max(48, ph - m_anchorRect.bottom() - 16));

    int x = m_anchorRect.right() - w + 1;
    x = std::clamp(x, 8, std::max(8, pw - w - 12));
    int y = m_anchorRect.bottom() + 6;
    if (y + h > ph - 8) {
        y = std::max(8, ph - h - 8);
    }
    setGeometry(x, y, w, h);
}

int FilterMenu::highlightedRow() const
{
    return m_list->currentIndex().row();
}

void FilterMenu::setHighlightRow(int row)
{
    const int count = m_model->rowCount();
    if (count <= 0) return;
    const int clamped = std::clamp(row, 0, count - 1);
    const auto idx = m_model->index(clamped, 0);
    m_list->setCurrentIndex(idx);
    m_list->scrollTo(idx);
}

void FilterMenu::moveHighlight(int delta)
{
    const int count = m_model->rowCount();
    if (count <= 0) return;
    int cur = m_list->currentIndex().row();
    if (cur < 0) cur = 0;
    const int next = std::clamp(cur + delta, 0, count - 1);
    setHighlightRow(next);
}

void FilterMenu::confirmCurrent()
{
    const int row = m_list->currentIndex().row();
    if (const auto *opt = m_model->optionAt(row)) {
        const int chosen = opt->index;
        closeMenu();
        emit optionSelected(chosen);
    }
}

bool FilterMenu::handleNavigationKey(QKeyEvent *ev)
{
    if (m_core) {
        QString keyName, keyChar;
        QStringList modList;
        bool isCtrl = false;
        KiteUiUtil::extractKeySpec(ev, keyName, keyChar, modList, isCtrl);
        const QByteArray modsBytes =
            QJsonDocument(QJsonArray::fromStringList(modList)).toJson(QJsonDocument::Compact);
        char *raw = kite_core_input_menu_key_json(
            m_core, keyName.toUtf8().constData(), modsBytes.constData(), &m_pendingG);
        if (raw) {
            const auto obj = QJsonDocument::fromJson(QByteArray(raw)).object();
            kite_string_free(raw);
            if (!obj.value(QStringLiteral("handled")).toBool(false)) {
                return false;
            }
            const QString act = obj.value(QStringLiteral("action")).toString();
            if (act == QLatin1String("close")) {
                closeMenu();
            } else if (act == QLatin1String("move_down")) {
                moveHighlight(+1);
            } else if (act == QLatin1String("move_up")) {
                moveHighlight(-1);
            } else if (act == QLatin1String("select_first")) {
                setHighlightRow(0);
            } else if (act == QLatin1String("select_last")) {
                setHighlightRow(m_model->rowCount() - 1);
            } else if (act == QLatin1String("confirm")) {
                confirmCurrent();
            }
            return true;
        }
    }

    const int k = ev->key();
    const auto mods = ev->modifiers();
    const bool ctrl = mods.testFlag(Qt::ControlModifier);
    const bool shift = mods.testFlag(Qt::ShiftModifier);

    if (k == Qt::Key_Escape || (ctrl && k == Qt::Key_BracketLeft)
        || k == Qt::Key_Q || k == Qt::Key_Slash || k == Qt::Key_H || k == Qt::Key_Left) {
        closeMenu();
        return true;
    }

    if (m_pendingG) {
        m_pendingG = false;
        if (k == Qt::Key_G && !shift && !ctrl) {
            setHighlightRow(0);
            return true;
        }
    }

    if (k == Qt::Key_G) {
        if (shift) {
            setHighlightRow(m_model->rowCount() - 1);
        } else {
            m_pendingG = true;
        }
        return true;
    }

    if (k == Qt::Key_J || k == Qt::Key_Down || k == Qt::Key_Tab || (ctrl && k == Qt::Key_N)) {
        m_pendingG = false;
        moveHighlight(+1);
        return true;
    }
    if (k == Qt::Key_K || k == Qt::Key_Up || k == Qt::Key_Backtab || (ctrl && k == Qt::Key_P)) {
        m_pendingG = false;
        moveHighlight(-1);
        return true;
    }
    if (k == Qt::Key_Home) {
        m_pendingG = false;
        setHighlightRow(0);
        return true;
    }
    if (k == Qt::Key_End) {
        m_pendingG = false;
        setHighlightRow(m_model->rowCount() - 1);
        return true;
    }
    if (k == Qt::Key_Return || k == Qt::Key_Enter || k == Qt::Key_Space
        || k == Qt::Key_L || k == Qt::Key_Right) {
        m_pendingG = false;
        confirmCurrent();
        return true;
    }
    return false;
}

bool FilterMenu::eventFilter(QObject *obj, QEvent *ev)
{
    if (obj == m_list && ev->type() == QEvent::ShortcutOverride) {
        auto *ke = static_cast<QKeyEvent *>(ev);
        if (ke->key() == Qt::Key_Escape
            || ke->modifiers().testFlag(Qt::ControlModifier)
            || ke->modifiers().testFlag(Qt::AltModifier)) {
            ke->accept();
            return true;
        }
    }
    if (obj == m_list && ev->type() == QEvent::KeyPress) {
        auto *ke = static_cast<QKeyEvent *>(ev);
        if (handleNavigationKey(ke)) {
            ke->accept();
            return true;
        }
    }
    return QFrame::eventFilter(obj, ev);
}

void FilterMenu::keyPressEvent(QKeyEvent *ev)
{
    if (handleNavigationKey(ev)) {
        ev->accept();
        return;
    }
    QFrame::keyPressEvent(ev);
}

void FilterMenu::paintEvent(QPaintEvent *)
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
