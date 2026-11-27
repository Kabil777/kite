#include "action_palette.h"

#include <QGraphicsDropShadowEffect>
#include <QKeyEvent>
#include <QPainter>
#include <QPainterPath>
#include <QVBoxLayout>
#include <algorithm>

Q_DECLARE_METATYPE(KiteActionEntry)

ActionListModel::ActionListModel(QObject *parent)
    : QAbstractListModel(parent)
{
}

int ActionListModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : m_entries.size();
}

QVariant ActionListModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_entries.size()) {
        return {};
    }
    const auto &e = m_entries.at(index.row());
    if (role == Qt::DisplayRole) return e.title;
    if (role == EntryRole) return QVariant::fromValue(e);
    return {};
}

Qt::ItemFlags ActionListModel::flags(const QModelIndex &index) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_entries.size()) {
        return Qt::NoItemFlags;
    }
    const auto &e = m_entries.at(index.row());
    if (e.isSeparator || e.id == QLatin1String("__empty__")) {
        return Qt::NoItemFlags;
    }
    return Qt::ItemIsEnabled | Qt::ItemIsSelectable;
}

void ActionListModel::setEntries(QVector<KiteActionEntry> entries)
{
    beginResetModel();
    m_entries = std::move(entries);
    endResetModel();
}

const KiteActionEntry *ActionListModel::entryAt(int row) const
{
    if (row < 0 || row >= m_entries.size()) return nullptr;
    return &m_entries.at(row);
}

int ActionListModel::firstSelectable() const
{
    for (int i = 0; i < m_entries.size(); ++i) {
        if (!m_entries.at(i).isSeparator && m_entries.at(i).id != QLatin1String("__empty__")) {
            return i;
        }
    }
    return -1;
}

int ActionListModel::nextSelectable(int current, int delta) const
{
    if (m_entries.isEmpty()) return -1;
    int idx = current;
    for (int step = 0; step < m_entries.size(); ++step) {
        idx += (delta >= 0 ? 1 : -1);
        if (idx < 0 || idx >= m_entries.size()) return current;
        if (!m_entries.at(idx).isSeparator && m_entries.at(idx).id != QLatin1String("__empty__")) {
            return idx;
        }
    }
    return current;
}

ActionDelegate::ActionDelegate(const KiteTheme &theme, QObject *parent)
    : QStyledItemDelegate(parent), m_theme(theme)
{
}

QSize ActionDelegate::sizeHint(const QStyleOptionViewItem &, const QModelIndex &index) const
{
    const auto e = index.data(ActionListModel::EntryRole).value<KiteActionEntry>();
    return e.isSeparator ? QSize(0, 9) : QSize(0, 38);
}

void ActionDelegate::paint(QPainter *p, const QStyleOptionViewItem &option, const QModelIndex &index) const
{
    const auto e = index.data(ActionListModel::EntryRole).value<KiteActionEntry>();
    p->save();
    p->setRenderHint(QPainter::Antialiasing, true);

    if (e.isSeparator) {
        p->fillRect(option.rect.left() + 8, option.rect.center().y(), option.rect.width() - 16, 1,
                    KiteTheme::withAlpha(m_theme.text, 0.098));
        p->restore();
        return;
    }

    if (e.id == QLatin1String("__empty__")) {
        const QFont tf = KiteTheme::pixelFont(m_theme.resFontFamily, 14, QFont::Medium);
        p->setFont(tf);
        p->setPen(KiteTheme::withAlpha(m_theme.text, 0.50));
        p->drawText(option.rect.adjusted(10, 0, -8, 0), Qt::AlignLeft | Qt::AlignVCenter, e.title);
        p->restore();
        return;
    }

    const bool sel = option.state.testFlag(QStyle::State_Selected);
    const bool hov = option.state.testFlag(QStyle::State_MouseOver);
    if (sel || hov) {
        QPainterPath path;
        path.addRoundedRect(QRectF(option.rect), 6, 6);
        p->fillPath(path, m_theme.selected);
    }

    int rightX = option.rect.right() - 8;
    const QFont keyFont = KiteTheme::pixelFont(m_theme.resFontFamily, 11, QFont::DemiBold);
    const QFontMetrics kfm(keyFont);
    for (int i = e.shortcuts.size() - 1; i >= 0; --i) {
        const QString &key = e.shortcuts.at(i);
        const int kw = std::max(20, kfm.horizontalAdvance(key) + 12);
        const int kh = 22;
        const QRect pill(rightX - kw, option.rect.center().y() - kh / 2, kw, kh);
        QPainterPath pillPath;
        pillPath.addRoundedRect(QRectF(pill), 5, 5);
        p->fillPath(pillPath, KiteTheme::withAlpha(m_theme.text, 0.09));
        p->setPen(QPen(KiteTheme::withAlpha(m_theme.text, 0.12), 1.0));
        p->drawPath(pillPath);
        p->setFont(keyFont);
        p->setPen(KiteTheme::withAlpha(m_theme.text, 0.88));
        p->drawText(pill, Qt::AlignCenter, key);
        rightX = pill.left() - 3;
    }

    int leftX = option.rect.left() + 10;
    if (!e.glyph.isEmpty()) {
        p->setFont(KiteUiUtil::glyphFont(e.glyph, 15));
        p->setPen(m_theme.text);
        p->drawText(QRect(leftX, option.rect.top(), 20, option.rect.height()), Qt::AlignCenter, e.glyph);
        leftX += 28;
    }

    const QFont tf = KiteTheme::pixelFont(m_theme.resFontFamily, 14, QFont::Medium);
    p->setFont(tf);
    p->setPen(m_theme.text);
    const QRect titleRect(leftX, option.rect.top(), std::max(20, rightX - leftX - 6), option.rect.height());
    p->drawText(titleRect, Qt::AlignLeft | Qt::AlignVCenter,
                QFontMetrics(tf).elidedText(e.title, Qt::ElideRight, titleRect.width()));
    p->restore();
}

