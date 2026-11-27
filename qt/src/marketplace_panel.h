#pragma once

#include "kite_theme.h"
#include <QJsonObject>
#include <QScrollArea>
#include <QWidget>
#include <functional>

class MarketplacePanel : public QWidget {
    Q_OBJECT
public:
    explicit MarketplacePanel(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void showPluginJson(const QJsonObject &info);
    void showMessage(const QString &msg);

    const QJsonObject &currentInfo() const { return m_current; }

signals:
    void toggleEnabledRequested(const QString &pluginId, bool enabled);
    void installRequested(const QString &target);
    void updateRequested(const QString &pluginId);
    void uninstallRequested(const QString &pluginId);
    void refreshCatalogsRequested();
    void saveConfigRequested(const QString &pluginId, const QJsonObject &values, const QJsonObject &defaults);
    void resetConfigRequested(const QString &pluginId);
    void openConfigFileRequested();
    void escapePressed();

protected:
    bool eventFilter(QObject *obj, QEvent *ev) override;

private:
    void rebuildContent();
    void installEscFilterRecursively(QWidget *root);

    KiteTheme m_theme;
    QJsonObject m_current;
    bool m_showAdvanced = false;
    QWidget *m_root = nullptr;
};
