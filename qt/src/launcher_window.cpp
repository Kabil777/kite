#include "launcher_window.h"

#include <QApplication>
#include <QClipboard>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMetaObject>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPointer>
#include <QProcess>
#include <QScreen>
#include <QScrollBar>
#include <QStackedLayout>
#include <QThread>
#include <QThreadPool>
#include <QUrl>
#include <QVBoxLayout>
#include <algorithm>
#include <cmath>
#include <cstdio>

static QString selectedItemCopyText(const KiteResultItem &it)
{
    if (!it.expression.isEmpty()) return it.expression;
    if (!it.actionValue.isEmpty()) return it.actionValue;
    return it.title;
}

static QVector<KiteResultItem> pluginConflictItemsFromArray(
    const QJsonArray &candidates, const QString &reasonLabel, const QString &query, const QString &configField)
{
    QVector<KiteResultItem> out;
    out.reserve(candidates.size());
    for (const auto &v : candidates) {
        const auto o = v.toObject();
        const QString pid = o.value(QStringLiteral("plugin_id")).toString();
        const QString name = o.value(QStringLiteral("plugin_name")).toString(pid);
        const QString icon = o.value(QStringLiteral("icon")).toString();
        const QString glyph = o.value(QStringLiteral("glyph")).toString();
        if (pid.isEmpty()) continue;
        KiteResultItem it;
        it.id = QStringLiteral("conflict:") + pid;
        it.title = name;
        it.subtitle = reasonLabel + QStringLiteral(" conflict · Enter to open (pin via plugins.") + pid + QLatin1Char('.') + configField + QLatin1Char(')');
        it.icon = icon;
        it.glyph = glyph.isEmpty() ? QStringLiteral("\uf1b3") : glyph;
        it.expression = query;
        it.typeLabel = QStringLiteral("Plugin");
        it.actionType = QStringLiteral("plugin_prefix_choose");
        it.actionValue = pid;
        out.append(std::move(it));
    }
    return out;
}

static QWidget *wrapViewWithEmptyLabel(QListView *view, QLabel *emptyLbl, QWidget *parent)
{
    auto *wrap = new QWidget(parent);
    auto *grid = new QStackedLayout(wrap);
    grid->setStackingMode(QStackedLayout::StackAll);
    grid->setContentsMargins(0, 0, 0, 0);
    grid->addWidget(view);
    grid->addWidget(emptyLbl);
    emptyLbl->setAttribute(Qt::WA_TransparentForMouseEvents, true);
    emptyLbl->setAlignment(Qt::AlignCenter);
    emptyLbl->setWordWrap(true);
    emptyLbl->setVisible(false);
    return wrap;
}

static void configureResultView(QListView *view, ResultModel *model, ResultDelegate *del)
{
    view->setModel(model);
    view->setItemDelegate(del);
    view->setFrameShape(QFrame::NoFrame);
    view->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    view->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    view->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
    view->setMouseTracking(true);
    view->setFocusPolicy(Qt::NoFocus);
    view->setSelectionMode(QAbstractItemView::SingleSelection);
    view->viewport()->setAutoFillBackground(false);
    view->setAttribute(Qt::WA_TranslucentBackground);
    view->setStyleSheet(QStringLiteral("QListView { background: transparent; border: none; outline: none; padding: 0px; }"));
}

LauncherWindow::LauncherWindow(KiteCore *core, const KiteTheme &theme, QWidget *parent)
    : QWidget(parent), m_core(core), m_theme(theme)
{
    setWindowTitle(QStringLiteral("KITE"));
    setWindowFlags(Qt::FramelessWindowHint);
    setAttribute(Qt::WA_TranslucentBackground);
    setFixedSize(m_theme.winWidth, m_theme.winHeight);
    winId();

    KiteUiUtil::configureIconTheme(m_theme.iconTheme);

    m_thumbs = new ThumbnailCache(this);
    connect(m_thumbs, &ThumbnailCache::thumbnailReady, this, [this]() {
        if (m_stageView->isVisible()) m_stageView->viewport()->update();
    });

    auto *outerLay = new QVBoxLayout(this);
    outerLay->setContentsMargins(0, 0, 0, 0);
    outerLay->setSpacing(0);

    // Search bar
    m_searchBar = new SearchBar(m_theme, this);
    m_searchBar->entry()->setKeyInterceptor([this](QKeyEvent *ev) { return handleSearchKey(ev); });
    connect(m_searchBar, &SearchBar::backClicked, this, &LauncherWindow::handleBackAction);
    connect(m_searchBar, &SearchBar::textEditedByUser, this, &LauncherWindow::handleSearchTextEdited);
    connect(m_searchBar, &SearchBar::filterClicked, this, [this]() { toggleFilterMenu(false); });
    outerLay->addWidget(m_searchBar);

    // Stacked content
    m_stack = new QStackedWidget(this);

    // Page 0: Root list
    m_rootModel = new ResultModel(this);
    m_rootDelegate = new ResultDelegate(m_theme, m_thumbs, this);
    m_rootView = new KiteListView(this);
    configureResultView(m_rootView, m_rootModel, m_rootDelegate);
    m_rootEmptyLbl = new QLabel(QStringLiteral("No matching results"), this);
    m_rootPage = wrapViewWithEmptyLabel(m_rootView, m_rootEmptyLbl, this);
    connect(m_rootView, &QListView::clicked, this, [this](const QModelIndex &idx) {
        if (const auto *it = m_rootModel->itemAt(idx.row())) {
            if (!it->isHeader) activateItem(*it);
        }
    });
    connect(m_rootView->selectionModel(), &QItemSelectionModel::currentChanged,
            this, &LauncherWindow::handleSelectionChanged);
    m_stack->addWidget(m_rootPage);

    outerLay->addWidget(m_stack, 1);

    // Footer bar
    m_footerBar = new FooterBar(m_theme, this);
    connect(m_footerBar, &FooterBar::modeClicked, this, &LauncherWindow::handleToggleModeClicked);
    connect(m_footerBar, &FooterBar::primaryClicked, this, &LauncherWindow::handlePrimaryActivate);
    connect(m_footerBar, &FooterBar::actionsClicked, this, &LauncherWindow::toggleActionMenu);
    outerLay->addWidget(m_footerBar);

    m_debounceTimer = new QTimer(this);
    m_debounceTimer->setSingleShot(true);
    m_debounceTimer->setInterval(90);
    connect(m_debounceTimer, &QTimer::timeout, this, [this]() {
        if (m_stages.isEmpty()) {
            if (kite_core_is_backend_query(m_core, m_pendingQuery.toUtf8().constData())) {
                runQueryForStage(QString(), m_pendingQuery, QString());
            }
        } else {
            const auto &top = m_stages.last();
            runQueryForStage(top.pluginId, m_pendingQuery, top.filesDir);
        }
    });

    m_previewTimer = new QTimer(this);
    m_previewTimer->setSingleShot(true);
    m_previewTimer->setInterval(70);
    connect(m_previewTimer, &QTimer::timeout, this, &LauncherWindow::scheduleClipboardPreview);

    m_watcherTimer = new QTimer(this);
    m_watcherTimer->setInterval(200);
    connect(m_watcherTimer, &QTimer::timeout, this, [this]() {
        if (kite_core_poll_config_changed(m_core)) {
            char *cfgRaw = kite_core_config_json(m_core);
            const KiteTheme next = KiteTheme::fromJson(QByteArray(cfgRaw));
            kite_string_free(cfgRaw);
            applyThemeToAll(next);
            if (m_stages.isEmpty() && !m_exOverlayActive) {
                refreshRootList(m_rootQuery);
            }
            syncInputStageState();
        }
    });

    applyThemeToAll(m_theme);
    refreshRootList(QString());
    syncInputStageState();
    m_searchBar->grabEntryFocus();
    qApp->installEventFilter(this);

    // Post-paint async startup: keeps first window map minimal
    QTimer::singleShot(0, this, [this]() {
        m_watcherTimer->start();
        KiteUiUtil::saveIconCacheIfDirty();
        if (m_dmenuMode) {
            return;
        }

        const QByteArray warmCfg = takeConfigJson().toUtf8();
        Q_UNUSED(warmCfg);
        QPointer<LauncherWindow> self(this);
        QThreadPool::globalInstance()->start([self]() {
            char *appsJson = kite_scan_apps_json();
            const QByteArray data(appsJson);
            kite_string_free(appsJson);
            QMetaObject::invokeMethod(self, [self, data]() {
                if (!self) return;
                if (kite_core_apply_apps_json(self->m_core, data.constData()) && self->m_stages.isEmpty() && !self->m_exOverlayActive) {
                    self->refreshRootList(self->m_rootQuery);
                }
                KiteUiUtil::saveIconCacheIfDirty();
            }, Qt::QueuedConnection);
        });
    });
}

void LauncherWindow::ensureStagePage()
{
    if (m_stagePage) return;
    m_stageSplitter = new QSplitter(Qt::Horizontal, this);
    m_stageSplitter->setHandleWidth(0);
    m_stageSplitter->setStyleSheet(QStringLiteral("QSplitter { background: transparent; }"));

    m_stageModel = new ResultModel(this);
    m_stageDelegate = new ResultDelegate(m_theme, m_thumbs, this);
    m_stageView = new KiteListView(this);
    configureResultView(m_stageView, m_stageModel, m_stageDelegate);
    m_stageEmptyLbl = new QLabel(QStringLiteral("No matching results"), this);
    m_stageEmptyLbl->setFont(KiteTheme::pixelFont(m_theme.resFontFamily, 14, QFont::Medium));
    m_stageEmptyLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(m_theme.muted.name()));
    auto *stageListWrap = wrapViewWithEmptyLabel(m_stageView, m_stageEmptyLbl, m_stageSplitter);
    connect(m_stageView, &QListView::clicked, this, [this](const QModelIndex &idx) {
        if (const auto *it = m_stageModel->itemAt(idx.row())) {
            if (!it->isHeader) {
                if (!m_stages.isEmpty() && m_stages.last().pluginId == QLatin1String("clipboard")) {
                    scheduleClipboardPreview();
                } else {
                    activateItem(*it);
                }
            }
        }
    });
    connect(m_stageView, &QListView::doubleClicked, this, [this](const QModelIndex &idx) {
        if (const auto *it = m_stageModel->itemAt(idx.row())) {
            if (!it->isHeader) activateItem(*it);
        }
    });
    connect(m_stageView->selectionModel(), &QItemSelectionModel::currentChanged,
            this, &LauncherWindow::handleSelectionChanged);

    m_detailPanel = new DetailPanel(m_theme, m_stageSplitter);
    m_detailPanel->setVisible(false);
    m_stageSplitter->addWidget(stageListWrap);
    m_stageSplitter->addWidget(m_detailPanel);
    m_stageSplitter->setStretchFactor(0, 40);
    m_stageSplitter->setStretchFactor(1, 60);
    m_stagePage = m_stageSplitter;
    m_stack->addWidget(m_stagePage);
}

void LauncherWindow::ensureMarketplacePanel()
{
    if (m_marketplacePanel) return;
    m_marketplacePanel = new MarketplacePanel(m_theme, this);
    connect(m_marketplacePanel, &MarketplacePanel::toggleEnabledRequested, this, [this](const QString &pid, bool on) {
        char *res = kite_marketplace_toggle_enabled(pid.toUtf8().constData(), on);
        kite_string_free(res);
        kite_core_reload_all(m_core);
        reloadMarketplace(pid);
    });
    connect(m_marketplacePanel, &MarketplacePanel::installRequested, this, [this](const QString &target) {
        m_searchBar->setLoading(true);
        QPointer<LauncherWindow> self(this);
        QThreadPool::globalInstance()->start([self, target]() {
            char *raw = kite_marketplace_install_json(target.toUtf8().constData(), true);
            const QByteArray bytes(raw);
            kite_string_free(raw);
            QMetaObject::invokeMethod(self, [self, bytes, target]() {
                if (!self) return;
                self->m_searchBar->setLoading(false);
                const auto obj = QJsonDocument::fromJson(bytes).object();
                if (!obj.value(QStringLiteral("ok")).toBool(false)) {
                    self->showToast(QStringLiteral("Install Failed"), obj.value(QStringLiteral("error")).toString(), true);
                    return;
                }
                const QString id = obj.value(QStringLiteral("id")).toString();
                kite_core_reload_all(self->m_core);
                self->reloadMarketplace(id);
                self->showToast(QStringLiteral("Installed"), id);
            }, Qt::QueuedConnection);
        });
    });
    connect(m_marketplacePanel, &MarketplacePanel::updateRequested, this, [this](const QString &pid) {
        m_searchBar->setLoading(true);
        QPointer<LauncherWindow> self(this);
        QThreadPool::globalInstance()->start([self, pid]() {
            char *raw = kite_marketplace_update_json(pid.toUtf8().constData());
            const QByteArray bytes(raw);
            kite_string_free(raw);
            QMetaObject::invokeMethod(self, [self, bytes, pid]() {
                if (!self) return;
                self->m_searchBar->setLoading(false);
                const auto obj = QJsonDocument::fromJson(bytes).object();
                if (!obj.value(QStringLiteral("ok")).toBool(false)) {
                    self->showToast(QStringLiteral("Update Failed"), obj.value(QStringLiteral("error")).toString(), true);
                    return;
                }
                kite_core_reload_all(self->m_core);
                self->reloadMarketplace(pid);
                self->showToast(QStringLiteral("Updated"), pid);
            }, Qt::QueuedConnection);
        });
    });
    connect(m_marketplacePanel, &MarketplacePanel::uninstallRequested, this, [this](const QString &pid) {
        m_searchBar->setLoading(true);
        QPointer<LauncherWindow> self(this);
        QThreadPool::globalInstance()->start([self, pid]() {
            char *raw = kite_marketplace_uninstall_json(pid.toUtf8().constData());
            const QByteArray bytes(raw);
            kite_string_free(raw);
            QMetaObject::invokeMethod(self, [self, bytes, pid]() {
                if (!self) return;
                self->m_searchBar->setLoading(false);
                const auto obj = QJsonDocument::fromJson(bytes).object();
                if (!obj.value(QStringLiteral("ok")).toBool(false)) {
                    self->showToast(QStringLiteral("Uninstall Failed"), obj.value(QStringLiteral("error")).toString(), true);
                    return;
                }
                kite_core_reload_all(self->m_core);
                self->popStage();
                self->reloadMarketplace();
                self->showToast(QStringLiteral("Uninstalled"), pid);
            }, Qt::QueuedConnection);
        });
    });
    connect(m_marketplacePanel, &MarketplacePanel::saveConfigRequested, this,
            [this](const QString &pid, const QJsonObject &values, const QJsonObject &defaults) {
                saveMarketplaceConfig(pid, values, defaults);
            });
    connect(m_marketplacePanel, &MarketplacePanel::resetConfigRequested, this, [this](const QString &pid) {
        char *res = kite_marketplace_reset_overrides(pid.toUtf8().constData());
        kite_string_free(res);
        kite_core_reload_all(m_core);
        reloadMarketplace(pid);
        showToast(QStringLiteral("Defaults Restored"), pid + QStringLiteral(" · reset to bundled defaults"));
    });
    connect(m_marketplacePanel, &MarketplacePanel::openConfigFileRequested, this, []() {
        kite_open_config_in_editor();
    });
    connect(m_marketplacePanel, &MarketplacePanel::refreshCatalogsRequested, this, &LauncherWindow::refreshMarketplaceRefresh);
    connect(m_marketplacePanel, &MarketplacePanel::escapePressed, this, &LauncherWindow::handleBackAction);
    m_stack->addWidget(m_marketplacePanel);
}

void LauncherWindow::ensureMarkdownView()
{
    if (m_markdownView) return;
    m_markdownView = new MarkdownView(m_theme, this);
    m_markdownView->installEventFilter(this);
    connect(m_markdownView, &MarkdownView::backRequested, this, [this]() {
        if (!m_howtoOpenPid.isEmpty()) {
            toggleHowto();
        }
    });
    connect(m_markdownView, &MarkdownView::actionsRequested, this, &LauncherWindow::toggleActionMenu);
    connect(m_markdownView, &MarkdownView::copiedText, this, [this](const QString &preview) {
        showToast(QStringLiteral("Copied Snippet"), preview);
    });
    m_stack->addWidget(m_markdownView);
}

void LauncherWindow::ensureNodeView()
{
    if (m_nodeView) return;
    m_nodeView = new NodeView(m_theme, this);
    connect(m_nodeView, &NodeView::nodeEventTriggered, this,
            [this](const QString &nodeId, const QString &eventName, const QJsonValue &val, const QJsonObject &inputs) {
                if (m_stages.isEmpty()) return;
                dispatchPluginNodeEvent(m_stages.last().pluginId, nodeId, eventName, val, inputs);
            });
    m_stack->addWidget(m_nodeView);
}

void LauncherWindow::showNodeStage(const QJsonArray &nodes, const QString &placeholder)
{
    ensureNodeView();
    m_nodeView->setNodes(nodes, false);
    if (m_detailPanel) m_detailPanel->setVisible(false);
    m_searchBar->setBackMode(true, true);
    m_searchBar->setEditable(false);
    m_searchBar->setFilterVisible(false);
    if (!placeholder.isEmpty()) {
        m_searchBar->setPlaceholder(placeholder);
    }
    m_stack->setCurrentWidget(m_nodeView);
    syncInputStageState();
    updateFooterSelection();
    m_nodeView->focusFirstInput();
}

