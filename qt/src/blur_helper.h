#pragma once

#include <QObject>
#include <QPointer>
#include <QRect>
#include <QRegion>
#include <QtWaylandClient/QWaylandClientExtensionTemplate>
#include <memory>
#include "qwayland-ext-background-effect-v1.h"

class QWindow;

class BackgroundEffectManager
    : public QWaylandClientExtensionTemplate<BackgroundEffectManager>,
      public QtWayland::ext_background_effect_manager_v1 {
    Q_OBJECT
public:
    BackgroundEffectManager();
    ~BackgroundEffectManager() override;

    bool supportsBlur() const { return !m_capsReceived || m_supportsBlur; }

signals:
    void capabilitiesChanged();

protected:
    void ext_background_effect_manager_v1_capabilities(uint32_t flags) override;

private:
    bool m_capsReceived = false;
    bool m_supportsBlur = true;
};

class WaylandBlurHelper : public QObject {
    Q_OBJECT
public:
    explicit WaylandBlurHelper(QObject *parent = nullptr);
    ~WaylandBlurHelper() override;

    void syncBlur(QWindow *window, bool enabled, const QRect &rect, int radius);
    void reset();

private:
    void applyPending();

    std::unique_ptr<BackgroundEffectManager> m_manager;
    std::unique_ptr<QtWayland::ext_background_effect_surface_v1> m_surface;
    QWindow *m_boundWindow = nullptr;
    bool m_lastEnabled = false;
    QRect m_lastRect;
    int m_lastRadius = -1;

    QPointer<QWindow> m_pendingWindow;
    bool m_hasPending = false;
    bool m_pendingEnabled = false;
    QRect m_pendingRect;
    int m_pendingRadius = 0;
};

QRegion roundedPanelRegion(const QRect &rect, int radius);
