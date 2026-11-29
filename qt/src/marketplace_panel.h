#pragma once

#include "kite_theme.h"
#include <QJsonObject>
#include <QLabel>
#include <QScrollArea>
#include <QWidget>
#include <functional>
#include <utility>
#include <vector>

class MarketplacePanel : public QWidget {
    Q_OBJECT
public:
    explicit MarketplacePanel(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void showPluginJson(const QJsonObject &info);
    void showMessage(const QString &msg);

    const QJsonObject &currentInfo() const { return m_current; }
    bool hasUnsavedChanges() const;
    QJsonObject currentConfigValues() const;
    QJsonObject defaultConfigValues() const;
    void saveCurrentConfig();

signals:
    void toggleEnabledRequested(const QString &pluginId, bool enabled);
    void installRequested(const QString &target);
    void updateRequested(const QString &pluginId);
    void uninstallRequested(const QString &pluginId);
    void refreshCatalogsRequested();
    void saveConfigRequested(const QString &pluginId, const QJsonObject &values, const QJsonObject &defaults);
    void resetConfigRequested(const QString &pluginId);
    void openConfigFileRequested();
    void dirtyChanged(bool dirty);
    void escapePressed();

protected:
    bool eventFilter(QObject *obj, QEvent *ev) override;

private:
    void rebuildContent(bool preserveDraft = false);
    void updateDirtyBadge();
    void installEscFilterRecursively(QWidget *root);

    KiteTheme m_theme;
    QJsonObject m_current;
    QJsonObject m_baselineValues;
    QJsonObject m_draftValues;
    std::vector<std::pair<QString, std::function<QJsonValue()>>> m_readers;
    QLabel *m_unsavedBadge = nullptr;
    bool m_showAdvanced = false;
    QWidget *m_root = nullptr;
};