void LauncherWindow::dispatchPluginNodeEvent(
    const QString &pluginId,
    const QString &nodeId,
    const QString &eventName,
    const QJsonValue &value,
    const QJsonObject &inputs)
{
    if (pluginId.isEmpty() || nodeId.isEmpty()) return;
    const QString subq = m_searchBar->text();
    const QByteArray cfgBytes = takeConfigJson().toUtf8();
    const QJsonObject payload{
        {QStringLiteral("value"), value},
        {QStringLiteral("inputs"), inputs},
    };
    const QByteArray payloadBytes = QJsonDocument(payload).toJson(QJsonDocument::Compact);
    const QByteArray evBytes = eventName.toUtf8();

    m_searchBar->setLoading(true);
    QPointer<LauncherWindow> self(this);
    QThreadPool::globalInstance()->start([self, cfgBytes, pluginId, subq, nodeId, evBytes, payloadBytes]() {
        char *raw = kite_run_plugin_node_event_json(
            cfgBytes.constData(),
            pluginId.toUtf8().constData(),
            subq.toUtf8().constData(),
            nodeId.toUtf8().constData(),
            evBytes.constData(),
            payloadBytes.constData());
        const QByteArray bytes(raw);
        kite_string_free(raw);
        QMetaObject::invokeMethod(self, [self, bytes, pluginId]() {
            if (!self) return;
            self->m_searchBar->setLoading(false);
            const auto root = QJsonDocument::fromJson(bytes).object();
            if (!root.value(QStringLiteral("ok")).toBool(false)) {
                self->showToast(QStringLiteral("Plugin Error"), root.value(QStringLiteral("error")).toString(), true);
                return;
            }
            const auto out = root.value(QStringLiteral("outcome")).toObject();
            const QString kind = out.value(QStringLiteral("kind")).toString();
            if (kind == QLatin1String("toast")) {
                self->showToast(out.value(QStringLiteral("title")).toString(),
                                out.value(QStringLiteral("body")).toString(),
                                out.value(QStringLiteral("is_error")).toBool(false));
                return;
            }
            if (kind == QLatin1String("view")) {
                const QString err = out.value(QStringLiteral("error")).toString();
                if (!err.isEmpty()) {
                    self->showToast(QStringLiteral("Plugin Error"), err, true);
                    return;
                }
                const auto items = KiteResultItem::listFromJson(
                    QJsonDocument(out.value(QStringLiteral("results")).toArray()).toJson(QJsonDocument::Compact));
                const auto nodes = out.value(QStringLiteral("nodes")).toArray();
                const auto actions = KitePluginMenuAction::listFromJsonArray(out.value(QStringLiteral("actions")).toArray());
                QStringList filters;
                for (const auto &fv : out.value(QStringLiteral("filters")).toArray()) {
                    filters.append(fv.toString());
                }
                KiteSurfaceConfig surf;
                if (out.value(QStringLiteral("catalog")).isObject()) {
                    surf = KiteSurfaceConfig::fromJson(out.value(QStringLiteral("catalog")).toObject());
                } else if (!self->m_stages.isEmpty() && self->m_stages.last().pluginId == pluginId) {
                    surf = self->m_stages.last().surface;
                }
                if (!self->m_stages.isEmpty() && self->m_stages.last().pluginId == pluginId) {
                    auto &cur = self->m_stages.last();
                    cur.items = items;
                    cur.nodes = nodes;
                    cur.surface = surf;
                    cur.pluginActions = actions;
                    cur.pluginFilters = filters;
                    if (!nodes.isEmpty() && items.isEmpty()) {
                        self->showNodeStage(nodes, !surf.placeholder.isEmpty() ? surf.placeholder : cur.placeholder);
                    } else {
                        self->ensureStagePage();
                        self->applyStageSurface(surf);
                        const bool showDetail = (pluginId == QLatin1String("clipboard") || surf.viewMode == ViewMode::ListDetail);
                        self->m_detailPanel->setVisible(showDetail);
                        self->m_searchBar->setBackMode(true, false);
                        self->m_searchBar->setEditable(true);
                        self->m_searchBar->setFilterVisible(!filters.isEmpty(), cur.pluginFilterIdx);
                        if (!filters.isEmpty()) {
                            self->m_searchBar->setFilterLabel(filters.at(std::clamp(cur.pluginFilterIdx, 0, int(filters.size()) - 1)));
                        }
                        self->m_stack->setCurrentWidget(self->m_stagePage);
                        self->presentResults(items, surf, KiteUiUtil::emptyHintForPlugin(pluginId));
                        if (showDetail) self->m_previewTimer->start();
                        self->syncInputStageState();
                        self->focusActiveWidget();
                    }
                }
                const QString toast = out.value(QStringLiteral("toast")).toString();
                if (!toast.isEmpty()) {
                    self->showToast(toast, QString());
                }
            } else {
                self->showToast(QStringLiteral("Done"), QString());
            }
        }, Qt::QueuedConnection);
    });
}

void LauncherWindow::focusActiveWidget()
{
    if (!m_howtoOpenPid.isEmpty() && m_markdownView) {
        m_markdownView->setFocus();
    } else if (m_nodeView && m_stack && m_stack->currentWidget() == m_nodeView) {
        m_nodeView->focusFirstInput();
    } else if (m_searchBar && !m_searchBar->isVisible()) {
        setFocus();
    } else {
        m_searchBar->grabEntryFocus();
    }
}

void LauncherWindow::ensureActionPalette()
{
    if (m_actionPalette) return;
    m_actionPalette = new ActionPalette(m_theme, this);
    connect(m_actionPalette, &ActionPalette::actionTriggered, this, &LauncherWindow::handleActionPaletteTriggered);
    connect(m_actionPalette, &ActionPalette::closed, this, [this]() { focusActiveWidget(); });
}

void LauncherWindow::ensureFilterMenu()
{
    if (m_filterMenu) return;
    m_filterMenu = new FilterMenu(m_theme, this);
    m_filterMenu->setCore(m_core);
    connect(m_filterMenu, &FilterMenu::optionSelected, this, [this](int idx) {
        m_searchBar->setFilterMenuOpen(false);
        if (!m_stages.isEmpty() && m_stages.last().pluginId == QLatin1String("clipboard")) {
            applyClipboardFilter(idx);
        } else {
            applyPluginFilter(idx);
        }
        focusActiveWidget();
    });
    connect(m_filterMenu, &FilterMenu::closed, this, [this]() {
        m_searchBar->setFilterMenuOpen(false);
        focusActiveWidget();
    });
}

void LauncherWindow::toggleFilterMenu(bool forceOpen)
{
    if (!m_searchBar->isFilterVisible()) return;
    ensureFilterMenu();
    if (m_filterMenu->isOpen()) {
        if (!forceOpen) {
            m_filterMenu->closeMenu();
        }
        return;
    }
    if (m_actionPalette && m_actionPalette->isOpen()) {
        m_actionPalette->closeMenu();
    }

    int activeIdx = 0;
    QVector<KiteFilterOption> options;
    if (!m_stages.isEmpty() && m_stages.last().pluginId == QLatin1String("clipboard")) {
        activeIdx = m_stages.last().clipFilterIdx;
        options = {
            {0, QStringLiteral("All Types"), QStringLiteral("\uf03a")},
            {1, QStringLiteral("Text Only"), QStringLiteral("\uf15c")},
            {2, QStringLiteral("Images Only"), QStringLiteral("\uf03e")},
            {3, QStringLiteral("File Paths"), QStringLiteral("\uf07b")},
            {4, QStringLiteral("Links Only"), QStringLiteral("\uf0c1")},
            {5, QStringLiteral("Colors Only"), QStringLiteral("\uf1fc")},
            {6, QStringLiteral("Pinned Only"), QStringLiteral("\uf08d")},
        };
    } else if (!m_stages.isEmpty() && !m_stages.last().pluginFilters.isEmpty()) {
        activeIdx = m_stages.last().pluginFilterIdx;
        const auto &filters = m_stages.last().pluginFilters;
        for (int i = 0; i < filters.size(); ++i) {
            options.append({i, filters.at(i), QStringLiteral("\uf07b")});
        }
    } else {
        return;
    }
    if (m_searchBar->layout()) {
        m_searchBar->layout()->activate();
    }
    const QSize btnSz = m_searchBar->filterButton()->sizeHint();
    const QPoint topLeft = m_searchBar->filterButton()->mapTo(this, QPoint(0, 0));
    const QRect anchor(topLeft, m_searchBar->filterButton()->size().isEmpty() ? btnSz : m_searchBar->filterButton()->size());
    m_searchBar->setFilterMenuOpen(true);
    m_filterMenu->openMenu(options, activeIdx, anchor);
}

void LauncherWindow::ensureToastPopup()
{
    if (m_toastPopup) return;
    m_toastPopup = new ToastPopup(m_theme, this);
}

void LauncherWindow::ensureConfirmPopup()
{
    if (m_confirmPopup) return;
    m_confirmPopup = new ConfirmPopup(m_theme, this);
    connect(m_confirmPopup, &ConfirmPopup::closed, this, [this]() { focusActiveWidget(); });
}

QString LauncherWindow::takeConfigJson() const
{
    char *raw = kite_core_config_json(m_core);
    const QString s = QString::fromUtf8(raw);
    kite_string_free(raw);
    return s;
}

void LauncherWindow::applyThemeToAll(const KiteTheme &next)
{
    m_theme = next;
    KiteUiUtil::configureIconTheme(next.iconTheme);
    if (!m_dmenuMode && size() != QSize(next.winWidth, next.winHeight)) {
        setFixedSize(next.winWidth, next.winHeight);
    }

    m_searchBar->applyTheme(next);
    m_rootDelegate->setTheme(next);
    if (m_stageDelegate) m_stageDelegate->setTheme(next);
    if (m_detailPanel) m_detailPanel->applyTheme(next);
    if (m_marketplacePanel) m_marketplacePanel->applyTheme(next);
    if (m_markdownView) m_markdownView->applyTheme(next);
    if (m_nodeView) m_nodeView->applyTheme(next);
    m_footerBar->applyTheme(next);
    if (m_actionPalette) m_actionPalette->applyTheme(next);
    if (m_filterMenu) m_filterMenu->applyTheme(next);

    m_rootEmptyLbl->setFont(KiteTheme::pixelFont(next.resFontFamily, 14, QFont::Medium));
    m_rootEmptyLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(next.muted.name()));
    if (m_stageEmptyLbl) {
        m_stageEmptyLbl->setFont(KiteTheme::pixelFont(next.resFontFamily, 14, QFont::Medium));
        m_stageEmptyLbl->setStyleSheet(QStringLiteral("color: %1; background: transparent;").arg(next.muted.name()));
    }
    if (m_toastPopup) {
        m_toastPopup->applyTheme(next);
    }
    if (m_confirmPopup) {
        m_confirmPopup->applyTheme(next);
    }

    KiteSurfaceConfig rootSurf;
    setListViewMode(m_rootView, m_rootDelegate, rootSurf);
    m_rootView->doItemsLayout();
    m_rootView->viewport()->update();
    if (m_stageView && m_stageDelegate) {
        const KiteSurfaceConfig stSurf = !m_stages.isEmpty() ? m_stages.last().surface : rootSurf;
        applyStageSurface(stSurf);
        int stCount = 0;
        for (int i = 0; i < m_stageModel->rowCount(); ++i) {
            if (const auto *it = m_stageModel->itemAt(i); it && !it->isHeader) ++stCount;
        }
        setListViewMode(m_stageView, m_stageDelegate, stSurf, stCount);
        m_stageView->doItemsLayout();
        m_stageView->viewport()->update();
    }
    m_blur.syncBlur(windowHandle(), m_theme.shouldBlur(), rect(), m_theme.winRadius);
    update();
}

QString LauncherWindow::currentInputStageId() const
{
    if (m_dmenuMode) {
        return m_dmenuPassword ? QStringLiteral("dmenu_password") : QStringLiteral("dmenu");
    }
    return m_stages.isEmpty() ? QStringLiteral("root") : m_stages.last().pluginId;
}

QString LauncherWindow::currentSummaryText() const
{
    if (m_dmenuMode) {
        if (m_dmenuPassword) {
            return m_dmenuPrompt.isEmpty() ? QStringLiteral("Enter passphrase") : m_dmenuPrompt;
        }
        return QStringLiteral("%1 options").arg(kite_core_dmenu_count(m_core));
    }
    char *raw = kite_core_apps_summary_json(m_core);
    const auto obj = QJsonDocument::fromJson(QByteArray(raw)).object();
    kite_string_free(raw);
    return QStringLiteral("%1 favorites · %2 applications")
        .arg(obj.value(QStringLiteral("favorites")).toInt(0))
        .arg(obj.value(QStringLiteral("apps")).toInt(0));
}

void LauncherWindow::configureDmenu(
    const QString &prompt, bool indexMode, bool onlyMatch, bool passwordMode, int lines)
{
    m_dmenuMode = true;
    m_dmenuIndexMode = indexMode;
    m_dmenuOnlyMatch = onlyMatch;
    m_dmenuPassword = passwordMode;
    m_dmenuAccepted = false;
    m_dmenuPrompt = prompt.trimmed();

    const QString fallbackPh = passwordMode ? QStringLiteral("Enter passphrase…") : QStringLiteral("Select…");
    m_searchBar->setPlaceholder(m_dmenuPrompt.isEmpty() ? fallbackPh : m_dmenuPrompt);
    m_searchBar->entry()->setEchoMode(passwordMode ? QLineEdit::Password : QLineEdit::Normal);
    m_footerBar->setActionsVisible(!passwordMode);

    const int totalItems = kite_core_dmenu_count(m_core);
    const int fh = m_theme.footerVisible ? m_theme.footerHeight : 0;
    if (totalItems == 0) {
        m_stack->setVisible(false);
        setFixedSize(m_theme.winWidth, m_theme.searchHeight + fh + 4);
    } else {
        m_stack->setVisible(true);
        if (lines > 0) {
            const int visibleRows = std::min(totalItems, std::clamp(lines, 1, 30));
            const int h = m_theme.searchHeight + (visibleRows * m_theme.rowHeight) + 12 + fh;
            setFixedSize(m_theme.winWidth, std::min(m_theme.winHeight, std::max(180, h)));
        }
    }
    refreshRootList(QString());
    syncInputStageState();
    m_searchBar->grabEntryFocus();
}

QListView *LauncherWindow::currentListView() const
{
    return m_stages.isEmpty() ? m_rootView : m_stageView;
}

ResultModel *LauncherWindow::currentModel() const
{
    return m_stages.isEmpty() ? m_rootModel : m_stageModel;
}

std::optional<KiteResultItem> LauncherWindow::currentSelectedItem() const
{
    auto *view = currentListView();
    auto *model = currentModel();
    const auto idx = view->currentIndex();
    if (!idx.isValid()) return std::nullopt;
    if (const auto *it = model->itemAt(idx.row())) {
        return *it;
    }
    return std::nullopt;
}

void LauncherWindow::applyStageSurface(const KiteSurfaceConfig &surface)
{
    if (m_dmenuMode) return;
    if (m_howtoOpenPid.isEmpty()) {
        if (m_searchBar->isVisible() != surface.showSearch) {
            m_searchBar->setVisible(surface.showSearch);
        }
    }
    const bool showFtr = surface.showFooter && m_theme.footerVisible;
    if (m_footerBar->isVisible() != showFtr) {
        m_footerBar->setVisible(showFtr);
    }
    if (!surface.placeholder.isEmpty()) {
        m_searchBar->setPlaceholder(surface.placeholder);
    }
}

void LauncherWindow::setListViewMode(QListView *view, ResultDelegate *del, const KiteSurfaceConfig &surface, int itemCount)
{
    const int fullW = (m_stack && m_stack->width() > 0)
        ? m_stack->width()
        : (width() > 0 ? width() : m_theme.winWidth);
    const int vw = std::max(240, fullW - 16);
    const int fallbackH = std::max(140, height()
        - (m_searchBar && m_searchBar->isVisible() ? m_theme.searchHeight : 0)
        - (m_footerBar && m_footerBar->isVisible() ? m_theme.footerHeight : 0));
    const int vh = (m_stack && m_stack->height() > 0) ? m_stack->height() : fallbackH;
    del->setSurface(surface, m_theme.emojiColumns, vw, vh);

    if (surface.viewMode == ViewMode::List || surface.viewMode == ViewMode::ListDetail) {
        static_cast<KiteListView *>(view)->setViewMargins(8, 4, 8, 4);
        view->setViewMode(QListView::ListMode);
        view->setFlow(QListView::TopToBottom);
        view->setWrapping(false);
        view->setSpacing(0);
    } else if (surface.viewMode == ViewMode::GalleryStrip) {
        const QSize cardSz = del->stripCardSize();
        const int spacing = surface.spacing >= 0 ? surface.spacing : 12;
        const int topPad = std::max(4, (vh - cardSz.height()) / 2 - spacing);
        const int leftPad = (itemCount == 1)
            ? std::max(8, (fullW - cardSz.width()) / 2 - spacing)
            : 8;
        static_cast<KiteListView *>(view)->setViewMargins(leftPad, topPad, 0, 4);
        view->setViewMode(QListView::IconMode);
        view->setFlow(QListView::LeftToRight);
        view->setWrapping(false);
        view->setResizeMode(QListView::Adjust);
        view->setUniformItemSizes(true);
        view->setMovement(QListView::Static);
        view->setSpacing(spacing);
    } else {
        static_cast<KiteListView *>(view)->setViewMargins(8, 4, 8, 4);
        view->setViewMode(QListView::IconMode);
        view->setFlow(QListView::LeftToRight);
        view->setWrapping(true);
        view->setResizeMode(QListView::Adjust);
        view->setUniformItemSizes(true);
        view->setMovement(QListView::Static);
        view->setSpacing(surface.spacing >= 0 ? surface.spacing : 0);
    }
}

void LauncherWindow::presentResults(const QVector<KiteResultItem> &items, ViewMode mode, const QString &emptyHint)
{
    KiteSurfaceConfig surf;
    surf.viewMode = mode;
    presentResults(items, surf, emptyHint);
}

void LauncherWindow::presentResults(const QVector<KiteResultItem> &items, const KiteSurfaceConfig &surface, const QString &emptyHint)
{
    auto *view = currentListView();
    auto *model = currentModel();
    auto *del = m_stages.isEmpty() ? m_rootDelegate : m_stageDelegate;
    auto *emptyLbl = m_stages.isEmpty() ? m_rootEmptyLbl : m_stageEmptyLbl;

    int selectableCount = 0;
    for (const auto &it : items) {
        if (!it.isHeader) ++selectableCount;
    }
    setListViewMode(view, del, surface, selectableCount);
    model->setItems(items);

    const QString resolvedEmpty = !surface.emptyHint.isEmpty() ? surface.emptyHint : emptyHint;
    const bool showEmpty = items.isEmpty() && !resolvedEmpty.isEmpty();
    emptyLbl->setText(resolvedEmpty);
    emptyLbl->setVisible(showEmpty);

    const int first = model->firstSelectableRow();
    if (first >= 0) {
        const auto firstIdx = model->index(first, 0);
        view->setCurrentIndex(firstIdx);
        if (surface.viewMode == ViewMode::GalleryStrip) {
            view->scrollTo(firstIdx, QAbstractItemView::PositionAtCenter);
        }
    } else {
        view->clearSelection();
    }
    updateFooterSelection();
}

void LauncherWindow::refreshRootList(const QString &query)
{
    m_rootQuery = query;
    char *raw = m_dmenuMode
        ? kite_core_dmenu_items_json(m_core, query.toUtf8().constData())
        : kite_core_root_items_json(m_core, query.toUtf8().constData());
    const auto items = KiteResultItem::listFromJson(QByteArray(raw));
    kite_string_free(raw);

    KiteSurfaceConfig rootSurf;
    setListViewMode(m_rootView, m_rootDelegate, rootSurf);
    m_rootModel->setItems(items);
    m_rootEmptyLbl->setText(m_dmenuMode ? QStringLiteral("No matching options") : QStringLiteral("No matching results"));
    m_rootEmptyLbl->setVisible(items.isEmpty());

    const int first = m_rootModel->firstSelectableRow();
    if (first >= 0) {
        m_rootView->setCurrentIndex(m_rootModel->index(first, 0));
    }
    updateFooterSelection();
}