ActionPalette::ActionPalette(const KiteTheme &theme, QWidget *parent)
    : QFrame(parent), m_theme(theme)
{
    setVisible(false);
    setAttribute(Qt::WA_TranslucentBackground);

    auto *shadow = new QGraphicsDropShadowEffect(this);
    shadow->setBlurRadius(28);
    shadow->setOffset(0, 10);
    shadow->setColor(QColor(0, 0, 0, 165));
    setGraphicsEffect(shadow);

    auto *lay = new QVBoxLayout(this);
    lay->setContentsMargins(5, 5, 5, 0);
    lay->setSpacing(0);

    m_model = new ActionListModel(this);
    m_delegate = new ActionDelegate(theme, this);

    m_list = new QListView(this);
    m_list->setModel(m_model);
    m_list->setItemDelegate(m_delegate);
    m_list->setFrameShape(QFrame::NoFrame);
    m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_list->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_list->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
    m_list->setMouseTracking(true);
    m_list->setFocusPolicy(Qt::NoFocus);
    m_list->setUniformItemSizes(false);
    m_list->viewport()->setAutoFillBackground(false);
    m_list->setStyleSheet(QStringLiteral("QListView { background: transparent; border: none; outline: none; }"));
    connect(m_list, &QListView::entered, this, [this](const QModelIndex &idx) {
        if (const auto *e = m_model->entryAt(idx.row())) {
            if (!e->isSeparator && e->id != QLatin1String("__empty__")) {
                m_list->setCurrentIndex(idx);
            }
        }
    });
    connect(m_list, &QListView::clicked, this, [this](const QModelIndex &idx) {
        if (const auto *e = m_model->entryAt(idx.row())) {
            if (!e->isSeparator && e->id != QLatin1String("__empty__")) {
                const QString id = e->id;
                closeMenu();
                emit actionTriggered(id);
            }
        }
    });
    lay->addWidget(m_list, 1);

    lay->addSpacing(6);
    m_divider = new QWidget(this);
    m_divider->setFixedHeight(1);
    lay->addWidget(m_divider);

    m_search = new QLineEdit(this);
    m_search->setFrame(false);
    m_search->setFixedHeight(38);
    m_search->setAttribute(Qt::WA_MacShowFocusRect, false);
    m_search->setAttribute(Qt::WA_TranslucentBackground);
    m_search->setPlaceholderText(QStringLiteral("Search for actions…"));
    m_search->installEventFilter(this);
    connect(m_search, &QLineEdit::textChanged, this, &ActionPalette::applyFilter);
    lay->addWidget(m_search);

    applyTheme(theme);
}

void ActionPalette::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    m_delegate->setTheme(theme);

    m_divider->setStyleSheet(QStringLiteral("background: %1; border: none;")
                                 .arg(KiteTheme::withAlpha(theme.text, 0.098).name(QColor::HexArgb)));

    m_search->setFont(KiteTheme::pixelFont(theme.resFontFamily, 14, QFont::Medium));
    m_search->setStyleSheet(QStringLiteral(
        "QLineEdit { background: transparent; border: none; outline: none; padding: 0px 8px; margin: 0px; color: %1; }")
                                .arg(theme.text.name()));
    QPalette pal = m_search->palette();
    pal.setColor(QPalette::Text, theme.text);
    pal.setColor(QPalette::PlaceholderText, KiteTheme::withAlpha(theme.text, 0.45));
    pal.setColor(QPalette::Base, Qt::transparent);
    m_search->setPalette(pal);
    update();
}

void ActionPalette::openMenu(const QVector<KiteActionEntry> &entries)
{
    m_allEntries = entries;
    m_search->blockSignals(true);
    m_search->clear();
    m_search->blockSignals(false);
    applyFilter(QString());
    repositionInParent();
    setVisible(true);
    raise();
    m_search->setFocus();
}

