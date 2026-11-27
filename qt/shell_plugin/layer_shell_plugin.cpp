#include "layer_shell_plugin.h"

#include <QGuiApplication>
#include <QWindow>
#include <QtWaylandClient/private/qwaylanddisplay_p.h>
#include <QtWaylandClient/private/qwaylandshellintegrationfactory_p.h>
#include <QtWaylandClient/private/qwaylandsurface_p.h>
#include <QtWaylandClient/private/qwaylandwindow_p.h>

KiteLayerShellSurface::KiteLayerShellSurface(
    struct ::zwlr_layer_surface_v1 *obj, QtWaylandClient::QWaylandWindow *window)
    : QtWaylandClient::QWaylandShellSurface(window),
      QtWayland::zwlr_layer_surface_v1(obj)
{
    set_anchor(0);
    set_exclusive_zone(0);
    set_keyboard_interactivity(keyboard_interactivity_exclusive);
    QSize initial = window->window() ? window->window()->size() : QSize(750, 520);
    if (initial.isEmpty()) {
        initial = QSize(750, 520);
    }
    m_sentSize = initial;
    set_size(uint32_t(initial.width()), uint32_t(initial.height()));
}

KiteLayerShellSurface::~KiteLayerShellSurface()
{
    if (isInitialized()) {
        destroy();
    }
}

void KiteLayerShellSurface::zwlr_layer_surface_v1_configure(
    uint32_t serial, uint32_t width, uint32_t height)
{
    m_pendingSerial = serial;
    m_pendingSize = QSize(int(width), int(height));
    m_hasPendingConfigure = true;
    if (!m_configured) {
        m_configured = true;
        applyConfigure();
    } else {
        applyConfigureWhenPossible();
    }
}

void KiteLayerShellSurface::zwlr_layer_surface_v1_closed()
{
    if (window() && window()->window()) {
        window()->window()->close();
    }
}

void KiteLayerShellSurface::applyConfigure()
{
    if (!m_hasPendingConfigure) {
        return;
    }
    m_hasPendingConfigure = false;
    ack_configure(m_pendingSerial);

    if (!m_pendingSize.isEmpty()) {
        m_inApplyConfigure = true;
        m_sentSize = m_pendingSize;
        resizeFromApplyConfigure(m_pendingSize);
        m_inApplyConfigure = false;
    }
    if (window()) {
        window()->updateExposure();
    }
}

void KiteLayerShellSurface::setWindowGeometry(const QRect &rect)
{
    setWindowSize(rect.size());
}

void KiteLayerShellSurface::setWindowSize(const QSize &size)
{
    if (m_inApplyConfigure || size == m_sentSize) {
        return;
    }
    if (size.width() > 0 && size.height() > 0 && isInitialized()) {
        m_sentSize = size;
        set_size(uint32_t(size.width()), uint32_t(size.height()));
    }
}

KiteLayerShellIntegration::KiteLayerShellIntegration()
    : QtWaylandClient::QWaylandShellIntegrationTemplate<KiteLayerShellIntegration>(4)
{
}

KiteLayerShellIntegration::~KiteLayerShellIntegration()
{
    if (isInitialized()) {
        destroy();
    }
}

bool KiteLayerShellIntegration::initialize(QtWaylandClient::QWaylandDisplay *display)
{
    m_display = display;
    return QtWaylandClient::QWaylandShellIntegrationTemplate<KiteLayerShellIntegration>::initialize(display);
}

static bool shouldUseXdgPopupShell(QtWaylandClient::QWaylandWindow *window)
{
    if (!window) return false;
    if (window->transientParent() != nullptr) return true;
    const QWindow *qw = window->window();
    if (!qw) return false;
    const Qt::WindowType wt = qw->type();
    return wt == Qt::Popup || wt == Qt::ToolTip || wt == Qt::SubWindow;
}

QtWaylandClient::QWaylandShellSurface *KiteLayerShellIntegration::createShellSurface(
    QtWaylandClient::QWaylandWindow *window)
{
    if (!window || !window->wlSurface() || !isInitialized()) {
        return nullptr;
    }
    if (shouldUseXdgPopupShell(window)) {
        if (!m_xdgFallback && m_display) {
            m_xdgFallback.reset(QtWaylandClient::QWaylandShellIntegrationFactory::create(
                QStringLiteral("xdg-shell"), m_display));
        }
        if (m_xdgFallback) {
            return m_xdgFallback->createShellSurface(window);
        }
        return nullptr;
    }
    const QString ns = QStringLiteral("kite-shell");
    auto *surf = get_layer_surface(window->wlSurface(), nullptr, layer_overlay, ns);
    if (!surf) {
        return nullptr;
    }
    return new KiteLayerShellSurface(surf, window);
}

void *KiteLayerShellIntegration::nativeResourceForWindow(const QByteArray &resource, QWindow *window)
{
    if (window) {
        const Qt::WindowType wt = window->type();
        if ((window->transientParent() != nullptr || wt == Qt::Popup || wt == Qt::ToolTip || wt == Qt::SubWindow)
            && m_xdgFallback) {
            return m_xdgFallback->nativeResourceForWindow(resource, window);
        }
    }
    return QtWaylandClient::QWaylandShellIntegrationTemplate<KiteLayerShellIntegration>::nativeResourceForWindow(
        resource, window);
}

QtWaylandClient::QWaylandShellIntegration *KiteLayerShellIntegrationPlugin::create(
    const QString &key, const QStringList &paramList)
{
    Q_UNUSED(paramList);
    if (key == QLatin1String("kite-layer-shell")) {
        return new KiteLayerShellIntegration();
    }
    return nullptr;
}