void LauncherWindow::handleSearchTextEdited(const QString &text)
{
    if (m_suppressTextChange) return;

    if (m_exOverlayActive) {
        QString clean = text.trimmed();
        if (clean.startsWith(QLatin1Char(':'))) clean = clean.mid(1).trimmed();
        char *raw = kite_core_ex_commands_json(m_core, clean.toUtf8().constData());
        const auto items = KiteResultItem::listFromJson(QByteArray(raw));
        kite_string_free(raw);
        presentResults(items, ViewMode::List, QStringLiteral("No matching Ex commands"));
        return;
    }

    if (m_stages.isEmpty()) {
        if (!m_dmenuMode) {
            int idx = 0;
            while (idx < text.size() && text.at(idx).isSpace()) {
                ++idx;
            }
            if (idx < text.size()) {
                const QChar firstCh = text.at(idx);
                QString targetMode;
                QString rest;
                if (firstCh == QLatin1Char(';')) targetMode = QStringLiteral("clipboard");
                else if (firstCh == QLatin1Char('"')) targetMode = QStringLiteral("emoji");
                else if (firstCh == QLatin1Char('?')) targetMode = QStringLiteral("web");

                if (!targetMode.isEmpty()) {
                    rest = text.mid(idx + 1);
                    int rIdx = 0;
                    while (rIdx < rest.size() && rest.at(rIdx).isSpace()) {
                        ++rIdx;
                    }
                    rest = rest.mid(rIdx);
                } else if (m_core) {
                    if (char *matchRaw = kite_core_match_plugin_prefix_json(m_core, text.toUtf8().constData())) {
                        const auto matchObj = QJsonDocument::fromJson(QByteArray(matchRaw)).object();
                        kite_string_free(matchRaw);
                        if (matchObj.value(QStringLiteral("ambiguous")).toBool(false)) {
                            const QString pfx = matchObj.value(QStringLiteral("prefix")).toString();
                            const QString pQuery = matchObj.value(QStringLiteral("query")).toString();
                            const auto items = pluginConflictItemsFromArray(
                                matchObj.value(QStringLiteral("candidates")).toArray(),
                                QStringLiteral("Prefix '") + pfx + QLatin1Char('\''),
                                pQuery,
                                QStringLiteral("prefix"));
                            m_debounceTimer->stop();
                            ++m_queryGen;
                            m_searchBar->setLoading(false);
                            m_rootQuery = text;
                            presentResults(items, ViewMode::List, QStringLiteral("Multiple plugins match prefix"));
                            return;
                        }
                        targetMode = matchObj.value(QStringLiteral("plugin_id")).toString();
                        rest = matchObj.value(QStringLiteral("query")).toString();
                    }
                }
                if (!targetMode.isEmpty()) {
                    const bool keepInsert = (m_inputMode == QLatin1String("insert"));
                    m_rootQuery.clear();
                    refreshRootList(QString());
                    pushStage(targetMode, rest, QString());
                    if (keepInsert && m_core && kite_core_is_vim_enabled(m_core)
                        && m_inputMode != QLatin1String("insert")) {
                        handleToggleModeClicked();
                    }
                    return;
                }
            }
        }
        const QByteArray qUtf8 = text.toUtf8();
        if (!m_dmenuMode && kite_core_is_backend_query(m_core, qUtf8.constData())) {
            m_rootQuery = text;
            m_pendingQuery = text;
            m_rootEmptyLbl->setVisible(false);
            const QString trimmed = text.trimmed();
            if (trimmed.startsWith(QLatin1Char('?'))) {
                m_debounceTimer->setInterval(90);
                m_debounceTimer->start();
            } else if (trimmed.startsWith(QLatin1String("plugin:"))) {
                m_debounceTimer->stop();
                runQueryForStage(QString(), text, QString());
            } else {
                const int dbMs = kite_core_inline_debounce_ms(m_core, qUtf8.constData());
                if (dbMs <= 0) {
                    m_debounceTimer->stop();
                    runQueryForStage(QString(), text, QString());
                } else {
                    m_debounceTimer->setInterval(dbMs);
                    m_debounceTimer->start();
                }
            }
        } else {
            refreshRootList(text);
            m_debounceTimer->stop();
            ++m_queryGen;
            m_searchBar->setLoading(false);
        }
        return;
    }

    auto &top = m_stages.last();
    top.query = text;
    if (top.pluginId == QLatin1String("marketplace")) {
        QVector<KiteResultItem> installedItems;
        QVector<KiteResultItem> availItems;
        const QString q = text.trimmed().toLower();
        for (const auto &v : m_marketplaceCache) {
            const auto o = v.toObject();
            const QString id = o.value(QStringLiteral("id")).toString();
            const QString name = o.value(QStringLiteral("name")).toString(id);
            const QString desc = o.value(QStringLiteral("description")).toString();
            const QString source = o.value(QStringLiteral("source_name")).toString();
            const QString ptype = o.value(QStringLiteral("plugin_type")).toString(QStringLiteral("command"));
            const QString ptypeLabel = o.value(QStringLiteral("plugin_type_label")).toString(QStringLiteral("Command"));
            if (!q.isEmpty()
                && !name.toLower().contains(q)
                && !desc.toLower().contains(q)
                && !id.toLower().contains(q)
                && !source.toLower().contains(q)
                && !ptypeLabel.toLower().contains(q)) {
                continue;
            }
            const bool installed = o.value(QStringLiteral("installed")).toBool(false);
            const bool enabled = o.value(QStringLiteral("enabled")).toBool(true);
            const QString upd = o.value(QStringLiteral("update_available")).toString();
            const bool isInlineCap = (ptype == QLatin1String("command+inline"));

            KiteResultItem it;
            it.id = QStringLiteral("mp:") + id;
            it.title = name;
            it.subtitle = desc;
            it.glyph = o.value(QStringLiteral("glyph")).toString(QStringLiteral("\uf1e6"));
            it.actionType = QStringLiteral("mp_plugin");
            it.actionValue = id;
            QString baseStatus = installed
                ? (!enabled ? QStringLiteral("Disabled") : (!upd.isEmpty() ? QStringLiteral("Update") : QStringLiteral("Installed")))
                : QStringLiteral("Available");
            it.typeLabel = isInlineCap ? (baseStatus + QStringLiteral(" · Inline")) : baseStatus;
            if (installed) {
                installedItems.append(std::move(it));
            } else {
                availItems.append(std::move(it));
            }
        }
        QVector<KiteResultItem> filtered;
        auto appendHeader = [&](const QString &id, const QString &title) {
            KiteResultItem hdr;
            hdr.id = id;
            hdr.title = title;
            hdr.actionType = QStringLiteral("header");
            hdr.isHeader = true;
            filtered.append(std::move(hdr));
        };
        if (!installedItems.isEmpty()) {
            appendHeader(QStringLiteral("header:mp_installed"), QStringLiteral("Installed"));
            filtered.append(installedItems);
        }
        if (!availItems.isEmpty()) {
            appendHeader(QStringLiteral("header:mp_available"), QStringLiteral("Available"));
            filtered.append(availItems);
        }
        top.items = filtered;
        presentResults(filtered, ViewMode::List, KiteUiUtil::emptyHintForPlugin(QStringLiteral("marketplace")));
        return;
    }

    if (top.pluginId == QLatin1String("clipboard")) {
        applyClipboardFilter(top.clipFilterIdx);
        return;
    }

    if (top.staticSubStage) {
        const QString qLow = text.trimmed().toLower();
        QVector<KiteResultItem> filtered;
        for (const auto &it : top.clipAllItems) {
            if (qLow.isEmpty() || it.title.toLower().contains(qLow)
                || it.subtitle.toLower().contains(qLow)
                || it.keywords.toLower().contains(qLow)) {
                filtered.append(it);
            }
        }
        top.items = filtered;
        presentResults(filtered, top.surface, KiteUiUtil::emptyHintForPlugin(top.pluginId));
        return;
    }

    m_pendingQuery = text;
    m_debounceTimer->setInterval(90);
    m_debounceTimer->start();
}

void LauncherWindow::runQueryForStage(const QString &pluginId, const QString &query, const QString &filesDir)
{
    const quint64 gen = ++m_queryGen;
    const QString fullQuery = pluginId.isEmpty() ? query : (QStringLiteral("plugin:") + pluginId + QLatin1Char(' ') + query);
    const QByteArray cfgBytes = takeConfigJson().toUtf8();
    const QByteArray qBytes = fullQuery.toUtf8();
    const QByteArray fBytes = filesDir.toUtf8();
    const QString expectedPid = pluginId;

    m_searchBar->setLoading(true);
    QPointer<LauncherWindow> self(this);
    QThreadPool::globalInstance()->start([self, gen, cfgBytes, qBytes, fBytes, expectedPid, query]() {
        char *raw = kite_query_backend_json(cfgBytes.constData(), qBytes.constData(), fBytes.constData());
        const QByteArray respBytes(raw);
        kite_string_free(raw);

        QMetaObject::invokeMethod(self, [self, gen, respBytes, expectedPid, query]() {
            if (!self || self->m_queryGen != gen) return;
            self->m_searchBar->setLoading(false);

            const auto obj = QJsonDocument::fromJson(respBytes).object();
            const bool ok = obj.value(QStringLiteral("ok")).toBool(false);
            if (!ok) {
                if (self->m_exOverlayActive) return;
                const QString err = obj.value(QStringLiteral("error")).toString();
                if (expectedPid.isEmpty()) {
                    if (self->m_stages.isEmpty() && self->m_rootQuery == query) {
                        self->refreshRootList(query);
                    }
                    return;
                }
                KiteSurfaceConfig errSurf;
                if (!self->m_stages.isEmpty() && self->m_stages.last().pluginId == expectedPid) {
                    errSurf = self->m_stages.last().surface;
                }
                self->presentResults({}, errSurf, err);
                return;
            }
            const auto backendItems = KiteResultItem::listFromJson(
                QJsonDocument(obj.value(QStringLiteral("items")).toArray()).toJson(QJsonDocument::Compact));

            if (expectedPid.isEmpty()) {
                if (!self->m_stages.isEmpty() || self->m_rootQuery != query) return;
                char *rootRaw = kite_core_root_items_json(self->m_core, query.toUtf8().constData());
                auto merged = backendItems;
                merged.append(KiteResultItem::listFromJson(QByteArray(rootRaw)));
                kite_string_free(rootRaw);
                if (self->m_exOverlayActive) {
                    self->m_preExItems = merged;
                    return;
                }
                self->presentResults(merged, ViewMode::List, QStringLiteral("No matching results"));
                return;
            }

            if (self->m_exOverlayActive || self->m_stages.isEmpty() || self->m_stages.last().pluginId != expectedPid || self->m_stages.last().staticSubStage) return;
            auto &top = self->m_stages.last();
            top.pluginActions = KitePluginMenuAction::listFromJsonArray(obj.value(QStringLiteral("actions")).toArray());
            QStringList filters;
            for (const auto &fv : obj.value(QStringLiteral("filters")).toArray()) {
                filters.append(fv.toString());
            }
            top.pluginFilters = filters;
            if (top.pluginFilterIdx >= top.pluginFilters.size()) {
                top.pluginFilterIdx = 0;
            }
            const auto catVal = obj.value(QStringLiteral("catalog"));
            if (catVal.isObject()) {
                top.surface = KiteSurfaceConfig::fromJson(catVal.toObject());
            }
            const auto nodesArr = obj.value(QStringLiteral("nodes")).toArray();
            top.nodes = nodesArr;
            if (expectedPid == QLatin1String("clipboard")) {
                top.clipAllItems = backendItems;
                self->applyClipboardFilter(top.clipFilterIdx);
            } else if (!nodesArr.isEmpty() && backendItems.isEmpty()) {
                self->applyStageSurface(top.surface);
                self->showNodeStage(nodesArr, !top.surface.placeholder.isEmpty() ? top.surface.placeholder : top.placeholder);
            } else {
                const bool showDetail = (top.surface.viewMode == ViewMode::ListDetail);
                self->m_detailPanel->setVisible(showDetail);
                self->applyStageSurface(top.surface);
                self->m_searchBar->setFilterVisible(!top.pluginFilters.isEmpty(), top.pluginFilterIdx);
                if (!top.pluginFilters.isEmpty()) {
                    self->m_searchBar->setFilterLabel(top.pluginFilters.at(std::clamp(top.pluginFilterIdx, 0, int(top.pluginFilters.size()) - 1)));
                }
                top.items = backendItems;
                self->presentResults(backendItems, top.surface, KiteUiUtil::emptyHintForPlugin(expectedPid));
                if (showDetail) {
                    self->m_previewTimer->start();
                }
                self->syncInputStageState();
                self->focusActiveWidget();
            }
        }, Qt::QueuedConnection);
    });
}

void LauncherWindow::applyClipboardFilter(int idx)
{
    if (m_stages.isEmpty() || m_stages.last().pluginId != QLatin1String("clipboard")) return;
    auto &top = m_stages.last();
    top.clipFilterIdx = std::clamp(idx, 0, 6);
    m_searchBar->setFilterVisible(true, top.clipFilterIdx);

    static const char *typeNames[] = {"", "Text", "Image", "File Path", "Link", "Color"};
    const bool pinnedOnly = (top.clipFilterIdx == 6);
    const QString wantedType = (top.clipFilterIdx >= 1 && top.clipFilterIdx <= 5)
        ? QString::fromLatin1(typeNames[top.clipFilterIdx])
        : QString();
    const QString qLow = m_searchBar->text().trimmed().toLower();

    QVector<KiteResultItem> pinnedItems;
    QVector<KiteResultItem> suggestionItems;
    for (const auto &it : top.clipAllItems) {
        if (pinnedOnly) {
            if (!it.isFavorite) continue;
        } else if (!wantedType.isEmpty()) {
            const bool matchesType = (it.subtitle == wantedType)
                || it.subtitle.endsWith(QStringLiteral(" · ") + wantedType);
            if (!matchesType) continue;
        }
        if (!qLow.isEmpty() && !it.title.toLower().contains(qLow) && !it.keywords.toLower().contains(qLow)) continue;
        if (it.isFavorite) {
            pinnedItems.append(it);
        } else {
            suggestionItems.append(it);
        }
    }

    QVector<KiteResultItem> filtered;
    auto appendHeader = [&](const QString &id, const QString &title) {
        KiteResultItem hdr;
        hdr.id = id;
        hdr.title = title;
        hdr.actionType = QStringLiteral("header");
        hdr.isHeader = true;
        filtered.append(std::move(hdr));
    };
    if (!pinnedItems.isEmpty()) {
        appendHeader(QStringLiteral("header:clip_pinned"), QStringLiteral("Pinned"));
        filtered.append(pinnedItems);
    }
    if (!suggestionItems.isEmpty()) {
        appendHeader(QStringLiteral("header:clip_suggestions"), QStringLiteral("Suggestions"));
        filtered.append(suggestionItems);
    }

    top.items = filtered;
    presentResults(filtered, ViewMode::List, KiteUiUtil::emptyHintForPlugin(QStringLiteral("clipboard")));
    if (filtered.isEmpty()) {
        m_detailPanel->clear();
    } else {
        m_previewTimer->start();
    }
}

void LauncherWindow::triggerClipboardAction(const QString &actionId)
{
    if (m_stages.isEmpty() || m_stages.last().pluginId != QLatin1String("clipboard")) {
        return;
    }
    if (actionId == QLatin1String("clip_pin")) {
        if (const auto sel = currentSelectedItem()) {
            if (sel->actionType != QLatin1String("clip")) return;
            const int res = kite_clip_toggle_pin(sel->actionValue.toUtf8().constData());
            if (res >= 0) {
                runQueryForStage(QStringLiteral("clipboard"), m_searchBar->text(), QString());
                showToast(res == 1 ? QStringLiteral("Pinned Entry") : QStringLiteral("Unpinned Entry"), sel->title);
            }
        }
    } else if (actionId == QLatin1String("clip_delete")) {
        if (const auto sel = currentSelectedItem()) {
            if (sel->actionType != QLatin1String("clip")) return;
            if (kite_clip_delete(sel->actionValue.toUtf8().constData())) {
                runQueryForStage(QStringLiteral("clipboard"), m_searchBar->text(), QString());
                showToast(QStringLiteral("Deleted Entry"), sel->title);
            }
        }
    } else if (actionId == QLatin1String("clip_clear_unpinned") || actionId == QLatin1String("clip_clear_all")) {
        const bool all = (actionId == QLatin1String("clip_clear_all"));
        const int n = kite_clip_clear(all);
        if (n >= 0) {
            runQueryForStage(QStringLiteral("clipboard"), m_searchBar->text(), QString());
            showToast(all ? QStringLiteral("Cleared Clipboard History") : QStringLiteral("Cleared Unpinned History"),
                      QStringLiteral("%1 removed").arg(n));
        }
    }
}

void LauncherWindow::applyPluginFilter(int idx)
{
    if (m_stages.isEmpty()) return;
    auto &top = m_stages.last();
    if (idx < 0 || idx >= top.pluginFilters.size()) return;
    top.pluginFilterIdx = idx;
    m_searchBar->setFilterVisible(true, idx);

    const QString pid = top.pluginId;
    const QString label = top.pluginFilters.at(idx);
    const QString subq = m_searchBar->text();
    const QByteArray cfgBytes = takeConfigJson().toUtf8();
    const QByteArray wrapped = QJsonDocument(QJsonArray{label}).toJson(QJsonDocument::Compact);
    const QByteArray valJson = wrapped.mid(1, wrapped.size() - 2);

    m_searchBar->setLoading(true);
    QPointer<LauncherWindow> self(this);
    QThreadPool::globalInstance()->start([self, cfgBytes, pid, subq, valJson]() {
        char *raw = kite_run_plugin_event_json(
            cfgBytes.constData(),
            pid.toUtf8().constData(),
            subq.toUtf8().constData(),
            "catalog",
            valJson.constData());
        const QByteArray bytes(raw);
        kite_string_free(raw);
        QMetaObject::invokeMethod(self, [self, bytes, pid]() {
            if (!self) return;
            self->m_searchBar->setLoading(false);
            const auto root = QJsonDocument::fromJson(bytes).object();
            if (!root.value(QStringLiteral("ok")).toBool(false)) {
                self->showToast(QStringLiteral("Filter Error"), root.value(QStringLiteral("error")).toString(), true);
                return;
            }
            const auto out = root.value(QStringLiteral("outcome")).toObject();
            if (out.value(QStringLiteral("kind")).toString() == QLatin1String("view")) {
                const QString err = out.value(QStringLiteral("error")).toString();
                if (!err.isEmpty()) {
                    self->showToast(QStringLiteral("Plugin Error"), err, true);
                    return;
                }
                const auto items = KiteResultItem::listFromJson(
                    QJsonDocument(out.value(QStringLiteral("results")).toArray()).toJson(QJsonDocument::Compact));
                KiteSurfaceConfig surf;
                if (out.value(QStringLiteral("catalog")).isObject()) {
                    surf = KiteSurfaceConfig::fromJson(out.value(QStringLiteral("catalog")).toObject());
                } else if (!self->m_stages.isEmpty() && self->m_stages.last().pluginId == pid) {
                    surf = self->m_stages.last().surface;
                }
                if (!self->m_stages.isEmpty() && self->m_stages.last().pluginId == pid) {
                    self->m_stages.last().items = items;
                    self->m_stages.last().surface = surf;
                }
                self->applyStageSurface(surf);
                self->presentResults(items, surf, KiteUiUtil::emptyHintForPlugin(pid));
                self->syncInputStageState();
                self->focusActiveWidget();
            }
        }, Qt::QueuedConnection);
    });
}

void LauncherWindow::scheduleClipboardPreview()
{
    if (m_stages.isEmpty()) return;
    const auto &top = m_stages.last();
    if (top.pluginId != QLatin1String("clipboard") && top.surface.viewMode != ViewMode::ListDetail) return;

    const auto sel = currentSelectedItem();
    if (top.surface.viewMode == ViewMode::ListDetail && top.pluginId != QLatin1String("clipboard")) {
        if (!sel.has_value()) {
            m_detailPanel->clear();
        } else if (!sel->preview.isEmpty()) {
            m_detailPanel->showNode(sel->preview);
        } else if (!sel->subtitle.isEmpty()) {
            m_detailPanel->showMessage(sel->title + QStringLiteral("\n\n") + sel->subtitle);
        } else {
            m_detailPanel->clear();
        }
        return;
    }

    if (!sel.has_value() || sel->actionType != QLatin1String("clip")) {
        m_detailPanel->clear();
        return;
    }

    const quint64 gen = ++m_previewGen;
    const QByteArray clipId = sel->actionValue.toUtf8();
    QPointer<LauncherWindow> self(this);
    QThreadPool::globalInstance()->start([self, gen, clipId]() {
        char *metaRaw = nullptr;
        uint8_t *imgPtr = nullptr;
        size_t imgLen = 0, imgCap = 0;
        const bool ok = kite_clip_preview(clipId.constData(), &metaRaw, &imgPtr, &imgLen, &imgCap);
        const QByteArray metaBytes = metaRaw ? QByteArray(metaRaw) : QByteArray();
        QByteArray imgBytes;
        if (imgPtr && imgLen > 0) {
            imgBytes = QByteArray(reinterpret_cast<const char *>(imgPtr), int(imgLen));
        }
        kite_string_free(metaRaw);
        kite_bytes_free(imgPtr, imgLen, imgCap);

        QMetaObject::invokeMethod(self, [self, gen, ok, metaBytes, imgBytes]() {
            if (!self || self->m_previewGen != gen) return;
            const auto obj = QJsonDocument::fromJson(metaBytes).object();
            if (!ok) {
                self->m_detailPanel->showMessage(obj.value(QStringLiteral("error")).toString(QStringLiteral("Preview unavailable")));
                return;
            }
            self->m_detailPanel->showPreview(
                obj.value(QStringLiteral("content_type")).toString(),
                obj.value(QStringLiteral("preview_text")).toString(),
                imgBytes,
                obj.value(QStringLiteral("dimensions")).toString(),
                obj.value(QStringLiteral("size")).toInteger(0));
        }, Qt::QueuedConnection);
    });
}

