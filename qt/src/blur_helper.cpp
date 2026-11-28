#include "blur_helper.h"

#include <QtWaylandClient/private/qwaylanddisplay_p.h>
#include <QtWaylandClient/private/qwaylandwindow_p.h>
#include <QWindow>
#include <cmath>

BackgroundEffectManager::BackgroundEffectManager()
    : QWaylandClientExtensionTemplate<BackgroundEffectManager>(1)
{
    initialize();
}

BackgroundEffectManager::~BackgroundEffectManager()
{
    if (isInitialized()) {
        destroy();
    }
}

void BackgroundEffectManager::ext_background_effect_manager_v1_capabilities(uint32_t flags)
{
    const bool nextBlur = (flags & capability_blur) != 0;
    const bool changed = !m_capsReceived || (m_supportsBlur != nextBlur);
    m_capsReceived = true;
    m_supportsBlur = nextBlur;
    if (changed) {
        emit capabilitiesChanged();
    }
}

QRegion roundedPanelRegion(const QRect &rect, int radius)
{
    if (rect.width() <= 0 || rect.height() <= 0) {
        return {};
    }
    const int r = qBound(0, radius, qMin(rect.width() / 2, rect.height() / 2));
    if (r == 0) {
        return QRegion(rect);
    }

    QRegion region;
    const double rF = double(r);
    const double rSq = rF * rF;

    auto rowInset = [&](int row) -> int {
        const double dy = rF - (double(row) + 0.5);
        const double dx = std::sqrt(std::max(0.0, rSq - dy * dy));
        return qBound(0, int(std::ceil(rF - dx)), r);
    };

    for (int row = 0; row < r; ++row) {
        const int inset = rowInset(row);
        const int w = rect.width() - 2 * inset;
        if (w > 0) {
            region += QRect(rect.x() + inset, rect.y() + row, w, 1);
        }
    }

    const int midH = rect.height() - 2 * r;
    if (midH > 0) {
        region += QRect(rect.x(), rect.y() + r, rect.width(), midH);
    }

    for (int offset = 0; offset < r; ++offset) {
        const int inset = rowInset(r - 1 - offset);
        const int w = rect.width() - 2 * inset;
        if (w > 0) {
            region += QRect(rect.x() + inset, rect.y() + r + midH + offset, w, 1);
        }
    }
    return region;
}

WaylandBlurHelper::WaylandBlurHelper(QObject *parent)
    : QObject(parent)
{
}

WaylandBlurHelper::~WaylandBlurHelper()
{
    reset();
}

void WaylandBlurHelper::reset()
{
    if (m_surface && m_surface->isInitialized()) {
        m_surface->destroy();
    }
    m_surface.reset();
    m_boundWindow = nullptr;
    m_lastEnabled = false;
    m_lastRect = QRect();
    m_lastRadius = -1;
}

void WaylandBlurHelper::applyPending()
{
    if (!m_hasPending || !m_pendingWindow) {
        return;
    }
    syncBlur(m_pendingWindow.data(), m_pendingEnabled, m_pendingRect, m_pendingRadius);
}

void WaylandBlurHelper::syncBlur(QWindow *window, bool enabled, const QRect &rect, int radius)
{
    if (!window) {
        return;
    }
    m_pendingWindow = window;
    m_hasPending = true;
    m_pendingEnabled = enabled;
    m_pendingRect = rect;
    m_pendingRadius = radius;

    auto *wlWin = dynamic_cast<QtWaylandClient::QWaylandWindow *>(window->handle());
    if (!wlWin || !wlWin->wlSurface() || !wlWin->display()) {
        return;
    }
    if (!m_manager) {
        m_manager = std::make_unique<BackgroundEffectManager>();
        connect(m_manager.get(), &QWaylandClientExtension::activeChanged, this, &WaylandBlurHelper::applyPending);
        connect(m_manager.get(), &BackgroundEffectManager::capabilitiesChanged, this, &WaylandBlurHelper::applyPending);
    }
    if (!m_manager->isActive()) {
        return;
    }

    const bool effectiveEnabled = enabled && m_manager->supportsBlur();

    if (m_boundWindow != window) {
        reset();
        m_boundWindow = window;
    }

    if (m_lastEnabled == effectiveEnabled && m_lastRect == rect && m_lastRadius == radius) {
        return;
    }

    if (effectiveEnabled) {
        if (!m_surface) {
            auto *obj = m_manager->get_background_effect(wlWin->wlSurface());
            if (!obj) {
                return;
            }
            m_surface = std::make_unique<QtWayland::ext_background_effect_surface_v1>(obj);
        }
        const QRegion qreg = roundedPanelRegion(rect, radius);
        struct ::wl_region *wlReg = wlWin->display()->createRegion(qreg);
        m_surface->set_blur_region(wlReg);
        if (wlReg) {
            wl_region_destroy(wlReg);
        }
    } else if (m_surface && m_surface->isInitialized()) {
        m_surface->set_blur_region(nullptr);
    }

    m_lastEnabled = effectiveEnabled;
    m_lastRect = rect;
    m_lastRadius = radius;
    if (window->isExposed()) {
        window->requestUpdate();
    }
}
