#pragma once

#include "action_palette.h"
#include "blur_helper.h"
#include "detail_panel.h"
#include "filter_menu.h"
#include "footer_bar.h"
#include "kite_core.h"
#include "kite_models.h"
#include "kite_theme.h"
#include "markdown_view.h"
#include "marketplace_panel.h"
#include "node_view.h"
#include "popup_overlay.h"
#include "result_delegate.h"
#include "result_model.h"
#include "search_bar.h"

#include <QJsonArray>
#include <QLabel>
#include <QListView>
#include <QSplitter>
#include <QStackedWidget>
#include <QTimer>
#include <QWidget>

class KiteListView : public QListView {
public:
    using QListView::QListView;
    void setViewMargins(int left, int top, int right, int bottom) {
        setViewportMargins(left, top, right, bottom);
    }
};

class LauncherWindow : public QWidget {
    Q_OBJECT
public:
    explicit LauncherWindow(KiteCore *core, const KiteTheme &theme, QWidget *parent = nullptr);

    const KiteTheme &theme() const { return m_theme; }
    void configureDmenu(const QString &prompt, bool indexMode, bool onlyMatch, bool passwordMode, int lines = 0);
    bool dmenuAccepted() const { return m_dmenuAccepted; }
    void openTestPlugin(const QString &pluginId);
    void openTestActionMenu();
    void openTestMarketplaceDetail(const QString &pluginId);
    void openTestClipFilter();
    void openTestHowto(const QString &pluginId);
    void openTestQuery(const QString &query);
    int runSelfTest();

protected:
    bool eventFilter(QObject *obj, QEvent *ev) override;
    void paintEvent(QPaintEvent *ev) override;
    void showEvent(QShowEvent *ev) override;
    void resizeEvent(QResizeEvent *ev) override;
    void mousePressEvent(QMouseEvent *ev) override;
    void keyPressEvent(QKeyEvent *ev) override;

private slots:
    void handleSearchTextEdited(const QString &text);
    void handleBackAction();
    void handlePrimaryActivate();
    void handleSelectionChanged();
    void handleActionPaletteTriggered(const QString &actionId);
    void handleToggleModeClicked();
    void toggleActionMenu();
    void toggleHowto();

private:
    bool handleSearchKey(QKeyEvent *ev);
    void ensureStagePage();
    void ensureMarketplacePanel();
    void ensureMarkdownView();
    void ensureNodeView();
    void ensureActionPalette();
    void showNodeStage(const QJsonArray &nodes, const QString &placeholder);
    void dispatchPluginNodeEvent(
        const QString &pluginId,
        const QString &nodeId,
        const QString &eventName,
        const QJsonValue &value,
        const QJsonObject &inputs);
    void ensureFilterMenu();
    void ensureToastPopup();
    void ensureConfirmPopup();
    void toggleFilterMenu(bool forceOpen = false);
    void applyThemeToAll(const KiteTheme &next);
    void refreshRootList(const QString &query);
    void setListViewMode(QListView *view, ResultDelegate *del, const KiteSurfaceConfig &surface, int itemCount = 0);
    void applyStageSurface(const KiteSurfaceConfig &surface);
    void presentResults(const QVector<KiteResultItem> &items, const KiteSurfaceConfig &surface, const QString &emptyHint);
    void presentResults(const QVector<KiteResultItem> &items, ViewMode mode, const QString &emptyHint);
    void pushStage(const QString &pluginId, const QString &initialQuery, const QString &filesDir);
    void popStage();
    void requestPopStage();
    bool saveMarketplaceConfig(const QString &pid, const QJsonObject &values, const QJsonObject &defaults);
    void requestMarketplaceUninstall(const QString &pid, const QString &displayName);
    void runQueryForStage(const QString &pluginId, const QString &query, const QString &filesDir);
    void scheduleClipboardPreview();
    void applyClipboardFilter(int idx);
    void triggerClipboardAction(const QString &actionId);
    void applyPluginFilter(int idx);
    void activateItem(const KiteResultItem &item);
    void reloadMarketplace(const QString &reopenDetailId = QString());
    void moveSelection(int delta);
    void moveSelectionGridVertical(int delta);
    void movePage(double fraction);
    void jumpSelectionEdge(bool toBottom);
    void updateFooterSelection();
    void syncInputStageState();
    void applyInputKeyResponse(const QJsonObject &resp, bool updateText, const QString &typedOverride = QString());
    void executeInputActions(const QJsonArray &actions);
    void refreshMarketplaceRefresh();
    void showToast(const QString &title, const QString &body, bool isError = false);
    QListView *currentListView() const;
    ResultModel *currentModel() const;
    std::optional<KiteResultItem> currentSelectedItem() const;
    QString currentSummaryText() const;
    QString currentInputStageId() const;
    void focusActiveWidget();
    QString takeConfigJson() const;

    KiteCore *m_core = nullptr;
    KiteTheme m_theme;
    WaylandBlurHelper m_blur;

    SearchBar *m_searchBar = nullptr;
    QStackedWidget *m_stack = nullptr;

    // Page 0: Root list
    QWidget *m_rootPage = nullptr;
    QListView *m_rootView = nullptr;
    ResultModel *m_rootModel = nullptr;
    ResultDelegate *m_rootDelegate = nullptr;
    QLabel *m_rootEmptyLbl = nullptr;

    // Page 1: Stage list (+ optional DetailPanel split for clipboard)
    QWidget *m_stagePage = nullptr;
    QSplitter *m_stageSplitter = nullptr;
    QListView *m_stageView = nullptr;
    ResultModel *m_stageModel = nullptr;
    ResultDelegate *m_stageDelegate = nullptr;
    QLabel *m_stageEmptyLbl = nullptr;
    DetailPanel *m_detailPanel = nullptr;

    // Page 2: Marketplace detail
    MarketplacePanel *m_marketplacePanel = nullptr;

    // Page 3: HOWTO markdown viewer
    MarkdownView *m_markdownView = nullptr;

    // Page 4: Declarative plugin NodeView
    NodeView *m_nodeView = nullptr;

    FooterBar *m_footerBar = nullptr;
    ActionPalette *m_actionPalette = nullptr;
    FilterMenu *m_filterMenu = nullptr;
    ToastPopup *m_toastPopup = nullptr;
    ConfirmPopup *m_confirmPopup = nullptr;
    ThumbnailCache *m_thumbs = nullptr;

    QVector<KiteStage> m_stages;
    QJsonArray m_marketplaceCache;
    QString m_rootQuery;
    QString m_howtoOpenPid;
    QString m_inputMode = QStringLiteral("insert");
    bool m_suppressTextChange = false;
    bool m_exOverlayActive = false;
    bool m_dmenuMode = false;
    bool m_dmenuIndexMode = false;
    bool m_dmenuOnlyMatch = false;
    bool m_dmenuPassword = false;
    bool m_dmenuAccepted = false;
    QString m_dmenuPrompt;
    QVector<KiteResultItem> m_preExItems;
    ViewMode m_preExMode = ViewMode::List;

    quint64 m_queryGen = 0;
    quint64 m_previewGen = 0;
    QTimer *m_debounceTimer = nullptr;
    QTimer *m_previewTimer = nullptr;
    QTimer *m_watcherTimer = nullptr;
    QString m_pendingQuery;
};