void LauncherWindow::pushStage(const QString &pluginId, const QString &initialQuery, const QString &filesDir)
{
    m_exOverlayActive = false;
    m_preExItems.clear();
    if (!m_howtoOpenPid.isEmpty()) {
        m_howtoOpenPid.clear();
        m_searchBar->setVisible(true);
    }
    if (m_filterMenu && m_filterMenu->isOpen()) {
        m_filterMenu->closeMenu();
    }

    if (pluginId.startsWith(QLatin1String("mp_detail:"))) {
        ensureMarketplacePanel();
        const QString targetId = pluginId.mid(10);
        KiteStage st;
        st.pluginId = pluginId;
        st.placeholder = KiteUiUtil::placeholderForPlugin(pluginId);
        m_stages.append(st);

        m_searchBar->setBackMode(true, true);
        m_searchBar->setEditable(false);
        m_searchBar->setFilterVisible(false);
        m_suppressTextChange = true;
        m_searchBar->setText(QString());
        m_suppressTextChange = false;
        m_searchBar->setPlaceholder(st.placeholder);

        QJsonObject found;
        for (const auto &v : m_marketplaceCache) {
            const auto o = v.toObject();
            if (o.value(QStringLiteral("id")).toString() == targetId) {
                found = o;
                break;
            }
        }
        if (!found.isEmpty()) {
            m_marketplacePanel->showPluginJson(found);
        } else {
            m_marketplacePanel->showMessage(QStringLiteral("Plugin not found"));
        }
        m_stack->setCurrentWidget(m_marketplacePanel);
        syncInputStageState();
        updateFooterSelection();
        m_searchBar->grabEntryFocus();
        return;
    }

    KiteStage st;
    st.pluginId = pluginId;
    st.placeholder = KiteUiUtil::placeholderForPlugin(pluginId);
    st.query = initialQuery;
    st.filesDir = filesDir.isEmpty() ? QDir::homePath() : filesDir;
    m_stages.append(st);

    ensureStagePage();
    applyStageSurface(st.surface);
    m_searchBar->setBackMode(true, false);
    m_searchBar->setEditable(true);
    m_searchBar->setFilterVisible(pluginId == QLatin1String("clipboard"), 0);
    m_suppressTextChange = true;
    m_searchBar->setText(initialQuery);
    m_suppressTextChange = false;
    m_searchBar->setPlaceholder(st.placeholder);

    const bool isClip = (pluginId == QLatin1String("clipboard"));
    m_detailPanel->setVisible(isClip);
    if (isClip) m_detailPanel->clear();
    m_stack->setCurrentWidget(m_stagePage);
    syncInputStageState();

    if (pluginId == QLatin1String("marketplace")) {
        reloadMarketplace();
    } else {
        presentResults({}, st.surface, QString());
        runQueryForStage(pluginId, initialQuery, st.filesDir);
    }
    focusActiveWidget();
}

void LauncherWindow::popStage()
{
    m_exOverlayActive = false;
    m_preExItems.clear();
    if (m_filterMenu && m_filterMenu->isOpen()) {
        m_filterMenu->closeMenu();
    }
    if (!m_howtoOpenPid.isEmpty()) {
        toggleHowto();
        return;
    }
    if (m_stages.isEmpty()) return;
    m_stages.removeLast();
    ++m_queryGen;
    m_debounceTimer->stop();
    m_searchBar->setLoading(false);

    if (m_stages.isEmpty()) {
        applyStageSurface(KiteSurfaceConfig{});
        m_searchBar->setBackMode(false, false);
        m_searchBar->setEditable(true);
        m_searchBar->setFilterVisible(false);
        m_suppressTextChange = true;
        m_searchBar->setText(m_rootQuery);
        m_suppressTextChange = false;
        m_searchBar->setPlaceholder(m_theme.searchPlaceholder);
        m_stack->setCurrentWidget(m_rootPage);
        refreshRootList(m_rootQuery);
        syncInputStageState();
        focusActiveWidget();
        return;
    }

    const auto &top = m_stages.last();
    const bool isDetail = top.pluginId.startsWith(QLatin1String("mp_detail:"));
    applyStageSurface(top.surface);
    m_searchBar->setBackMode(true, isDetail);
    m_searchBar->setEditable(!isDetail);
    if (top.pluginId == QLatin1String("clipboard")) {
        m_searchBar->setFilterVisible(true, top.clipFilterIdx);
    } else {
        m_searchBar->setFilterVisible(!top.pluginFilters.isEmpty(), top.pluginFilterIdx);
        if (!top.pluginFilters.isEmpty()) {
            m_searchBar->setFilterLabel(top.pluginFilters.at(std::clamp(top.pluginFilterIdx, 0, int(top.pluginFilters.size()) - 1)));
        }
    }
    m_suppressTextChange = true;
    m_searchBar->setText(isDetail ? QString() : top.query);
    m_suppressTextChange = false;
    m_searchBar->setPlaceholder(!top.surface.placeholder.isEmpty() ? top.surface.placeholder : top.placeholder);

    if (isDetail) {
        m_stack->setCurrentWidget(m_marketplacePanel);
    } else if (!top.nodes.isEmpty() && top.items.isEmpty()) {
        showNodeStage(top.nodes, !top.surface.placeholder.isEmpty() ? top.surface.placeholder : top.placeholder);
    } else {
        const bool showDetail = (top.pluginId == QLatin1String("clipboard") || top.surface.viewMode == ViewMode::ListDetail);
        m_detailPanel->setVisible(showDetail);
        m_stack->setCurrentWidget(m_stagePage);
        presentResults(top.items, top.surface, KiteUiUtil::emptyHintForPlugin(top.pluginId));
        if (showDetail) m_previewTimer->start();
    }
    syncInputStageState();
    updateFooterSelection();
    focusActiveWidget();
}

void LauncherWindow::reloadMarketplace(const QString &reopenDetailId)
{
    m_searchBar->setLoading(true);
    QPointer<LauncherWindow> self(this);
    QThreadPool::globalInstance()->start([self, reopenDetailId]() {
        char *raw = kite_marketplace_list_json();
        const QByteArray bytes(raw);
        kite_string_free(raw);
        QMetaObject::invokeMethod(self, [self, bytes, reopenDetailId]() {
            if (!self) return;
            self->m_searchBar->setLoading(false);
            self->m_marketplaceCache = QJsonDocument::fromJson(bytes).array();

            const QString wantedId = !reopenDetailId.isEmpty()
                ? reopenDetailId
                : ((!self->m_stages.isEmpty() && self->m_stages.last().pluginId.startsWith(QLatin1String("mp_detail:")))
                       ? self->m_stages.last().pluginId.mid(10)
                       : QString());

            if (!wantedId.isEmpty() && !self->m_stages.isEmpty()
                && self->m_stages.last().pluginId == (QStringLiteral("mp_detail:") + wantedId)) {
                for (const auto &v : self->m_marketplaceCache) {
                    const auto o = v.toObject();
                    if (o.value(QStringLiteral("id")).toString() == wantedId) {
                        self->m_marketplacePanel->showPluginJson(o);
                        self->updateFooterSelection();
                        break;
                    }
                }
            } else if (!self->m_stages.isEmpty() && self->m_stages.last().pluginId == QLatin1String("marketplace")) {
                self->handleSearchTextEdited(self->m_searchBar->text());
            }
        }, Qt::QueuedConnection);
    });
}

void LauncherWindow::refreshMarketplaceRefresh()
{
    m_searchBar->setLoading(true);
    QPointer<LauncherWindow> self(this);
    QThreadPool::globalInstance()->start([self]() {
        char *raw = kite_marketplace_refresh_sources_json();
        const QByteArray bytes = raw ? QByteArray(raw) : QByteArray();
        kite_string_free(raw);
        QMetaObject::invokeMethod(self, [self, bytes]() {
            if (!self) return;
            const auto obj = QJsonDocument::fromJson(bytes).object();
            if (!obj.value(QStringLiteral("ok")).toBool(false)) {
                self->showToast(
                    QStringLiteral("Refresh Failed"),
                    obj.value(QStringLiteral("error")).toString(QStringLiteral("Unable to refresh catalog sources")),
                    true);
            }
            self->reloadMarketplace();
        }, Qt::QueuedConnection);
    });
}

void LauncherWindow::activateItem(const KiteResultItem &item)
{
    const QString &at = item.actionType;
    if (at == QLatin1String("header") || at == QLatin1String("noop")) return;
    if (at == QLatin1String("ex_noop")) {
        if (item.actionValue == QLatin1String("reg")) {
            m_searchBar->setText(QStringLiteral(":reg"));
            QKeyEvent retEv(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier);
            handleSearchKey(&retEv);
        }
        return;
    }

    if (at == QLatin1String("dmenu") || m_dmenuMode) {
        const QString out = m_dmenuIndexMode ? item.actionValue : item.title;
        const QByteArray utf8 = out.toUtf8();
        std::fwrite(utf8.constData(), 1, size_t(utf8.size()), stdout);
        std::fputc('\n', stdout);
        std::fflush(stdout);
        m_dmenuAccepted = true;
        close();
        return;
    }

    if (at == QLatin1String("app")) {
        char *err = kite_core_record_and_launch_app(
            m_core, item.id.toUtf8().constData(), item.actionValue.toUtf8().constData());
        if (err) {
            showToast(QStringLiteral("Launch Failed"), QString::fromUtf8(err), true);
            kite_string_free(err);
            return;
        }
        close();
        return;
    }

    if (at == QLatin1String("marketplace")) {
        pushStage(QStringLiteral("marketplace"), QString(), QString());
        return;
    }

    if (at == QLatin1String("mp_plugin")) {
        pushStage(QStringLiteral("mp_detail:") + item.actionValue, QString(), QString());
        return;
    }

    if (at == QLatin1String("plugin") || at == QLatin1String("mode")) {
        if (item.actionValue == QLatin1String("marketplace")) {
            pushStage(QStringLiteral("marketplace"), QString(), QString());
        } else {
            pushStage(item.actionValue, QString(), QString());
        }
        return;
    }

    if (at == QLatin1String("plugin_prefix_choose")) {
        const bool keepInsert = (m_inputMode == QLatin1String("insert"));
        if (m_exOverlayActive) {
            m_exOverlayActive = false;
            m_preExItems.clear();
        }
        m_rootQuery.clear();
        refreshRootList(QString());
        pushStage(item.actionValue, item.expression, QString());
        if (keepInsert && m_core && kite_core_is_vim_enabled(m_core)
            && m_inputMode != QLatin1String("insert")) {
            handleToggleModeClicked();
        }
        return;
    }

    if (at == QLatin1String("settings")) {
        kite_open_config_in_editor();
        close();
        return;
    }

    if (at == QLatin1String("directory") || at == QLatin1String("dir")) {
        if (!m_stages.isEmpty() && m_stages.last().pluginId == QLatin1String("files")) {
            auto &top = m_stages.last();
            top.filesDir = item.actionValue;
            m_suppressTextChange = true;
            m_searchBar->setText(QString());
            m_suppressTextChange = false;
            top.query.clear();
            runQueryForStage(QStringLiteral("files"), QString(), top.filesDir);
        } else {
            pushStage(QStringLiteral("files"), QString(), item.actionValue);
        }
        return;
    }

    if (at == QLatin1String("insert")) {
        m_searchBar->setEditable(true);
        m_searchBar->setText(item.actionValue);
        m_searchBar->grabEntryFocus();
        return;
    }

    if (at == QLatin1String("ex_insert_register")) {
        if (m_exOverlayActive) {
            m_exOverlayActive = false;
            m_preExItems.clear();
        }
        const QString cur = m_searchBar->text();
        const int utf16Pos = std::clamp(m_searchBar->entry()->cursorPosition(), 0, int(cur.size()));
        const QString next = cur.left(utf16Pos) + item.actionValue + cur.mid(utf16Pos);
        const bool prevSuppress = m_suppressTextChange;
        m_suppressTextChange = true;
        m_searchBar->setText(next);
        m_searchBar->entry()->setCursorPosition(utf16Pos + item.actionValue.size());
        m_suppressTextChange = prevSuppress;
        handleSearchTextEdited(next);
        m_searchBar->grabEntryFocus();
        return;
    }

    if (at == QLatin1String("query")) {
        if (!m_stages.isEmpty()) {
            const auto &top = m_stages.last();
            pushStage(top.pluginId, item.actionValue, top.filesDir);
        }
        return;
    }

    if (at == QLatin1String("web")) {
        const QString encoded = QString::fromUtf8(QUrl::toPercentEncoding(item.actionValue));
        const QString url = QStringLiteral("https://www.google.com/search?q=") + encoded;
        QProcess::startDetached(QStringLiteral("xdg-open"), {url});
        close();
        return;
    }

    if (at == QLatin1String("open")) {
        QProcess::startDetached(QStringLiteral("xdg-open"), {item.actionValue});
        close();
        return;
    }

    if (at == QLatin1String("back")) {
        popStage();
        return;
    }

    if (at == QLatin1String("exec")) {
        if (!item.actionValue.isEmpty()) {
            QStringList argv;
            QJsonParseError perr;
            const auto doc = QJsonDocument::fromJson(item.actionValue.toUtf8(), &perr);
            if (perr.error == QJsonParseError::NoError && doc.isArray()) {
                for (const auto &v : doc.array()) {
                    if (v.isString()) {
                        argv.append(v.toString());
                    }
                }
            } else {
                argv = QProcess::splitCommand(item.actionValue);
            }
            if (!argv.isEmpty()) {
                QProcess::startDetached(argv.first(), argv.mid(1));
            }
        }
        close();
        return;
    }

    if (at == QLatin1String("copy")) {
        kite_clipboard_copy_text(item.actionValue.toUtf8().constData());
        close();
        return;
    }

    if (at == QLatin1String("clip") || at == QLatin1String("focus")) {
        const QByteArray kindBytes = at.toUtf8();
        const QByteArray valBytes = item.actionValue.toUtf8();
        m_searchBar->setLoading(true);
        QPointer<LauncherWindow> self(this);
        QThreadPool::globalInstance()->start([self, kindBytes, valBytes, at]() {
            char *err = kite_run_core_action(kindBytes.constData(), valBytes.constData());
            const QString errStr = err ? QString::fromUtf8(err) : QString();
            kite_string_free(err);
            QMetaObject::invokeMethod(self, [self, errStr, at]() {
                if (!self) return;
                self->m_searchBar->setLoading(false);
                if (!errStr.isEmpty()) {
                    self->showToast(at == QLatin1String("clip") ? QStringLiteral("Clipboard Error") : QStringLiteral("Focus Error"), errStr, true);
                    return;
                }
                self->close();
            }, Qt::QueuedConnection);
        });
        return;
    }

    if (at == QLatin1String("plugin_action") || at == QLatin1String("activate") || at == QLatin1String("event")) {
        const QString curPid = m_stages.isEmpty() ? QString() : m_stages.last().pluginId;
        QString pid = curPid;
        if (item.id.startsWith(QLatin1String("plugin:"))) {
            const QString rest = item.id.mid(7);
            const int colon = rest.indexOf(QLatin1Char(':'));
            if (colon > 0) pid = rest.left(colon);
        }
        if (pid.isEmpty()) return;

        QString resId;
        QByteArray valJson;
        QJsonParseError perr;
        const auto parsedDoc = QJsonDocument::fromJson(item.actionValue.toUtf8(), &perr);
        if (perr.error == QJsonParseError::NoError && parsedDoc.isObject()) {
            const auto obj = parsedDoc.object();
            if (obj.contains(QStringLiteral("result_id"))) {
                resId = obj.value(QStringLiteral("result_id")).toString();
                const auto v = obj.value(QStringLiteral("value"));
                if (v.isObject() || v.isArray()) {
                    valJson = QJsonDocument(v.isObject() ? QJsonDocument(v.toObject()) : QJsonDocument(v.toArray())).toJson(QJsonDocument::Compact);
                } else {
                    const QByteArray wrapped = QJsonDocument(QJsonArray{v}).toJson(QJsonDocument::Compact);
                    valJson = wrapped.mid(1, wrapped.size() - 2);
                }
            }
        }
        if (resId.isEmpty()) {
            const QString prefix = QStringLiteral("plugin:") + pid + QLatin1Char(':');
            resId = item.id.startsWith(prefix) ? item.id.mid(prefix.size()) : item.id;
            if (perr.error == QJsonParseError::NoError) {
                valJson = item.actionValue.toUtf8();
            } else {
                const QByteArray wrapped = QJsonDocument(QJsonArray{item.actionValue}).toJson(QJsonDocument::Compact);
                valJson = wrapped.mid(1, wrapped.size() - 2);
            }
        }

        const QString subq = m_searchBar->text();
        const QByteArray cfgBytes = takeConfigJson().toUtf8();
        const bool closeOnApply = ((pid == QLatin1String("wallpapers") || pid == QLatin1String("hyprland-wallpapers"))
                                   && resId != QLatin1String("refresh")
                                   && resId != QLatin1String("toggle_layout")
                                   && resId != QLatin1String("catalog"));
        const bool shouldPush = item.push;
        const QString subStageTitle = item.title;

        m_searchBar->setLoading(true);
        QPointer<LauncherWindow> self(this);
        QThreadPool::globalInstance()->start([self, cfgBytes, pid, subq, resId, valJson, closeOnApply, shouldPush, subStageTitle]() {
            char *raw = kite_run_plugin_event_json(
                cfgBytes.constData(),
                pid.toUtf8().constData(),
                subq.toUtf8().constData(),
                resId.toUtf8().constData(),
                valJson.constData());
            const QByteArray bytes(raw);
            kite_string_free(raw);
            QMetaObject::invokeMethod(self, [self, bytes, pid, resId, closeOnApply, shouldPush, subStageTitle]() {
                if (!self) return;
                self->m_searchBar->setLoading(false);
                const auto root = QJsonDocument::fromJson(bytes).object();
                if (!root.value(QStringLiteral("ok")).toBool(false)) {
                    self->showToast(QStringLiteral("Plugin Error"), root.value(QStringLiteral("error")).toString(), true);
                    return;
                }
                const auto out = root.value(QStringLiteral("outcome")).toObject();
                const QString kind = out.value(QStringLiteral("kind")).toString();
                if (kind == QLatin1String("toast")) {
                    const bool isErr = out.value(QStringLiteral("is_error")).toBool(false);
                    if (closeOnApply && !isErr) {
                        self->close();
                    } else {
                        self->showToast(out.value(QStringLiteral("title")).toString(),
                                        out.value(QStringLiteral("body")).toString(),
                                        isErr);
                    }
                } else if (kind == QLatin1String("view")) {
                    const QString err = out.value(QStringLiteral("error")).toString();
                    if (!err.isEmpty()) {
                        self->showToast(QStringLiteral("Plugin Error"), err, true);
                        return;
                    }
                    if (closeOnApply) {
                        self->close();
                        return;
                    }
                    const auto items = KiteResultItem::listFromJson(
                        QJsonDocument(out.value(QStringLiteral("results")).toArray()).toJson(QJsonDocument::Compact));
                    const auto nodes = out.value(QStringLiteral("nodes")).toArray();
                    const auto actions = KitePluginMenuAction::listFromJsonArray(out.value(QStringLiteral("actions")).toArray());
                    QStringList filters;
                    for (const auto &fv : out.value(QStringLiteral("filters")).toArray()) {
                        filters.append(fv.toString());
                    }
                    KiteSurfaceConfig surf;
                    if (out.value(QStringLiteral("catalog")).isObject()) {
                        surf = KiteSurfaceConfig::fromJson(out.value(QStringLiteral("catalog")).toObject());
                    } else if (!shouldPush && !self->m_stages.isEmpty() && self->m_stages.last().pluginId == pid) {
                        surf = self->m_stages.last().surface;
                    }
                    const bool isNodesOnly = !nodes.isEmpty() && items.isEmpty();
                    if (shouldPush) {
                        KiteStage sub;
                        sub.pluginId = pid;
                        sub.placeholder = subStageTitle.isEmpty() ? KiteUiUtil::placeholderForPlugin(pid) : subStageTitle;
                        sub.surface = surf;
                        sub.items = items;
                        sub.nodes = nodes;
                        sub.clipAllItems = items;
                        sub.pluginActions = actions;
                        sub.pluginFilters = filters;
                        sub.staticSubStage = !isNodesOnly;
                        self->m_stages.append(sub);
                        self->ensureStagePage();
                        self->applyStageSurface(sub.surface);
                        if (isNodesOnly) {
                            self->showNodeStage(nodes, !surf.placeholder.isEmpty() ? surf.placeholder : sub.placeholder);
                        } else {
                            const bool showDetail = (pid == QLatin1String("clipboard") || surf.viewMode == ViewMode::ListDetail);
                            self->m_detailPanel->setVisible(showDetail);
                            self->m_searchBar->setBackMode(true, false);
                            self->m_searchBar->setEditable(true);
                            self->m_searchBar->setFilterVisible(!filters.isEmpty(), 0);
                            self->m_suppressTextChange = true;
                            self->m_searchBar->setText(QString());
                            self->m_suppressTextChange = false;
                            self->m_searchBar->setPlaceholder(sub.placeholder);
                            self->m_stack->setCurrentWidget(self->m_stagePage);
                            self->presentResults(items, surf, out.value(QStringLiteral("error")).toString());
                            if (showDetail) self->m_previewTimer->start();
                        }
                    } else if (!self->m_stages.isEmpty() && self->m_stages.last().pluginId == pid) {
                        auto &cur = self->m_stages.last();
                        cur.items = items;
                        cur.nodes = nodes;
                        if (cur.staticSubStage) {
                            cur.clipAllItems = items;
                        }
                        cur.surface = surf;
                        cur.pluginActions = actions;
                        cur.pluginFilters = filters;
                        if (cur.pluginFilterIdx >= filters.size()) {
                            cur.pluginFilterIdx = 0;
                        }
                        self->applyStageSurface(cur.surface);
                        if (isNodesOnly) {
                            self->showNodeStage(nodes, !surf.placeholder.isEmpty() ? surf.placeholder : cur.placeholder);
                        } else {
                            const bool showDetail = (pid == QLatin1String("clipboard") || surf.viewMode == ViewMode::ListDetail);
                            self->m_detailPanel->setVisible(showDetail);
                            self->m_searchBar->setBackMode(true, false);
                            self->m_searchBar->setEditable(true);
                            self->m_searchBar->setFilterVisible(!filters.isEmpty(), cur.pluginFilterIdx);
                            if (!filters.isEmpty()) {
                                self->m_searchBar->setFilterLabel(filters.at(std::clamp(cur.pluginFilterIdx, 0, int(filters.size()) - 1)));
                            }
                            self->m_stack->setCurrentWidget(self->m_stagePage);
                            self->presentResults(items, surf, out.value(QStringLiteral("error")).toString());
                            if (showDetail) self->m_previewTimer->start();
                        }
                    } else {
                        self->presentResults(items, surf, out.value(QStringLiteral("error")).toString());
                    }
                    self->syncInputStageState();
                    self->focusActiveWidget();
                    const QString toast = out.value(QStringLiteral("toast")).toString();
                    if (!toast.isEmpty()) {
                        self->showToast(toast, QString());
                    }
                } else {
                    if (closeOnApply) {
                        self->close();
                    } else if ((pid == QLatin1String("wallpapers") || pid == QLatin1String("hyprland-wallpapers")) && resId == QLatin1String("refresh")) {
                        self->runQueryForStage(pid, self->m_searchBar->text(), QString());
                    } else {
                        self->showToast(QStringLiteral("Done"), QString());
                    }
                }
            }, Qt::QueuedConnection);
        });
        return;
    }

    if (!item.actionValue.isEmpty()) {
        kite_clipboard_copy_text(item.actionValue.toUtf8().constData());
    }
    close();
}