void ActionPalette::closeMenu()
{
    if (!isVisible()) return;
    setVisible(false);
    emit closed();
}

void ActionPalette::repositionInParent()
{
    if (!parentWidget()) return;
    const int pw = parentWidget()->width();
    const int ph = parentWidget()->height();
    const int w = std::clamp(pw - 24, 200, 340);
    const int footerH = m_theme.footerVisible ? m_theme.footerHeight : 0;
    const int maxPanelH = std::clamp(ph - m_theme.searchHeight - footerH - 20, 96, 360);
    const int maxListH = std::max(48, maxPanelH - 54);

    int listH = 0;
    for (int i = 0; i < m_model->rowCount(); ++i) {
        const auto *e = m_model->entryAt(i);
        listH += (e && e->isSeparator) ? 9 : 38;
    }
    const int clampedListH = std::clamp(listH, 38, maxListH);
    const int h = clampedListH + 54;
    const int x = pw - w - 12;
    const int y = std::max(8, ph - footerH - h - 8);
    setGeometry(x, y, w, h);
}

void ActionPalette::applyFilter(const QString &query)
{
    const QString q = query.trimmed().toLower();
    QVector<KiteActionEntry> filtered;
    std::optional<KiteActionEntry> pendingSep;

    for (const auto &e : m_allEntries) {
        if (!q.isEmpty() && !e.isSeparator && !e.title.toLower().contains(q)) {
            continue;
        }
        if (e.isSeparator) {
            if (!filtered.isEmpty()) {
                pendingSep = e;
            }
            continue;
        }
        if (pendingSep.has_value()) {
            filtered.append(*pendingSep);
            pendingSep.reset();
        }
        filtered.append(e);
    }

    if (filtered.isEmpty()) {
        filtered.append({QStringLiteral("__empty__"), QStringLiteral("No matching actions"), QString(), {}, false});
    }

    m_model->setEntries(std::move(filtered));
    const int first = m_model->firstSelectable();
    if (first >= 0) {
        m_list->setCurrentIndex(m_model->index(first, 0));
    } else {
        m_list->clearSelection();
    }
    repositionInParent();
}

void ActionPalette::activateCurrent()
{
    const int row = m_list->currentIndex().row();
    if (const auto *e = m_model->entryAt(row)) {
        if (!e->isSeparator && e->id != QLatin1String("__empty__")) {
            const QString id = e->id;
            closeMenu();
            emit actionTriggered(id);
        }
    }
}

bool ActionPalette::eventFilter(QObject *obj, QEvent *ev)
{
    if (obj == m_search && ev->type() == QEvent::ShortcutOverride) {
        auto *ke = static_cast<QKeyEvent *>(ev);
        if (ke->key() == Qt::Key_Escape
            || ke->modifiers().testFlag(Qt::ControlModifier)
            || ke->modifiers().testFlag(Qt::AltModifier)) {
            ke->accept();
            return true;
        }
    }
    if (obj == m_search && ev->type() == QEvent::KeyPress) {
        auto *ke = static_cast<QKeyEvent *>(ev);
        const int k = ke->key();
        const bool ctrl = ke->modifiers().testFlag(Qt::ControlModifier);
        if (k == Qt::Key_Escape || (ctrl && (k == Qt::Key_K || k == Qt::Key_BracketLeft))) {
            closeMenu();
            return true;
        }
        if (k == Qt::Key_Down || (ctrl && (k == Qt::Key_N || k == Qt::Key_J))) {
            const int cur = m_list->currentIndex().row();
            const int next = m_model->nextSelectable(cur < 0 ? -1 : cur, +1);
            if (next >= 0) {
                const auto idx = m_model->index(next, 0);
                m_list->setCurrentIndex(idx);
                m_list->scrollTo(idx);
            }
            return true;
        }
        if (k == Qt::Key_Up || (ctrl && k == Qt::Key_P)) {
            const int cur = m_list->currentIndex().row();
            const int prev = m_model->nextSelectable(cur < 0 ? 0 : cur, -1);
            if (prev >= 0) {
                const auto idx = m_model->index(prev, 0);
                m_list->setCurrentIndex(idx);
                m_list->scrollTo(idx);
            }
            return true;
        }
        if (k == Qt::Key_Return || k == Qt::Key_Enter) {
            activateCurrent();
            return true;
        }
    }
    return QFrame::eventFilter(obj, ev);
}

void ActionPalette::paintEvent(QPaintEvent *ev)
{
    Q_UNUSED(ev);
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);
    const QRectF r = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    QPainterPath path;
    path.addRoundedRect(r, 8, 8);
    p.fillPath(path, m_theme.popupBackground());
    p.setPen(QPen(KiteTheme::withAlpha(m_theme.text, 0.149), 1.0));
    p.drawPath(path);
}
