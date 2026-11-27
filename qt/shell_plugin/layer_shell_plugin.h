#pragma once

#include <QtWaylandClient/private/qwaylandclientshellapi_p.h>
#include <memory>
#include "qwayland-wlr-layer-shell-unstable-v1.h"

class KiteLayerShellSurface : public QtWaylandClient::QWaylandShellSurface,
                              public QtWayland::zwlr_layer_surface_v1 {
    Q_OBJECT
public:
    KiteLayerShellSurface(struct ::zwlr_layer_surface_v1 *obj, QtWaylandClient::QWaylandWindow *window);
    ~KiteLayerShellSurface() override;

    bool isExposed() const override { return m_configured; }
    void applyConfigure() override;
    void setWindowGeometry(const QRect &rect) override;
    void setWindowSize(const QSize &size) override;
    bool requestActivate() override { return true; }
    bool requestActivateOnShow() override { return true; }

protected:
    void zwlr_layer_surface_v1_configure(uint32_t serial, uint32_t width, uint32_t height) override;
    void zwlr_layer_surface_v1_closed() override;

private:
    uint32_t m_pendingSerial = 0;
    QSize m_pendingSize;
    QSize m_sentSize;
    bool m_hasPendingConfigure = false;
    bool m_configured = false;
    bool m_inApplyConfigure = false;
};

class KiteLayerShellIntegration
    : public QtWaylandClient::QWaylandShellIntegrationTemplate<KiteLayerShellIntegration>,
      public QtWayland::zwlr_layer_shell_v1 {
public:
    KiteLayerShellIntegration();
    ~KiteLayerShellIntegration() override;

    bool initialize(QtWaylandClient::QWaylandDisplay *display) override;
    QtWaylandClient::QWaylandShellSurface *createShellSurface(
        QtWaylandClient::QWaylandWindow *window) override;
    void *nativeResourceForWindow(const QByteArray &resource, QWindow *window) override;

private:
    QtWaylandClient::QWaylandDisplay *m_display = nullptr;
    std::unique_ptr<QtWaylandClient::QWaylandShellIntegration> m_xdgFallback;
};

class KiteLayerShellIntegrationPlugin : public QtWaylandClient::QWaylandShellIntegrationPlugin {
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QWaylandShellIntegrationFactoryInterface_iid FILE "kite-layer-shell.json")
public:
    QtWaylandClient::QWaylandShellIntegration *create(
        const QString &key, const QStringList &paramList) override;
};