void LauncherWindow::handlePrimaryActivate()
{
    if (!m_howtoOpenPid.isEmpty()) return;

    if (!m_stages.isEmpty() && m_stages.last().pluginId.startsWith(QLatin1String("mp_detail:"))) {
        const auto &info = m_marketplacePanel->currentInfo();
        const QString pid = info.value(QStringLiteral("id")).toString();
        if (info.value(QStringLiteral("installed")).toBool(false)) {
            if (info.value(QStringLiteral("enabled")).toBool(true)) {
                popStage();
                popStage();
                pushStage(pid, QString(), QString());
            } else {
                emit m_marketplacePanel->toggleEnabledRequested(pid, true);
            }
        } else {
            const QString target = info.value(QStringLiteral("catalog_target")).toString();
            if (!target.isEmpty()) emit m_marketplacePanel->installRequested(target);
        }
        return;
    }

    if (const auto sel = currentSelectedItem()) {
        activateItem(*sel);
        return;
    }
    if (m_dmenuMode && !m_dmenuOnlyMatch) {
        const QString out = m_dmenuIndexMode ? QStringLiteral("-1") : m_searchBar->text();
        const QByteArray utf8 = out.toUtf8();
        std::fwrite(utf8.constData(), 1, size_t(utf8.size()), stdout);
        std::fputc('\n', stdout);
        std::fflush(stdout);
        m_dmenuAccepted = true;
        close();
    }
}

bool LauncherWindow::saveMarketplaceConfig(const QString &pid, const QJsonObject &values, const QJsonObject &defaults)
{
    char *res = kite_marketplace_save_overrides(
        pid.toUtf8().constData(),
        QJsonDocument(values).toJson(QJsonDocument::Compact).constData(),
        QJsonDocument(defaults).toJson(QJsonDocument::Compact).constData());
    const auto obj = QJsonDocument::fromJson(QByteArray(res)).object();
    kite_string_free(res);
    if (!obj.value(QStringLiteral("ok")).toBool(false)) {
        showToast(QStringLiteral("Save Failed"), obj.value(QStringLiteral("error")).toString(), true);
        return false;
    }
    kite_core_reload_all(m_core);
    reloadMarketplace(pid);
    showToast(QStringLiteral("Settings Saved"), pid + QStringLiteral(" · config.yaml updated"));
    return true;
}

void LauncherWindow::requestMarketplaceUninstall(const QString &pid, const QString &displayName)
{
    if (pid.isEmpty()) return;
    ensureConfirmPopup();
    const QString titleName = displayName.isEmpty() ? pid : displayName;
    m_confirmPopup->openConfirm(
        QStringLiteral("Uninstall %1?").arg(titleName),
        QStringLiteral("Removes the installed plugin directory and compiled binary. Your config.yaml settings remain intact."),
        {
            {QStringLiteral("cancel"), QStringLiteral("Cancel"), ConfirmAction::Subtle},
            {QStringLiteral("uninstall"), QStringLiteral("Uninstall"), ConfirmAction::Danger},
        },
        [this, pid](const QString &decision) {
            if (decision == QLatin1String("uninstall") && m_marketplacePanel) {
                emit m_marketplacePanel->uninstallRequested(pid);
            }
        },
        QStringLiteral("\uf1f8"),
        true);
}

void LauncherWindow::requestPopStage()
{
    if (!m_stages.isEmpty() && m_stages.last().pluginId.startsWith(QLatin1String("mp_detail:"))
        && m_marketplacePanel && m_marketplacePanel->hasUnsavedChanges()) {
        const auto &info = m_marketplacePanel->currentInfo();
        const QString pid = info.value(QStringLiteral("id")).toString();
        const QString titleName = info.value(QStringLiteral("name")).toString(pid);
        ensureConfirmPopup();
        m_confirmPopup->openConfirm(
            QStringLiteral("Unsaved Changes"),
            QStringLiteral("Save preference changes for %1 before leaving?").arg(titleName),
            {
                {QStringLiteral("discard"), QStringLiteral("Discard"), ConfirmAction::Danger},
                {QStringLiteral("cancel"), QStringLiteral("Cancel"), ConfirmAction::Subtle},
                {QStringLiteral("save"), QStringLiteral("Save"), ConfirmAction::Primary},
            },
            [this, pid](const QString &decision) {
                if (decision == QLatin1String("discard")) {
                    popStage();
                } else if (decision == QLatin1String("save") && m_marketplacePanel) {
                    if (saveMarketplaceConfig(pid, m_marketplacePanel->currentConfigValues(), m_marketplacePanel->defaultConfigValues())) {
                        popStage();
                    }
                }
            },
            QStringLiteral("\uf071"),
            false);
        return;
    }
    popStage();
}

void LauncherWindow::handleBackAction()
{
    if (m_confirmPopup && m_confirmPopup->isOpen()) {
        m_confirmPopup->closePopup();
        return;
    }
    if (m_actionPalette && m_actionPalette->isOpen()) {
        m_actionPalette->closeMenu();
        return;
    }
    if (!m_howtoOpenPid.isEmpty()) {
        toggleHowto();
        return;
    }
    requestPopStage();
}

void LauncherWindow::moveSelection(int delta)
{
    auto *view = currentListView();
    auto *model = currentModel();
    const int cur = view->currentIndex().row();
    const int next = model->nextSelectableRow(cur < 0 ? 0 : cur, delta);
    if (next >= 0) {
        const auto idx = model->index(next, 0);
        view->setCurrentIndex(idx);
        const bool centerStrip = !m_stages.isEmpty() && m_stages.last().surface.viewMode == ViewMode::GalleryStrip;
        view->scrollTo(idx, centerStrip ? QAbstractItemView::PositionAtCenter : QAbstractItemView::EnsureVisible);
    }
}

void LauncherWindow::moveSelectionGridVertical(int delta)
{
    if (m_stages.isEmpty() || !m_stages.last().surface.isGrid()
        || m_stages.last().surface.viewMode == ViewMode::GalleryStrip) {
        moveSelection(delta);
        return;
    }
    const auto &surf = m_stages.last().surface;
    const int cols = (surf.viewMode == ViewMode::EmojiGrid)
        ? std::max(1, surf.columns > 0 ? surf.columns : m_theme.emojiColumns)
        : (surf.columns > 0
               ? std::max(1, surf.columns)
               : std::max(1, (currentListView()->viewport()->width() - 4) / std::max(140, surf.cardWidth > 0 ? surf.cardWidth : 210)));
    moveSelection(delta * cols);
}

void LauncherWindow::movePage(double fraction)
{
    auto *view = currentListView();
    const int visibleRows = std::max(4, view->viewport()->height() / std::max(28, m_theme.rowHeight));
    int steps = int(std::round(visibleRows * fraction));
    if (steps == 0) steps = fraction >= 0.0 ? 1 : -1;
    moveSelectionGridVertical(steps);
}

void LauncherWindow::jumpSelectionEdge(bool toBottom)
{
    auto *view = currentListView();
    auto *model = currentModel();
    int target = -1;
    if (toBottom) {
        for (int i = model->rowCount() - 1; i >= 0; --i) {
            if (const auto *it = model->itemAt(i); it && !it->isHeader) {
                target = i;
                break;
            }
        }
    } else {
        target = model->firstSelectableRow();
    }
    if (target >= 0) {
        const auto idx = model->index(target, 0);
        view->setCurrentIndex(idx);
        view->scrollTo(idx);
    }
}

void LauncherWindow::handleSelectionChanged()
{
    updateFooterSelection();
    if (!m_stages.isEmpty()
        && (m_stages.last().pluginId == QLatin1String("clipboard")
            || m_stages.last().surface.viewMode == ViewMode::ListDetail)) {
        m_previewTimer->start();
    }
}

void LauncherWindow::updateFooterSelection()
{
    if (!m_howtoOpenPid.isEmpty()) {
        m_footerBar->setPrimaryVisible(false);
        m_footerBar->setDetailsText(m_howtoOpenPid + QStringLiteral(" · HOWTO.md"));
        return;
    }
    m_footerBar->setPrimaryVisible(true);
    if (m_dmenuPassword) {
        m_footerBar->setPrimaryLabel(QStringLiteral("Submit"));
        m_footerBar->setDetailsText(m_dmenuPrompt.isEmpty() ? QStringLiteral("Enter passphrase") : m_dmenuPrompt);
        return;
    }
    if (!m_stages.isEmpty() && m_stages.last().pluginId.startsWith(QLatin1String("mp_detail:"))) {
        const auto &info = m_marketplacePanel->currentInfo();
        const bool installed = info.value(QStringLiteral("installed")).toBool(false);
        const bool enabled = info.value(QStringLiteral("enabled")).toBool(true);
        const QString primLbl = !installed
            ? QStringLiteral("Install Plugin")
            : (enabled ? QStringLiteral("Open Plugin") : QStringLiteral("Enable Plugin"));
        m_footerBar->setPrimaryLabel(primLbl);
        m_footerBar->setDetailsText(info.value(QStringLiteral("name")).toString(QStringLiteral("Plugin Details")));
        return;
    }
    m_footerBar->updateForItem(currentSelectedItem(), currentSummaryText());
}

void LauncherWindow::syncInputStageState()
{
    if (!kite_core_has_input_plugin(m_core)) {
        m_inputMode = QStringLiteral("insert");
        m_footerBar->setModeBadge(QString(), QString());
        m_searchBar->applyInputState(QStringLiteral("insert"), QStringLiteral("caret"), m_searchBar->cursorPosition(), -1, -1);
        return;
    }
    const QString sid = currentInputStageId();
    const bool isGrid = !m_stages.isEmpty() && m_stages.last().surface.isGrid();
    char *raw = kite_core_input_notify_stage_json(
        m_core,
        sid.toUtf8().constData(),
        isGrid,
        m_dmenuPassword ? "" : m_searchBar->text().toUtf8().constData(),
        m_searchBar->cursorPosition());
    if (!raw) return;
    const auto resp = QJsonDocument::fromJson(QByteArray(raw)).object();
    kite_string_free(raw);
    applyInputKeyResponse(resp, false);
}

void LauncherWindow::handleToggleModeClicked()
{
    if (!kite_core_has_input_plugin(m_core) || m_dmenuPassword) return;
    const QString sid = currentInputStageId();
    const bool isGrid = !m_stages.isEmpty() && m_stages.last().surface.isGrid();
    char *raw = kite_core_input_toggle_mode_json(
        m_core,
        sid.toUtf8().constData(),
        isGrid,
        m_searchBar->text().toUtf8().constData(),
        m_searchBar->cursorPosition());
    if (!raw) return;
    const auto resp = QJsonDocument::fromJson(QByteArray(raw)).object();
    kite_string_free(raw);
    applyInputKeyResponse(resp, true);
    focusActiveWidget();
}

static QVector<KiteResultItem> exItemsFromArray(const QJsonArray &arr)
{
    QVector<KiteResultItem> out;
    out.reserve(arr.size());
    for (const auto &v : arr) {
        const auto o = v.toObject();
        const QString cmd = o.value(QStringLiteral("cmd")).toString();
        if (cmd.isEmpty()) continue;
        const QString title = o.value(QStringLiteral("title")).toString(cmd);
        const QString sub = o.value(QStringLiteral("subtitle")).toString();
        const QString kind = o.value(QStringLiteral("kind")).toString(QStringLiteral("command"));
        KiteResultItem it;
        it.id = QStringLiteral("ex:") + cmd;
        it.title = title;
        it.subtitle = sub;
        it.glyph = QStringLiteral("\uf120");
        it.typeLabel = (kind == QLatin1String("host")) ? QStringLiteral("Host") : QStringLiteral("Ex");
        it.actionType = QStringLiteral("ex_noop");
        it.actionValue = cmd;
        out.append(std::move(it));
    }
    return out;
}

static QVector<KiteResultItem> exRegisterItemsFromArray(const QJsonArray &arr)
{
    QVector<KiteResultItem> out;
    out.reserve(arr.size());
    for (const auto &v : arr) {
        const auto o = v.toObject();
        const QString reg = o.value(QStringLiteral("register")).toString();
        const QString kind = o.value(QStringLiteral("kind")).toString();
        const QString preview = o.value(QStringLiteral("preview")).toString();
        const QString val = o.value(QStringLiteral("value")).toString();
        if (reg.isEmpty() || val.isEmpty()) continue;
        KiteResultItem it;
        it.id = QStringLiteral("reg:") + reg;
        it.title = QStringLiteral("\"") + reg + QStringLiteral("  ") + preview;
        it.subtitle = kind + QStringLiteral(" · Enter to insert");
        it.glyph = QStringLiteral("\uf0ea");
        it.typeLabel = QStringLiteral("Register");
        it.actionType = QStringLiteral("ex_insert_register");
        it.actionValue = val;
        out.append(std::move(it));
    }
    return out;
}

void LauncherWindow::executeInputActions(const QJsonArray &actions)
{
    for (const auto &av : actions) {
        const auto act = av.toObject();
        const QString type = act.value(QStringLiteral("type")).toString();
        if (type == QLatin1String("pop_or_close") || type == QLatin1String("close")) {
            if (m_actionPalette && m_actionPalette->isOpen()) {
                m_actionPalette->closeMenu();
            } else if (m_filterMenu && m_filterMenu->isOpen()) {
                m_filterMenu->closeMenu();
            } else if (m_exOverlayActive) {
                m_exOverlayActive = false;
                const auto restored = m_preExItems;
                const auto restoredMode = m_preExMode;
                m_preExItems.clear();
                presentResults(restored, restoredMode, QString());
            } else if (!m_howtoOpenPid.isEmpty()) {
                toggleHowto();
            } else if (!m_stages.isEmpty()) {
                popStage();
            } else {
                close();
            }
            return;
        }
        if (type == QLatin1String("focus_filter")) {
            toggleFilterMenu(true);
            return;
        }
        if (type == QLatin1String("activate") || type == QLatin1String("submit")) {
            handlePrimaryActivate();
            return;
        }
        if (type == QLatin1String("move_selection")) {
            moveSelectionGridVertical(act.value(QStringLiteral("delta")).toInt(0));
        } else if (type == QLatin1String("move_grid_horiz")) {
            moveSelection(act.value(QStringLiteral("delta")).toInt(0));
        } else if (type == QLatin1String("up")) {
            moveSelectionGridVertical(-1);
        } else if (type == QLatin1String("down")) {
            moveSelectionGridVertical(+1);
        } else if (type == QLatin1String("move_page")) {
            movePage(act.value(QStringLiteral("fraction")).toDouble(0.5));
        } else if (type == QLatin1String("scroll_half_down")) {
            movePage(0.5);
        } else if (type == QLatin1String("scroll_half_up")) {
            movePage(-0.5);
        } else if (type == QLatin1String("select_first")) {
            jumpSelectionEdge(false);
        } else if (type == QLatin1String("select_last")) {
            jumpSelectionEdge(true);
        } else if (type == QLatin1String("back")) {
            handleBackAction();
        } else if (type == QLatin1String("actions_menu")) {
            toggleActionMenu();
        } else if (type == QLatin1String("open_settings") || type == QLatin1String("settings")) {
            kite_open_config_in_editor();
            close();
            return;
        } else if (type == QLatin1String("clear_input")) {
            const bool prevSuppress = m_suppressTextChange;
            m_suppressTextChange = true;
            m_searchBar->setText(QString());
            m_suppressTextChange = prevSuppress;
            handleSearchTextEdited(QString());
        } else if (type == QLatin1String("copy_name")) {
            if (const auto sel = currentSelectedItem()) {
                kite_clipboard_copy_text(sel->title.toUtf8().constData());
                showToast(QStringLiteral("Copied Name"), sel->title);
            }
        } else if (type == QLatin1String("copy_id")) {
            if (const auto sel = currentSelectedItem()) {
                kite_clipboard_copy_text(sel->id.toUtf8().constData());
                showToast(QStringLiteral("Copied ID"), sel->id);
            }
        } else if (type == QLatin1String("toggle_favorite")) {
            if (const auto sel = currentSelectedItem()) {
                if (sel->actionType == QLatin1String("app")
                    || sel->actionType == QLatin1String("plugin")
                    || sel->actionType == QLatin1String("mode")) {
                    const bool nowFav = kite_core_toggle_favorite(m_core, sel->id.toUtf8().constData());
                    if (m_stages.isEmpty()) refreshRootList(m_rootQuery);
                    showToast(nowFav ? QStringLiteral("Added to Favorites") : QStringLiteral("Removed from Favorites"), sel->title);
                }
            }
        } else if (type == QLatin1String("clip_pin") || type == QLatin1String("clip_delete")
                   || type == QLatin1String("clip_clear_unpinned") || type == QLatin1String("clip_clear_all")) {
            triggerClipboardAction(type);
        } else if (type == QLatin1String("copy_to_clipboard") || type == QLatin1String("copy")) {
            const QString val = act.contains(QStringLiteral("value"))
                ? act.value(QStringLiteral("value")).toString()
                : act.value(QStringLiteral("text")).toString();
            if (!val.isEmpty()) {
                kite_clipboard_copy_text(val.toUtf8().constData());
            }
        } else if (type == QLatin1String("toast")) {
            const QString msg = act.value(QStringLiteral("message")).toString();
            if (!msg.isEmpty()) {
                showToast(msg, QString());
            }
        } else if (type == QLatin1String("yank_selection")) {
            if (const auto sel = currentSelectedItem()) {
                const QString y = selectedItemCopyText(*sel);
                kite_clipboard_copy_text(y.toUtf8().constData());
                kite_core_input_set_register(m_core, "\"", y.toUtf8().constData());
                showToast(QStringLiteral("Copied"), sel->title);
            }
        } else if (type == QLatin1String("ex_start") || type == QLatin1String("ex_list")) {
            m_debounceTimer->stop();
            if (!m_exOverlayActive) {
                m_preExItems = currentModel()->items();
                m_preExMode = m_stages.isEmpty() ? ViewMode::List : m_stages.last().surface.viewMode;
                m_exOverlayActive = true;
            }
            const QString filter = act.value(QStringLiteral("filter")).toString();
            char *raw = kite_core_ex_commands_json(m_core, filter.toUtf8().constData());
            const auto exItems = KiteResultItem::listFromJson(QByteArray(raw));
            kite_string_free(raw);
            presentResults(exItems, ViewMode::List, QStringLiteral("No matching Ex commands"));
        } else if (type == QLatin1String("ex_completions")) {
            m_debounceTimer->stop();
            if (!m_exOverlayActive) {
                m_preExItems = currentModel()->items();
                m_preExMode = m_stages.isEmpty() ? ViewMode::List : m_stages.last().surface.viewMode;
                m_exOverlayActive = true;
            }
            const auto items = exItemsFromArray(act.value(QStringLiteral("items")).toArray());
            presentResults(items, ViewMode::List, QStringLiteral("No matching Ex commands"));
        } else if (type == QLatin1String("ex_registers")) {
            m_debounceTimer->stop();
            if (!m_exOverlayActive) {
                m_preExItems = currentModel()->items();
                m_preExMode = m_stages.isEmpty() ? ViewMode::List : m_stages.last().surface.viewMode;
                m_exOverlayActive = true;
            }
            const auto items = exRegisterItemsFromArray(act.value(QStringLiteral("items")).toArray());
            presentResults(items, ViewMode::List, QStringLiteral("No active Vim registers"));
        } else if (type == QLatin1String("choose_plugin_shortcut")) {
            m_debounceTimer->stop();
            if (!m_exOverlayActive) {
                m_preExItems = currentModel()->items();
                m_preExMode = m_stages.isEmpty() ? ViewMode::List : m_stages.last().surface.viewMode;
                m_exOverlayActive = true;
            }
            const QString sc = act.value(QStringLiteral("shortcut")).toString();
            const auto items = pluginConflictItemsFromArray(
                act.value(QStringLiteral("candidates")).toArray(),
                QStringLiteral("Shortcut '") + sc + QLatin1Char('\''),
                QString(),
                QStringLiteral("shortcut"));
            presentResults(items, ViewMode::List, QStringLiteral("No matching plugins"));
        } else if (type == QLatin1String("ex_cancel")) {
            if (m_exOverlayActive) {
                m_exOverlayActive = false;
                const auto restored = m_preExItems;
                const auto restoredMode = m_preExMode;
                m_preExItems.clear();
                presentResults(restored, restoredMode, QString());
            }
        } else if (type == QLatin1String("push_stage")) {
            if (m_exOverlayActive) {
                m_exOverlayActive = false;
                const auto restored = m_preExItems;
                const auto restoredMode = m_preExMode;
                m_preExItems.clear();
                presentResults(restored, restoredMode, QString());
            }
            const QString pid = act.value(QStringLiteral("plugin_id")).toString();
            const QString q = act.value(QStringLiteral("query")).toString();
            const QString at = act.value(QStringLiteral("action_type")).toString(QStringLiteral("plugin"));
            if (at == QLatin1String("marketplace") || pid == QLatin1String("marketplace")) {
                pushStage(QStringLiteral("marketplace"), q, QString());
            } else if (!pid.isEmpty()) {
                QString dir;
                QString stageQ = q;
                if (pid == QLatin1String("files")) {
                    const QString home = QDir::homePath();
                    if (q.startsWith(QLatin1Char('/'))) {
                        dir = q;
                        stageQ.clear();
                    } else if (q == QLatin1String("~") || q.startsWith(QLatin1String("~/"))) {
                        const QString rest = q.mid(1).trimmed();
                        dir = rest.isEmpty() || rest == QLatin1String("/") ? home : (home + rest);
                        if (dir != home) stageQ.clear();
                    } else {
                        dir = home;
                    }
                }
                pushStage(pid, stageQ, dir);
            }
            return;
        }
    }
}

void LauncherWindow::applyInputKeyResponse(const QJsonObject &resp, bool updateText, const QString &)
{
    const auto actions = resp.value(QStringLiteral("actions")).toArray();
    bool hasExCancelOrPush = false;
    for (const auto &av : actions) {
        const QString t = av.toObject().value(QStringLiteral("type")).toString();
        if (t == QLatin1String("ex_cancel")
            || t == QLatin1String("ex_registers")
            || t == QLatin1String("push_stage")) {
            hasExCancelOrPush = true;
            break;
        }
    }

    if (updateText && resp.contains(QStringLiteral("text")) && resp.value(QStringLiteral("text")).isString()) {
        const QString nextTxt = resp.value(QStringLiteral("text")).toString();
        const bool suppress = hasExCancelOrPush || resp.value(QStringLiteral("suppress_change")).toBool(false);
        const bool prevSuppress = m_suppressTextChange;
        m_suppressTextChange = true;
        m_searchBar->setText(nextTxt);
        m_suppressTextChange = prevSuppress;
        if (!suppress) {
            handleSearchTextEdited(nextTxt);
        }
    }

    const QString mode = resp.value(QStringLiteral("mode")).toString(QStringLiteral("insert"));
    m_inputMode = mode;
    const QString cStyle = resp.value(QStringLiteral("cursor_style")).toString();
    const int cpos = resp.value(QStringLiteral("cursor")).toInt(m_searchBar->cursorPosition());
    int selStart = -1, selEnd = -1;
    const auto selArr = resp.value(QStringLiteral("selection")).toArray();
    if (selArr.size() == 2) {
        selStart = selArr.at(0).toInt(-1);
        selEnd = selArr.at(1).toInt(-1);
    }
    m_searchBar->applyInputState(mode, cStyle, cpos, selStart, selEnd);

    const auto badge = resp.value(QStringLiteral("badge")).toObject();
    m_footerBar->setModeBadge(
        badge.value(QStringLiteral("label")).toString(),
        badge.value(QStringLiteral("tooltip")).toString());

    executeInputActions(actions);
}

bool LauncherWindow::handleSearchKey(QKeyEvent *ev)
{
    if (KiteUiUtil::isModifierOnlyKey(ev->key())) {
        return false;
    }

    const int k = ev->key();
    const auto mods = ev->modifiers();
    const bool ctrl = mods.testFlag(Qt::ControlModifier);

    if (m_actionPalette && m_actionPalette->isOpen()) {
        if (k == Qt::Key_Escape || (ctrl && (k == Qt::Key_K || k == Qt::Key_BracketLeft))) {
            m_actionPalette->closeMenu();
            return true;
        }
        return false;
    }

    if (m_filterMenu && m_filterMenu->isOpen()) {
        return m_filterMenu->handleNavigationKey(ev);
    }

    if (!m_howtoOpenPid.isEmpty() && k == Qt::Key_Escape) {
        toggleHowto();
        return true;
    }

    if (!m_stages.isEmpty() && !m_stages.last().pluginActions.isEmpty()) {
        const QKeySequence pressed(ev->key() | int(ev->modifiers()));
        for (const auto &ma : m_stages.last().pluginActions) {
            if (!ma.shortcut.isEmpty() && QKeySequence::fromString(ma.shortcut, QKeySequence::PortableText) == pressed) {
                handleActionPaletteTriggered(QStringLiteral("plugin_menu:") + ma.id);
                return true;
            }
        }
    }

    QString keyName, keyChar;
    QStringList modList;
    bool isCtrl = false;
    KiteUiUtil::extractKeySpec(ev, keyName, keyChar, modList, isCtrl);
    const bool isAlt = mods.testFlag(Qt::AltModifier);
    const bool isShift = mods.testFlag(Qt::ShiftModifier);

    if (m_core
        && !kite_core_input_fast_passthrough(
            m_core, keyName.toUtf8().constData(), keyChar.toUtf8().constData(), isCtrl, isAlt, isShift)) {
        const QString sid = currentInputStageId();
        const bool isGrid = !m_stages.isEmpty() && m_stages.last().surface.isGrid();
        const QString searchText = (m_dmenuPassword || (m_searchBar && !m_searchBar->isVisible()))
            ? QString()
            : m_searchBar->text();
        QJsonObject params{
            {QStringLiteral("key"), keyName},
            {QStringLiteral("text"), searchText},
            {QStringLiteral("cursor"), m_searchBar->cursorPosition()},
            {QStringLiteral("modifiers"), QJsonArray::fromStringList(modList)},
            {QStringLiteral("stage_id"), sid},
            {QStringLiteral("is_grid"), isGrid},
            {QStringLiteral("has_filter"), m_searchBar->isFilterVisible()},
        };
        if (kite_core_is_vim_enabled(m_core)
            && !m_dmenuPassword
            && (keyName == QLatin1String("p") || keyName == QLatin1String("P")
                || (m_inputMode == QLatin1String("insert")
                    && (keyName == QLatin1String("+") || keyName == QLatin1String("*") || keyName == QLatin1String("\""))))) {
            if (char *cbRaw = kite_clipboard_read_text()) {
                params.insert(QStringLiteral("clipboard_text"), QString::fromUtf8(cbRaw));
                kite_string_free(cbRaw);
            }
        }
        if (const auto sel = currentSelectedItem()) {
            params.insert(QStringLiteral("selected_text"), selectedItemCopyText(*sel));
        }
        char *raw = kite_core_input_send_key_json(
            m_core, QJsonDocument(params).toJson(QJsonDocument::Compact).constData());
        if (raw) {
            const auto resp = QJsonDocument::fromJson(QByteArray(raw)).object();
            kite_string_free(raw);
            applyInputKeyResponse(resp, true);
            const bool handled = resp.value(QStringLiteral("handled")).toBool(false)
                && !resp.value(QStringLiteral("passthrough")).toBool(false);
            if (handled) {
                return true;
            }
        }
    }

    if (k == Qt::Key_Backspace && m_searchBar->text().isEmpty() && !m_stages.isEmpty()) {
        auto &top = m_stages.last();
        if (top.pluginId == QLatin1String("files")) {
            const QDir d(top.filesDir);
            const QString parent = QFileInfo(d.absolutePath()).path();
            if (!parent.isEmpty() && parent != top.filesDir) {
                top.filesDir = parent;
                runQueryForStage(QStringLiteral("files"), QString(), top.filesDir);
                return true;
            }
        }
    }
    return false;
}

void LauncherWindow::toggleHowto()
{
    if (!m_howtoOpenPid.isEmpty()) {
        m_howtoOpenPid.clear();
        if (m_stages.isEmpty()) {
            m_searchBar->setVisible(true);
            m_stack->setCurrentWidget(m_rootPage);
        } else if (m_stages.last().pluginId.startsWith(QLatin1String("mp_detail:"))) {
            m_searchBar->setVisible(true);
            m_stack->setCurrentWidget(m_marketplacePanel);
        } else {
            m_searchBar->setVisible(m_stages.last().surface.showSearch);
            m_stack->setCurrentWidget(m_stagePage);
        }
        updateFooterSelection();
        focusActiveWidget();
        return;
    }

    const QString activePid = m_stages.isEmpty() ? QString() : m_stages.last().pluginId;
    const auto sel = currentSelectedItem();
    const QByteArray selJson = sel.has_value()
        ? QJsonDocument(sel->toJson()).toJson(QJsonDocument::Compact)
        : QByteArray();
    char *pidRaw = kite_resolve_howto_plugin_id(activePid.toUtf8().constData(), selJson.constData());
    if (!pidRaw) return;
    const QString pid = QString::fromUtf8(pidRaw);
    kite_string_free(pidRaw);

    char *mdRaw = kite_load_plugin_howto(pid.toUtf8().constData());
    if (!mdRaw) return;
    const QString md = QString::fromUtf8(mdRaw);
    kite_string_free(mdRaw);

    ensureMarkdownView();
    m_howtoOpenPid = pid;
    m_markdownView->setMarkdownContent(md, pid);
    m_searchBar->setVisible(false);
    m_stack->setCurrentWidget(m_markdownView);
    updateFooterSelection();
    m_markdownView->setFocus();
}

void LauncherWindow::toggleActionMenu()
{
    if (m_dmenuPassword) return;
    if (m_confirmPopup && m_confirmPopup->isOpen()) return;
    if (m_filterMenu && m_filterMenu->isOpen()) {
        m_filterMenu->closeMenu();
    }
    ensureActionPalette();
    if (m_actionPalette->isOpen()) {
        m_actionPalette->closeMenu();
        return;
    }
    QVector<KiteActionEntry> entries;
    if (!m_howtoOpenPid.isEmpty()) {
        entries.append({QStringLiteral("toggle_howto"), QStringLiteral("Hide Guide (HOWTO.md)"), QStringLiteral("\uf02d"), {QStringLiteral("Esc")}, false});
        if (m_markdownView && m_markdownView->headingCount() >= 2) {
            entries.append({QStringLiteral("howto_outline"),
                            m_markdownView->isOutlineOpen() ? QStringLiteral("Hide Outline") : QStringLiteral("Show Outline"),
                            QStringLiteral("\uf0cb"), {QStringLiteral("o")}, false});
        }
        entries.append(KiteActionEntry::separator());
        entries.append({QStringLiteral("settings"), QStringLiteral("Edit YAML Settings"), QStringLiteral("\uf013"), {QStringLiteral("⌃"), QStringLiteral(",")}, false});
        m_actionPalette->openMenu(entries);
        return;
    }

    auto appendPluginActions = [&]() {
        if (m_stages.isEmpty() || m_stages.last().pluginActions.isEmpty()) return;
        for (const auto &ma : m_stages.last().pluginActions) {
            QStringList sc;
            if (!ma.shortcut.isEmpty()) {
                sc = ma.shortcut.split(QLatin1Char('+'), Qt::SkipEmptyParts);
            }
            entries.append({
                QStringLiteral("plugin_menu:") + ma.id,
                ma.title,
                ma.glyph.isEmpty() ? QStringLiteral("\uf0e7") : ma.glyph,
                sc,
                false,
            });
        }
        entries.append(KiteActionEntry::separator());
    };

    const auto sel = currentSelectedItem();
    const QString activePid = m_stages.isEmpty() ? QString() : m_stages.last().pluginId;
    const QByteArray selJson = sel.has_value()
        ? QJsonDocument(sel->toJson()).toJson(QJsonDocument::Compact)
        : QByteArray();
    char *hpRaw = kite_resolve_howto_plugin_id(activePid.toUtf8().constData(), selJson.constData());
    const bool hasHowto = hpRaw && kite_has_plugin_howto(hpRaw);
    kite_string_free(hpRaw);

    if (activePid.startsWith(QLatin1String("mp_detail:"))) {
        const auto &info = m_marketplacePanel->currentInfo();
        const bool installed = info.value(QStringLiteral("installed")).toBool(false);
        const bool enabled = info.value(QStringLiteral("enabled")).toBool(true);
        const QString primTitle = !installed ? QStringLiteral("Install Plugin") : (enabled ? QStringLiteral("Open Plugin") : QStringLiteral("Enable Plugin"));
        const QString primGlyph = !installed ? QStringLiteral("\uf019") : (enabled ? QStringLiteral("\uf054") : QStringLiteral("\uf011"));
        entries.append({QStringLiteral("primary"), primTitle, primGlyph, {QStringLiteral("↩")}, false});
        entries.append(KiteActionEntry::separator());
        if (hasHowto) {
            entries.append({QStringLiteral("toggle_howto"), QStringLiteral("Show Guide (HOWTO.md)"), QStringLiteral("\uf02d"), {}, false});
        }
        if (installed) {
            entries.append({QStringLiteral("mp_toggle_enable"),
                            enabled ? QStringLiteral("Disable Plugin") : QStringLiteral("Enable Plugin"),
                            QStringLiteral("\uf011"), {}, false});
            if (!info.value(QStringLiteral("is_symlink")).toBool(false)) {
                entries.append({QStringLiteral("mp_uninstall"), QStringLiteral("Uninstall Plugin"), QStringLiteral("\uf1f8"), {}, false});
            }
        }
        entries.append({QStringLiteral("mp_refresh"), QStringLiteral("Refresh Catalogs"), QStringLiteral("\uf021"), {}, false});
        entries.append(KiteActionEntry::separator());
    } else if (sel.has_value()) {
        QString primTitle = QStringLiteral("Open / Run");
        QString primGlyph = QStringLiteral("\uf35d");
        const QString &at = sel->actionType;
        if (at == QLatin1String("app")) { primTitle = QStringLiteral("Open Application"); primGlyph = QStringLiteral("\uf35d"); }
        else if (at == QLatin1String("plugin") || at == QLatin1String("mode")) { primTitle = QStringLiteral("Open Plugin"); primGlyph = QStringLiteral("\uf054"); }
        else if (at == QLatin1String("directory")) { primTitle = QStringLiteral("Open Folder"); primGlyph = QStringLiteral("\uf07c"); }
        else if (at == QLatin1String("open")) { primTitle = QStringLiteral("Open File"); primGlyph = QStringLiteral("\uf35d"); }
        else if (at == QLatin1String("exec")) { primTitle = QStringLiteral("Run Command"); primGlyph = QStringLiteral("\uf120"); }
        else if (at == QLatin1String("marketplace")) { primTitle = QStringLiteral("Open Marketplace"); primGlyph = QStringLiteral("\uf290"); }
        else if (at == QLatin1String("mp_plugin")) { primTitle = QStringLiteral("View Details"); primGlyph = QStringLiteral("\uf054"); }
        else if (at == QLatin1String("copy") || at == QLatin1String("clip")) { primTitle = QStringLiteral("Copy"); primGlyph = QStringLiteral("\uf0c5"); }
        else if (at == QLatin1String("focus")) { primTitle = QStringLiteral("Focus Window"); primGlyph = QStringLiteral("\uf2d0"); }
        else if (at == QLatin1String("web")) { primTitle = QStringLiteral("Search Google"); primGlyph = QStringLiteral("\uf1a0"); }

        entries.append({QStringLiteral("primary"), primTitle, primGlyph, {QStringLiteral("↩")}, false});
        entries.append(KiteActionEntry::separator());
        if (hasHowto) {
            entries.append({QStringLiteral("toggle_howto"), QStringLiteral("Show Guide (HOWTO.md)"), QStringLiteral("\uf02d"), {}, false});
            entries.append(KiteActionEntry::separator());
        }
        if (activePid == QLatin1String("marketplace")) {
            entries.append({QStringLiteral("mp_refresh"), QStringLiteral("Refresh Catalogs"), QStringLiteral("\uf021"), {}, false});
            entries.append(KiteActionEntry::separator());
        } else if (activePid == QLatin1String("clipboard")) {
            if (sel->actionType == QLatin1String("clip")) {
                entries.append({QStringLiteral("clip_pin"),
                                sel->isFavorite ? QStringLiteral("Unpin Item") : QStringLiteral("Pin Item"),
                                QStringLiteral("\uf08d"),
                                {QStringLiteral("⌃"), QStringLiteral("⇧"), QStringLiteral("P")}, false});
                entries.append({QStringLiteral("clip_delete"),
                                QStringLiteral("Delete Entry"),
                                QStringLiteral("\uf1f8"),
                                {QStringLiteral("⌃"), QStringLiteral("⇧"), QStringLiteral("X")}, false});
            }
            entries.append({QStringLiteral("clip_clear_unpinned"),
                            QStringLiteral("Clear Unpinned History"),
                            QStringLiteral("\uf12d"),
                            {QStringLiteral("⌃"), QStringLiteral("⇧"), QStringLiteral("⌫")}, false});
            entries.append({QStringLiteral("clip_clear_all"),
                            QStringLiteral("Clear All History"),
                            QStringLiteral("\uf014"),
                            {QStringLiteral("⌃"), QStringLiteral("⌥"), QStringLiteral("⌫")}, false});
            entries.append(KiteActionEntry::separator());
        } else {
            appendPluginActions();
        }
        entries.append({QStringLiteral("copy_name"), QStringLiteral("Copy Name"), QStringLiteral("\uf0c5"), {QStringLiteral("⌃"), QStringLiteral("⇧"), QStringLiteral("C")}, false});
        entries.append({QStringLiteral("copy_id"), QStringLiteral("Copy Result ID"), QStringLiteral("\uf0c5"), {QStringLiteral("⌃"), QStringLiteral("⇧"), QStringLiteral("I")}, false});
        if (!sel->expression.isEmpty()) {
            entries.append({QStringLiteral("copy_ans"), QStringLiteral("Copy Answer"), QStringLiteral("\uf0c5"), {}, false});
        }
        if (sel->actionType == QLatin1String("app") || sel->actionType == QLatin1String("plugin") || sel->actionType == QLatin1String("mode")) {
            const QStringList favKeys = kite_core_is_vim_enabled(m_core)
                ? QStringList{QStringLiteral("⌃"), QStringLiteral("⇧"), QStringLiteral("D")}
                : QStringList{QStringLiteral("⌃"), QStringLiteral("D")};
            entries.append({QStringLiteral("toggle_fav"),
                            sel->isFavorite ? QStringLiteral("Remove from Favorites") : QStringLiteral("Add to Favorites"),
                            QStringLiteral("\uf005"), favKeys, false});
        }
        entries.append(KiteActionEntry::separator());
    } else {
        if (activePid == QLatin1String("clipboard")) {
            entries.append({QStringLiteral("clip_clear_unpinned"),
                            QStringLiteral("Clear Unpinned History"),
                            QStringLiteral("\uf12d"),
                            {QStringLiteral("⌃"), QStringLiteral("⇧"), QStringLiteral("⌫")}, false});
            entries.append({QStringLiteral("clip_clear_all"),
                            QStringLiteral("Clear All History"),
                            QStringLiteral("\uf014"),
                            {QStringLiteral("⌃"), QStringLiteral("⌥"), QStringLiteral("⌫")}, false});
            entries.append(KiteActionEntry::separator());
        } else {
            appendPluginActions();
        }
    }
    entries.append({QStringLiteral("settings"), QStringLiteral("Edit YAML Settings"), QStringLiteral("\uf013"), {QStringLiteral("⌃"), QStringLiteral(",")}, false});
    m_actionPalette->openMenu(entries);
}

void LauncherWindow::handleActionPaletteTriggered(const QString &actionId)
{
    if (actionId.startsWith(QLatin1String("plugin_menu:")) && !m_stages.isEmpty()) {
        const QString maId = actionId.mid(12);
        for (const auto &ma : m_stages.last().pluginActions) {
            if (ma.id == maId) {
                KiteResultItem synth;
                synth.id = QStringLiteral("plugin:") + m_stages.last().pluginId + QLatin1Char(':') + ma.id;
                synth.title = ma.title;
                synth.actionType = ma.actionType;
                synth.actionValue = ma.actionValue;
                synth.push = ma.push;
                activateItem(synth);
                return;
            }
        }
        return;
    }
    if (actionId == QLatin1String("primary")) {
        handlePrimaryActivate();
    } else if (actionId == QLatin1String("toggle_howto")) {
        toggleHowto();
    } else if (actionId == QLatin1String("howto_outline") && m_markdownView) {
        m_markdownView->toggleOutline();
        m_markdownView->setFocus();
    } else if (actionId == QLatin1String("mp_toggle_enable") && m_marketplacePanel) {
        const auto &info = m_marketplacePanel->currentInfo();
        const QString pid = info.value(QStringLiteral("id")).toString();
        const bool enabled = info.value(QStringLiteral("enabled")).toBool(true);
        if (!pid.isEmpty()) emit m_marketplacePanel->toggleEnabledRequested(pid, !enabled);
    } else if (actionId == QLatin1String("mp_uninstall") && m_marketplacePanel) {
        const auto &info = m_marketplacePanel->currentInfo();
        const QString pid = info.value(QStringLiteral("id")).toString();
        const QString name = info.value(QStringLiteral("name")).toString(pid);
        requestMarketplaceUninstall(pid, name);
    } else if (actionId == QLatin1String("settings")) {
        kite_open_config_in_editor();
    } else if (actionId == QLatin1String("copy_name")) {
        if (const auto sel = currentSelectedItem()) {
            kite_clipboard_copy_text(sel->title.toUtf8().constData());
            showToast(QStringLiteral("Copied Name"), sel->title);
        }
    } else if (actionId == QLatin1String("copy_id")) {
        if (const auto sel = currentSelectedItem()) {
            kite_clipboard_copy_text(sel->id.toUtf8().constData());
            showToast(QStringLiteral("Copied ID"), sel->id);
        }
    } else if (actionId == QLatin1String("copy_ans")) {
        if (const auto sel = currentSelectedItem()) {
            kite_clipboard_copy_text(sel->title.toUtf8().constData());
            close();
        }
    } else if (actionId == QLatin1String("toggle_fav")) {
        if (const auto sel = currentSelectedItem()) {
            const bool nowFav = kite_core_toggle_favorite(m_core, sel->id.toUtf8().constData());
            if (m_stages.isEmpty()) refreshRootList(m_rootQuery);
            showToast(nowFav ? QStringLiteral("Added to Favorites") : QStringLiteral("Removed from Favorites"), sel->title);
        }
    } else if (actionId == QLatin1String("mp_refresh")) {
        refreshMarketplaceRefresh();
    } else if (actionId == QLatin1String("clip_pin") || actionId == QLatin1String("clip_delete")
               || actionId == QLatin1String("clip_clear_unpinned") || actionId == QLatin1String("clip_clear_all")) {
        triggerClipboardAction(actionId);
    }
}

void LauncherWindow::showToast(const QString &title, const QString &body, bool isError)
{
    ensureToastPopup();
    const int reserve = m_theme.footerVisible ? m_theme.footerHeight : 0;
    m_toastPopup->showMessage(title, body, isError, reserve);
}

void LauncherWindow::openTestPlugin(const QString &pluginId)
{
    pushStage(pluginId, QString(), QString());
}

void LauncherWindow::openTestActionMenu()
{
    toggleActionMenu();
}

void LauncherWindow::openTestMarketplaceDetail(const QString &pluginId)
{
    if (m_marketplaceCache.isEmpty()) {
        char *raw = kite_marketplace_list_json();
        m_marketplaceCache = QJsonDocument::fromJson(QByteArray(raw)).array();
        kite_string_free(raw);
    }
    pushStage(QStringLiteral("mp_detail:") + pluginId, QString(), QString());
}

void LauncherWindow::openTestClipFilter()
{
    pushStage(QStringLiteral("clipboard"), QString(), QString());
    QCoreApplication::processEvents();
    toggleFilterMenu(true);
}

void LauncherWindow::openTestHowto(const QString &pluginId)
{
    char *mdRaw = kite_load_plugin_howto(pluginId.toUtf8().constData());
    if (!mdRaw) return;
    const QString md = QString::fromUtf8(mdRaw);
    kite_string_free(mdRaw);
    ensureMarkdownView();
    m_howtoOpenPid = pluginId;
    m_markdownView->setMarkdownContent(md, pluginId);
    m_searchBar->setVisible(false);
    m_stack->setCurrentWidget(m_markdownView);
    updateFooterSelection();
    m_markdownView->setFocus();
}

void LauncherWindow::openTestQuery(const QString &query)
{
    m_searchBar->setText(query);
    handleSearchTextEdited(query);
}

int LauncherWindow::runSelfTest()
{
    QCoreApplication::processEvents();

    auto sendKey = [this](int key, Qt::KeyboardModifiers mods = Qt::NoModifier, const QString &txt = QString()) {
        QKeyEvent ev(QEvent::KeyPress, key, mods, txt);
        return handleSearchKey(&ev);
    };

    // 1. Esc closes ActionPalette ONLY (does not pop stage or close window)
    toggleActionMenu();
    if (!m_actionPalette || !m_actionPalette->isOpen()) {
        qWarning("SELF_TEST_FAIL: ActionPalette failed to open");
        return 1;
    }
    sendKey(Qt::Key_Escape);
    if (m_actionPalette->isOpen()) {
        qWarning("SELF_TEST_FAIL: Esc did not close ActionPalette");
        return 2;
    }

    // 2. Built-in Vim engine when enabled in config:
    if (kite_core_is_vim_enabled(m_core)) {
        // Ensure we enter Insert via 'i', type "hello", hit Esc -> Normal, move with 'h', 'x' deletes, 'u' undoes
        sendKey(Qt::Key_I, Qt::NoModifier, QStringLiteral("i"));
        m_searchBar->setText(QStringLiteral("hello"));
        m_searchBar->entry()->setCursorPosition(5);
        sendKey(Qt::Key_Escape);
        if (m_searchBar->cursorPosition() != 4) {
            qWarning("SELF_TEST_FAIL: Esc from insert cursor expected 4, got %d", m_searchBar->cursorPosition());
            return 3;
        }
        sendKey(Qt::Key_H, Qt::NoModifier, QStringLiteral("h"));
        if (m_searchBar->cursorPosition() != 3) {
            qWarning("SELF_TEST_FAIL: 'h' motion expected 3, got %d", m_searchBar->cursorPosition());
            return 4;
        }
        sendKey(Qt::Key_X, Qt::NoModifier, QStringLiteral("x"));
        if (m_searchBar->text() != QStringLiteral("helo")) {
            qWarning("SELF_TEST_FAIL: 'x' delete expected 'helo', got '%s'", qPrintable(m_searchBar->text()));
            return 5;
        }
        sendKey(Qt::Key_U, Qt::NoModifier, QStringLiteral("u"));
        if (m_searchBar->text() != QStringLiteral("hello")) {
            qWarning("SELF_TEST_FAIL: 'u' undo expected 'hello', got '%s'", qPrintable(m_searchBar->text()));
            return 6;
        }
        // Test j/k list navigation in Normal mode
        const int row0 = m_rootView->currentIndex().row();
        sendKey(Qt::Key_J, Qt::NoModifier, QStringLiteral("j"));
        const int row1 = m_rootView->currentIndex().row();
        if (row1 <= row0) {
            qWarning("SELF_TEST_FAIL: 'j' navigation did not advance selection (%d -> %d)", row0, row1);
            return 7;
        }
        sendKey(Qt::Key_K, Qt::NoModifier, QStringLiteral("k"));
        if (m_rootView->currentIndex().row() != row0) {
            qWarning("SELF_TEST_FAIL: 'k' navigation did not return selection");
            return 8;
        }
        // Test ':' Ex overlay + typing 'c' completions + Esc back to Normal
        sendKey(Qt::Key_Colon, Qt::ShiftModifier, QStringLiteral(":"));
        if (!m_exOverlayActive || m_searchBar->text() != QLatin1String(":") || m_rootModel->rowCount() == 0) {
            qWarning("SELF_TEST_FAIL: ':' did not activate Ex overlay with items (rows=%d)", m_rootModel->rowCount());
            return 9;
        }
        sendKey(Qt::Key_C, Qt::NoModifier, QStringLiteral("c"));
        if (!m_exOverlayActive || m_searchBar->text() != QLatin1String(":c") || m_rootModel->rowCount() == 0) {
            qWarning("SELF_TEST_FAIL: ':c' lost Ex completions! active=%d text='%s' rows=%d",
                     int(m_exOverlayActive), qPrintable(m_searchBar->text()), m_rootModel->rowCount());
            return 15;
        }
        sendKey(Qt::Key_Escape);
        if (m_exOverlayActive || m_searchBar->text() != QLatin1String("hello")) {
            qWarning("SELF_TEST_FAIL: Esc from Ex overlay failed to restore state");
            return 10;
        }

        // Test saved & numbered Vim registers ("ayy, dd, "1p, "ap, :reg, and Esc)
        sendKey(Qt::Key_QuoteDbl, Qt::ShiftModifier, QStringLiteral("\""));
        sendKey(Qt::Key_A, Qt::NoModifier, QStringLiteral("a"));
        sendKey(Qt::Key_Y, Qt::NoModifier, QStringLiteral("y"));
        sendKey(Qt::Key_Y, Qt::NoModifier, QStringLiteral("y"));
        sendKey(Qt::Key_D, Qt::NoModifier, QStringLiteral("d"));
        sendKey(Qt::Key_D, Qt::NoModifier, QStringLiteral("d"));
        if (!m_searchBar->text().isEmpty()) {
            qWarning("SELF_TEST_FAIL: 'dd' expected empty search bar, got '%s'", qPrintable(m_searchBar->text()));
            return 39;
        }
        sendKey(Qt::Key_QuoteDbl, Qt::ShiftModifier, QStringLiteral("\""));
        sendKey(Qt::Key_1, Qt::NoModifier, QStringLiteral("1"));
        sendKey(Qt::Key_P, Qt::NoModifier, QStringLiteral("p"));
        if (m_searchBar->text() != QLatin1String("hello")) {
            qWarning("SELF_TEST_FAIL: '\"1p' expected 'hello', got '%s'", qPrintable(m_searchBar->text()));
            return 40;
        }
        sendKey(Qt::Key_D, Qt::NoModifier, QStringLiteral("d"));
        sendKey(Qt::Key_D, Qt::NoModifier, QStringLiteral("d"));
        sendKey(Qt::Key_QuoteDbl, Qt::ShiftModifier, QStringLiteral("\""));
        sendKey(Qt::Key_A, Qt::NoModifier, QStringLiteral("a"));
        sendKey(Qt::Key_P, Qt::NoModifier, QStringLiteral("p"));
        if (m_searchBar->text() != QLatin1String("hello")) {
            qWarning("SELF_TEST_FAIL: '\"ap' expected 'hello', got '%s'", qPrintable(m_searchBar->text()));
            return 41;
        }
        sendKey(Qt::Key_Colon, Qt::ShiftModifier, QStringLiteral(":"));
        sendKey(Qt::Key_R, Qt::NoModifier, QStringLiteral("r"));
        sendKey(Qt::Key_E, Qt::NoModifier, QStringLiteral("e"));
        sendKey(Qt::Key_G, Qt::NoModifier, QStringLiteral("g"));
        sendKey(Qt::Key_Return);
        QCoreApplication::processEvents();
        const KiteResultItem *reg0 = m_rootModel->itemAt(0);
        if (!m_exOverlayActive || m_rootModel->rowCount() == 0
            || !reg0 || !reg0->id.startsWith(QLatin1String("reg:"))) {
            qWarning("SELF_TEST_FAIL: ':reg' did not keep ex_registers visible (active=%d rows=%d mode=%s text='%s' id0='%s' title0='%s')",
                     int(m_exOverlayActive), m_rootModel->rowCount(), qPrintable(m_inputMode),
                     qPrintable(m_searchBar->text()),
                     reg0 ? qPrintable(reg0->id) : "", reg0 ? qPrintable(reg0->title) : "");
            return 42;
        }
        sendKey(Qt::Key_Escape);
        if (m_exOverlayActive || m_searchBar->text() != QLatin1String("hello")) {
            qWarning("SELF_TEST_FAIL: Esc from ':reg' did not restore state (active=%d text='%s')",
                     int(m_exOverlayActive), qPrintable(m_searchBar->text()));
            return 43;
        }

        // Test Clipboard '/' -> FilterMenu Vim navigation (j/k/G/gg/Return & Esc)
        pushStage(QStringLiteral("clipboard"), QString(), QString());
        if (m_stages.isEmpty() || m_stages.last().pluginId != QLatin1String("clipboard")) {
            qWarning("SELF_TEST_FAIL: failed to push clipboard stage");
            return 16;
        }
        // Ensure Normal mode in clipboard
        if (m_inputMode != QLatin1String("normal")) {
            sendKey(Qt::Key_Escape);
        }
        sendKey(Qt::Key_Slash, Qt::NoModifier, QStringLiteral("/"));
        if (!m_filterMenu || !m_filterMenu->isOpen()) {
            qWarning("SELF_TEST_FAIL: '/' in Normal mode did not open clipboard FilterMenu");
            return 17;
        }
        auto sendFilterKey = [this](int key, Qt::KeyboardModifiers mods = Qt::NoModifier) {
            QKeyEvent ev(QEvent::KeyPress, key, mods);
            return m_filterMenu->handleNavigationKey(&ev);
        };
        sendFilterKey(Qt::Key_J); // row 1 ("Text Only")
        if (m_filterMenu->highlightedRow() != 1) {
            qWarning("SELF_TEST_FAIL: FilterMenu 'j' expected row 1, got %d", m_filterMenu->highlightedRow());
            return 18;
        }
        sendFilterKey(Qt::Key_G, Qt::ShiftModifier); // 'G' -> last row (6)
        if (m_filterMenu->highlightedRow() != 6) {
            qWarning("SELF_TEST_FAIL: FilterMenu 'G' expected row 6, got %d", m_filterMenu->highlightedRow());
            return 19;
        }
        sendFilterKey(Qt::Key_G);
        sendFilterKey(Qt::Key_G); // 'gg' -> row 0
        if (m_filterMenu->highlightedRow() != 0) {
            qWarning("SELF_TEST_FAIL: FilterMenu 'gg' expected row 0, got %d", m_filterMenu->highlightedRow());
            return 20;
        }
        sendFilterKey(Qt::Key_J);
        sendFilterKey(Qt::Key_Return); // select index 1 ("Text Only")
        if (m_filterMenu->isOpen() || m_stages.last().clipFilterIdx != 1) {
            qWarning("SELF_TEST_FAIL: FilterMenu Return failed (open=%d idx=%d)",
                     int(m_filterMenu->isOpen()), m_stages.last().clipFilterIdx);
            return 21;
        }
        sendKey(Qt::Key_Slash, Qt::NoModifier, QStringLiteral("/"));
        if (!m_filterMenu->isOpen()) {
            qWarning("SELF_TEST_FAIL: second '/' did not reopen FilterMenu");
            return 22;
        }
        sendFilterKey(Qt::Key_Escape); // Esc closes FilterMenu without popping clipboard
        if (m_filterMenu->isOpen() || m_stages.last().pluginId != QLatin1String("clipboard")) {
            qWarning("SELF_TEST_FAIL: Esc from FilterMenu popped stage unexpectedly");
            return 23;
        }
        popStage();

        // Test built-in root prefix shortcuts (;, ?, ") from Vim Insert mode
        if (m_inputMode != QLatin1String("insert")) {
            sendKey(Qt::Key_I, Qt::NoModifier, QStringLiteral("i"));
        }
        for (const auto &pair : QVector<QPair<QString, QString>>{
                 {QStringLiteral(";"), QStringLiteral("clipboard")},
                 {QStringLiteral("?"), QStringLiteral("web")},
                 {QStringLiteral("\""), QStringLiteral("emoji")}}) {
            m_searchBar->setText(QString());
            handleSearchTextEdited(pair.first);
            if (m_stages.isEmpty() || m_stages.last().pluginId != pair.second) {
                qWarning("SELF_TEST_FAIL: prefix '%s' did not switch to '%s'",
                         qPrintable(pair.first), qPrintable(pair.second));
                return 33;
            }
            if (m_inputMode != QLatin1String("insert")) {
                qWarning("SELF_TEST_FAIL: prefix '%s' did not preserve Vim Insert mode (got '%s')",
                         qPrintable(pair.first), qPrintable(m_inputMode));
                return 34;
            }
            popStage();
        }
        if (m_inputMode != QLatin1String("normal")) {
            sendKey(Qt::Key_Escape);
        }
    }

    // 3. Stage Esc flow: push marketplace -> push mp_detail:vim -> Esc pops detail -> Esc pops marketplace -> Esc closes
    pushStage(QStringLiteral("marketplace"), QString(), QString());
    openTestMarketplaceDetail(QStringLiteral("vim"));
    if (m_stages.size() != 2 || !m_stages.last().pluginId.startsWith(QLatin1String("mp_detail:"))) {
        qWarning("SELF_TEST_FAIL: mp_detail stage stack unexpected");
        return 11;
    }
    for (auto *btn : m_marketplacePanel->findChildren<QPushButton *>()) {
        if (btn->text() == QLatin1String("Uninstall")) {
            qWarning("SELF_TEST_FAIL: Marketplace detail still shows Uninstall button");
            return 30;
        }
    }
    if (auto *le = m_marketplacePanel->findChild<QLineEdit *>()) {
        const QString orig = le->text();
        le->setText(orig + QStringLiteral("x"));
        if (!m_marketplacePanel->hasUnsavedChanges()) {
            qWarning("SELF_TEST_FAIL: Marketplace dirty state not detected");
            return 31;
        }
        QKeyEvent warnEsc(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
        keyPressEvent(&warnEsc);
        if (!m_confirmPopup || !m_confirmPopup->isOpen() || m_stages.size() != 2) {
            qWarning("SELF_TEST_FAIL: Leaving Marketplace with unsaved changes did not show ConfirmPopup");
            return 32;
        }
        QKeyEvent closeWarnEsc(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
        keyPressEvent(&closeWarnEsc);
        if (m_confirmPopup->isOpen() || m_stages.size() != 2) {
            qWarning("SELF_TEST_FAIL: Esc did not dismiss ConfirmPopup cleanly");
            return 33;
        }
        le->setText(orig);
    }
    // Simulate Esc directly from LauncherWindow::keyPressEvent when MarketplacePanel field has focus
    QKeyEvent escEv(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
    keyPressEvent(&escEv);
    if (m_stages.size() != 1 || m_stages.last().pluginId != QLatin1String("marketplace")) {
        qWarning("SELF_TEST_FAIL: Esc did not pop mp_detail back to marketplace");
        return 12;
    }
    sendKey(Qt::Key_Escape);
    if (!m_stages.isEmpty()) {
        qWarning("SELF_TEST_FAIL: Esc did not pop marketplace back to root (stages=%d)", int(m_stages.size()));
        return 13;
    }
    sendKey(Qt::Key_Escape);
    if (isVisible()) {
        qWarning("SELF_TEST_FAIL: Final Esc on root did not close window");
        return 14;
    }

    // 4. Dmenu ranking + FFI + window configure sanity check (including empty stdin)
    kite_core_set_dmenu_lines(m_core, "");
    if (kite_core_dmenu_count(m_core) != 0) {
        qWarning("SELF_TEST_FAIL: empty stdin expected 0 items, got %d", kite_core_dmenu_count(m_core));
        return 24;
    }
    kite_core_set_dmenu_lines(m_core, "Alpha\nBeta\nGamma\n");
    if (kite_core_dmenu_count(m_core) != 3) {
        qWarning("SELF_TEST_FAIL: kite_core_dmenu_count expected 3, got %d", kite_core_dmenu_count(m_core));
        return 25;
    }
    char *dmRaw = kite_core_dmenu_items_json(m_core, "gam");
    const auto dmItems = KiteResultItem::listFromJson(QByteArray(dmRaw));
    kite_string_free(dmRaw);
    if (dmItems.size() != 1 || dmItems.at(0).title != QLatin1String("Gamma") || dmItems.at(0).actionValue != QLatin1String("2")) {
        qWarning("SELF_TEST_FAIL: dmenu ranking unexpected (count=%d)", int(dmItems.size()));
        return 26;
    }
    configureDmenu(QStringLiteral("Pick item"), false, true, false, 4);
    handleSearchTextEdited(QStringLiteral("bet"));
    if (m_rootModel->rowCount() != 1 || !currentSelectedItem().has_value()
        || currentSelectedItem()->title != QLatin1String("Beta")) {
        qWarning("SELF_TEST_FAIL: dmenu filter expected Beta");
        return 27;
    }
    kite_core_set_dmenu_lines(m_core, "");
    configureDmenu(QStringLiteral("Passphrase"), false, false, true, 0);
    if (m_stack->isVisible() || m_rootModel->rowCount() != 0 || m_inputMode != QLatin1String("standard")) {
        qWarning("SELF_TEST_FAIL: password empty dmenu unexpected state (vis=%d rows=%d mode=%s)",
                 int(m_stack->isVisible()), m_rootModel->rowCount(), qPrintable(m_inputMode));
        return 28;
    }

    // 5. UTF-16 surrogate pair vs Unicode scalar cursor position check
    m_searchBar->entry()->setEchoMode(QLineEdit::Normal);
    m_searchBar->setText(QStringLiteral("\U0001F600" "a")); // "😀a" (3 UTF-16 units, 2 Unicode scalars)
    m_searchBar->applyInputState(QStringLiteral("insert"), QStringLiteral("caret"), 2, -1, -1);
    if (m_searchBar->entry()->cursorPosition() != 3 || m_searchBar->cursorPosition() != 2) {
        qWarning("SELF_TEST_FAIL: UTF-16/scalar cursor mismatch (utf16=%d scalar=%d)",
                 m_searchBar->entry()->cursorPosition(), m_searchBar->cursorPosition());
        return 29;
    }

    // 6. Redesigned MarkdownView parser, blocks, anchor jump, outline, and search check
    {
        ensureMarkdownView();
        const QString sampleMd = QStringLiteral(
            "# Guide Title\n\n"
            "Intro with `inline_code`, **bold**, _snake_case_var_, and [Jump](#details).\n\n"
            "## Details\n\n"
            "| Keys | Meaning |\n"
            "| --- | --- |\n"
            "| `Ctrl+K` | Open actions |\n\n"
            "```sh\necho \"hello\" --flag\n```\n\n"
            "> [!NOTE]\n> Callout body\n\n"
            "- [x] Done task\n"
            "- [ ] Pending task\n");
        m_markdownView->setMarkdownContent(sampleMd, QStringLiteral("vim"));
        if (m_markdownView->documentTitle() != QLatin1String("Guide Title")
            || m_markdownView->headingCount() != 2
            || m_markdownView->blockCount() < 6) {
            qWarning("SELF_TEST_FAIL: MarkdownView parse unexpected (title=%s headings=%d blocks=%d)",
                     qPrintable(m_markdownView->documentTitle()),
                     m_markdownView->headingCount(),
                     m_markdownView->blockCount());
            return 30;
        }
        if (!m_markdownView->scrollToAnchor(QStringLiteral("#details"))) {
            qWarning("SELF_TEST_FAIL: MarkdownView failed to resolve #details anchor");
            return 31;
        }
        m_markdownView->toggleOutline();
        if (!m_markdownView->isOutlineOpen()) {
            qWarning("SELF_TEST_FAIL: MarkdownView outline did not open");
            return 32;
        }
    }

    // 7. Generic Catalog surface config (strip inside fixed window bounds + restore on pop)
    {
        m_dmenuMode = false;
        m_stack->setVisible(true);
        setFixedSize(m_theme.winWidth, m_theme.winHeight);
        show();
        pushStage(QStringLiteral("wallpapers"), QString(), QString());
        const auto catObj = QJsonDocument::fromJson(
            R"({"layout":"strip","spacing":14,"show_search":false,"show_footer":false,"selection_style":"fill"})")
            .object();
        const KiteSurfaceConfig stripSurf = KiteSurfaceConfig::fromJson(catObj);
        m_stages.last().surface = stripSurf;
        applyStageSurface(stripSurf);
        if (m_searchBar->isVisible() || m_footerBar->isVisible()
            || width() != m_theme.winWidth || height() != m_theme.winHeight) {
            qWarning("SELF_TEST_FAIL: Catalog strip surface unexpected (visS=%d visF=%d w=%d h=%d)",
                     int(m_searchBar->isVisible()), int(m_footerBar->isVisible()), width(), height());
            return 35;
        }
        KiteResultItem singleCard;
        singleCard.id = QStringLiteral("plugin:wallpapers:only");
        singleCard.title = QStringLiteral("only.png");
        singleCard.actionType = QStringLiteral("plugin_action");
        presentResults({singleCard}, stripSurf, QString());
        m_stageView->doItemsLayout();
        const QRect singleRect = m_stageView->visualRect(m_stageModel->index(0, 0));
        const int cardCenterX = m_stageView->viewport()->mapTo(m_stageView, singleRect.center()).x();
        const int centerDelta = std::abs(cardCenterX - (m_stageView->width() / 2));
        if (centerDelta > 12) {
            qWarning("SELF_TEST_FAIL: Single strip card not centered (cardCenterX=%d viewCenterX=%d rect=%d..%d viewW=%d)",
                     cardCenterX, m_stageView->width() / 2, singleRect.x(), singleRect.right(), m_stageView->width());
            return 35;
        }
        popStage();
        if (!m_searchBar->isVisible() || width() != m_theme.winWidth || height() != m_theme.winHeight) {
            qWarning("SELF_TEST_FAIL: popStage failed to restore theme surface (visS=%d w=%d h=%d)",
                     int(m_searchBar->isVisible()), width(), height());
            return 36;
        }
    }

    // 8. Generic list_detail preview & NodeView form/inputs component rendering
    {
        ensureStagePage();
        KiteSurfaceConfig ldSurf;
        ldSurf.viewMode = ViewMode::ListDetail;
        KiteResultItem itemWithPreview;
        itemWithPreview.id = QStringLiteral("svc:api");
        itemWithPreview.title = QStringLiteral("api-gateway");
        itemWithPreview.subtitle = QStringLiteral("healthy");
        itemWithPreview.actionType = QStringLiteral("copy");
        itemWithPreview.actionValue = QStringLiteral("https://api.internal");
        itemWithPreview.preview = QJsonDocument::fromJson(
            R"({"type":"markdown","id":"p1","props":{"text":"## api-gateway\n\nRunning"}})")
            .object();
        m_detailPanel->setVisible(true);
        presentResults({itemWithPreview}, ldSurf, QString());
        m_detailPanel->showNode(itemWithPreview.preview);

        ensureNodeView();
        const QJsonArray formNodes = QJsonDocument::fromJson(
            R"([{"type":"form","id":"f1","props":{"title":"Demo","submit_text":"Go"},"children":[{"type":"text_input","id":"name","props":{"text":"alice"}},{"type":"select","id":"env","props":{"options":["dev","prod"],"value":"prod"}}]}])")
            .array();
        showNodeStage(formNodes, QStringLiteral("Form"));
        const QJsonObject collected = m_nodeView->collectInputs();
        if (m_nodeView->renderedNodeCount() < 3
            || collected.value(QStringLiteral("name")).toString() != QLatin1String("alice")
            || collected.value(QStringLiteral("env")).toString() != QLatin1String("prod")) {
            qWarning("SELF_TEST_FAIL: NodeView component rendering/input collection failed");
            return 38;
        }
    }
    return 0;
}

void LauncherWindow::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);
    const QRectF r = QRectF(rect()).adjusted(1.0, 1.0, -1.0, -1.0);
    QPainterPath path;
    path.addRoundedRect(r, m_theme.winRadius, m_theme.winRadius);
    p.fillPath(path, m_theme.panelBackground());
    p.setPen(QPen(m_theme.panelBorder(), 2.0));
    p.drawPath(path);
}

void LauncherWindow::showEvent(QShowEvent *ev)
{
    QWidget::showEvent(ev);
    m_blur.syncBlur(windowHandle(), m_theme.shouldBlur(), rect(), m_theme.winRadius);
}

void LauncherWindow::resizeEvent(QResizeEvent *ev)
{
    QWidget::resizeEvent(ev);
    m_blur.syncBlur(windowHandle(), m_theme.shouldBlur(), rect(), m_theme.winRadius);
    if (m_actionPalette && m_actionPalette->isOpen()) {
        m_actionPalette->repositionInParent();
    }
    if (m_filterMenu && m_filterMenu->isOpen()) {
        m_filterMenu->repositionInParent();
    }
    if (m_toastPopup && m_toastPopup->isVisible()) {
        m_toastPopup->repositionInParent();
    }
    if (m_confirmPopup && m_confirmPopup->isOpen()) {
        m_confirmPopup->repositionInParent();
    }
}

bool LauncherWindow::eventFilter(QObject *obj, QEvent *ev)
{
    if (ev->type() == QEvent::MouseButtonPress) {
        const bool palOpen = m_actionPalette && m_actionPalette->isOpen();
        const bool fltOpen = m_filterMenu && m_filterMenu->isOpen();
        if (palOpen || fltOpen) {
            auto *me = static_cast<QMouseEvent *>(ev);
            const QPoint localPos = mapFromGlobal(me->globalPosition().toPoint());
            if (palOpen && !m_actionPalette->geometry().contains(localPos)) {
                m_actionPalette->closeMenu();
            }
            if (fltOpen && !m_filterMenu->geometry().contains(localPos)) {
                const QPoint btnPos = m_searchBar->filterButton()->mapTo(this, QPoint(0, 0));
                const QRect btnRect(btnPos, m_searchBar->filterButton()->size());
                if (!btnRect.contains(localPos)) {
                    m_filterMenu->closeMenu();
                }
            }
        }
    }

    if (obj == m_markdownView && ev->type() == QEvent::KeyPress && !m_howtoOpenPid.isEmpty()) {
        return m_markdownView->handleReaderKey(static_cast<QKeyEvent *>(ev));
    }
    return QWidget::eventFilter(obj, ev);
}

void LauncherWindow::mousePressEvent(QMouseEvent *ev)
{
    if (m_actionPalette && m_actionPalette->isOpen() && !m_actionPalette->geometry().contains(ev->pos())) {
        m_actionPalette->closeMenu();
    }
    if (m_filterMenu && m_filterMenu->isOpen() && !m_filterMenu->geometry().contains(ev->pos())) {
        const QPoint btnPos = m_searchBar->filterButton()->mapTo(this, QPoint(0, 0));
        const QRect btnRect(btnPos, m_searchBar->filterButton()->size());
        if (!btnRect.contains(ev->pos())) {
            m_filterMenu->closeMenu();
        }
    }
    QWidget::mousePressEvent(ev);
}

void LauncherWindow::keyPressEvent(QKeyEvent *ev)
{
    const bool ctrl = ev->modifiers().testFlag(Qt::ControlModifier);
    if (ctrl && ev->key() == Qt::Key_K) {
        toggleActionMenu();
        return;
    }
    if (ev->key() == Qt::Key_Escape) {
        if (m_confirmPopup && m_confirmPopup->isOpen()) {
            m_confirmPopup->closePopup();
        } else if (m_actionPalette && m_actionPalette->isOpen()) {
            m_actionPalette->closeMenu();
        } else if (m_filterMenu && m_filterMenu->isOpen()) {
            m_filterMenu->closeMenu();
        } else if (m_exOverlayActive) {
            m_exOverlayActive = false;
            const auto restored = m_preExItems;
            const auto restoredMode = m_preExMode;
            m_preExItems.clear();
            presentResults(restored, restoredMode, QString());
        } else if (!m_howtoOpenPid.isEmpty()) {
            toggleHowto();
        } else if (!m_stages.isEmpty()) {
            requestPopStage();
        } else {
            close();
        }
        return;
    }
    if (!m_howtoOpenPid.isEmpty() && m_markdownView && m_markdownView->handleReaderKey(ev)) {
        return;
    }
    if (m_searchBar && !m_searchBar->isVisible() && m_howtoOpenPid.isEmpty() && handleSearchKey(ev)) {
        return;
    }
    QWidget::keyPressEvent(ev);
}
