#pragma once

#include "kite_theme.h"
#include <QColor>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFont>
#include <QFontDatabase>
#include <QHash>
#include <QIcon>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeyEvent>
#include <QRawFont>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QString>
#include <QVector>
#include <optional>

enum class ViewMode {
    List,
    ListDetail,
    EmojiGrid,
    GalleryGrid,
    GalleryStrip,
};

struct KiteSurfaceConfig {
    ViewMode viewMode = ViewMode::List;
    int columns = 0;
    int cardWidth = 0;
    int cardHeight = 0;
    int spacing = -1;
    bool showSearch = true;
    bool showFooter = true;
    QString selectionStyle;
    QString placeholder;
    QString emptyHint;

    bool isGrid() const {
        return viewMode == ViewMode::EmojiGrid
            || viewMode == ViewMode::GalleryGrid
            || viewMode == ViewMode::GalleryStrip;
    }

    static KiteSurfaceConfig fromJson(const QJsonObject &o)
    {
        KiteSurfaceConfig cfg;
        const QString lay = o.value(QStringLiteral("layout")).toString();
        if (lay == QLatin1String("emoji_grid")) cfg.viewMode = ViewMode::EmojiGrid;
        else if (lay == QLatin1String("grid")) cfg.viewMode = ViewMode::GalleryGrid;
        else if (lay == QLatin1String("strip")) cfg.viewMode = ViewMode::GalleryStrip;
        else if (lay == QLatin1String("list_detail")) cfg.viewMode = ViewMode::ListDetail;
        else cfg.viewMode = ViewMode::List;

        cfg.columns = std::max(0, o.value(QStringLiteral("columns")).toInt(0));
        cfg.cardWidth = std::max(0, o.value(QStringLiteral("card_width")).toInt(0));
        cfg.cardHeight = std::max(0, o.value(QStringLiteral("card_height")).toInt(0));
        if (o.contains(QStringLiteral("spacing")) && !o.value(QStringLiteral("spacing")).isNull()) {
            cfg.spacing = std::clamp(o.value(QStringLiteral("spacing")).toInt(-1), 0, 128);
        }

        if (o.contains(QStringLiteral("show_search")) && o.value(QStringLiteral("show_search")).isBool()) {
            cfg.showSearch = o.value(QStringLiteral("show_search")).toBool(true);
        }
        if (o.contains(QStringLiteral("show_footer")) && o.value(QStringLiteral("show_footer")).isBool()) {
            cfg.showFooter = o.value(QStringLiteral("show_footer")).toBool(true);
        }
        cfg.selectionStyle = o.value(QStringLiteral("selection_style")).toString();
        cfg.placeholder = o.value(QStringLiteral("placeholder")).toString();
        cfg.emptyHint = o.value(QStringLiteral("empty")).toString();
        return cfg;
    }

    bool operator==(const KiteSurfaceConfig &other) const = default;
};

struct KiteResultItem {
    QString id;
    QString title;
    QString subtitle;
    QString icon;
    QString glyph;
    QString keywords;
    QString expression;
    QString typeLabel;
    QString actionType;
    QString actionValue;
    bool isFavorite = false;
    bool isHeader = false;
    bool push = false;
    QJsonObject preview;

    static KiteResultItem fromJson(const QJsonObject &o)
    {
        KiteResultItem it;
        it.id = o.value(QStringLiteral("id")).toString();
        it.title = o.value(QStringLiteral("title")).toString();
        it.subtitle = o.value(QStringLiteral("subtitle")).toString();
        it.icon = o.value(QStringLiteral("icon")).toString();
        it.glyph = o.value(QStringLiteral("glyph")).toString();
        it.keywords = o.value(QStringLiteral("keywords")).toString();
        it.expression = o.value(QStringLiteral("expression")).toString();
        it.typeLabel = o.value(QStringLiteral("type_label")).toString();
        it.actionType = o.value(QStringLiteral("action_type")).toString();
        it.actionValue = o.value(QStringLiteral("action_value")).toString();
        it.isFavorite = o.value(QStringLiteral("is_favorite")).toBool(false);
        it.isHeader = o.value(QStringLiteral("is_header")).toBool(false);
        it.push = o.value(QStringLiteral("push")).toBool(false);
        if (o.value(QStringLiteral("preview")).isObject()) {
            it.preview = o.value(QStringLiteral("preview")).toObject();
        }
        return it;
    }

    QJsonObject toJson() const
    {
        QJsonObject o;
        o.insert(QStringLiteral("id"), id);
        o.insert(QStringLiteral("title"), title);
        o.insert(QStringLiteral("subtitle"), subtitle);
        o.insert(QStringLiteral("icon"), icon);
        o.insert(QStringLiteral("glyph"), glyph);
        o.insert(QStringLiteral("keywords"), keywords);
        o.insert(QStringLiteral("expression"), expression);
        o.insert(QStringLiteral("type_label"), typeLabel);
        o.insert(QStringLiteral("action_type"), actionType);
        o.insert(QStringLiteral("action_value"), actionValue);
        o.insert(QStringLiteral("is_favorite"), isFavorite);
        o.insert(QStringLiteral("is_header"), isHeader);
        o.insert(QStringLiteral("push"), push);
        if (!preview.isEmpty()) {
            o.insert(QStringLiteral("preview"), preview);
        }
        return o;
    }

    static QVector<KiteResultItem> listFromJson(const QByteArray &raw)
    {
        QVector<KiteResultItem> out;
        const auto doc = QJsonDocument::fromJson(raw);
        if (!doc.isArray()) {
            return out;
        }
        const auto arr = doc.array();
        out.reserve(arr.size());
        for (const auto &v : arr) {
            if (v.isObject()) {
                out.append(fromJson(v.toObject()));
            }
        }
        return out;
    }
};

struct KiteActionEntry {
    QString id;
    QString title;
    QString glyph;
    QStringList shortcuts;
    bool isSeparator = false;

    static KiteActionEntry separator()
    {
        KiteActionEntry e;
        e.isSeparator = true;
        return e;
    }
};

struct KitePluginMenuAction {
    QString id;
    QString title;
    QString glyph;
    QString shortcut;
    QString actionType;
    QString actionValue;
    bool push = false;

    static QVector<KitePluginMenuAction> listFromJsonArray(const QJsonArray &arr)
    {
        QVector<KitePluginMenuAction> out;
        out.reserve(arr.size());
        for (const auto &v : arr) {
            if (!v.isObject()) continue;
            const auto o = v.toObject();
            KitePluginMenuAction ma;
            ma.id = o.value(QStringLiteral("id")).toString();
            ma.title = o.value(QStringLiteral("title")).toString();
            ma.glyph = o.value(QStringLiteral("glyph")).toString();
            ma.shortcut = o.value(QStringLiteral("shortcut")).toString();
            ma.actionType = o.value(QStringLiteral("action_type")).toString();
            ma.push = o.value(QStringLiteral("push")).toBool(false);
            const auto av = o.value(QStringLiteral("action_value"));
            if (av.isString()) {
                ma.actionValue = av.toString();
            } else if (av.isObject()) {
                ma.actionValue = QString::fromUtf8(QJsonDocument(av.toObject()).toJson(QJsonDocument::Compact));
            } else if (av.isArray()) {
                ma.actionValue = QString::fromUtf8(QJsonDocument(av.toArray()).toJson(QJsonDocument::Compact));
            }
            out.append(std::move(ma));
        }
        return out;
    }
};

struct KiteStage {
    QString pluginId;
    QString placeholder;
    QString query;
    QString filesDir;
    KiteSurfaceConfig surface;
    QVector<KiteResultItem> items;
    QJsonArray nodes;
    QVector<KiteResultItem> clipAllItems;
    int clipFilterIdx = 0;
    int selectedRow = -1;
    QVector<KitePluginMenuAction> pluginActions;
    QStringList pluginFilters;
    int pluginFilterIdx = 0;
    bool staticSubStage = false;
};

namespace KiteUiUtil {

inline QString &configuredThemeNameRef()
{
    static QString theme = QStringLiteral("Adwaita");
    return theme;
}

inline QHash<QString, QString> &iconPathCache()
{
    static QHash<QString, QString> cache;
    return cache;
}

inline bool &iconCacheLoaded()
{
    static bool loaded = false;
    return loaded;
}

inline bool &iconCacheDirty()
{
    static bool dirty = false;
    return dirty;
}

inline QHash<QString, QIcon> &themedIconCache()
{
    static QHash<QString, QIcon> m;
    return m;
}

inline QString iconCacheFilePath()
{
    const QString cacheDir = QStandardPaths::writableLocation(QStandardPaths::GenericCacheLocation)
        + QStringLiteral("/kite");
    return cacheDir + QStringLiteral("/icon_paths_") + configuredThemeNameRef() + QStringLiteral(".json");
}

inline void loadIconCacheIfNeeded()
{
    if (iconCacheLoaded()) return;
    iconCacheLoaded() = true;
    QFile f(iconCacheFilePath());
    if (f.open(QIODevice::ReadOnly)) {
        const auto obj = QJsonDocument::fromJson(f.readAll()).object();
        for (auto it = obj.constBegin(); it != obj.constEnd(); ++it) {
            iconPathCache().insert(it.key(), it.value().toString());
        }
    }
}

inline void saveIconCacheIfDirty()
{
    if (!iconCacheDirty()) return;
    iconCacheDirty() = false;
    const QString path = iconCacheFilePath();
    QDir().mkpath(QFileInfo(path).path());
    QJsonObject obj;
    for (auto it = iconPathCache().constBegin(); it != iconPathCache().constEnd(); ++it) {
        obj.insert(it.key(), it.value());
    }
    QFile f(path);
    if (f.open(QIODevice::WriteOnly)) {
        f.write(QJsonDocument(obj).toJson(QJsonDocument::Compact));
    }
}

inline void configureIconTheme(const QString &themeName)
{
    if (!themeName.isEmpty() && configuredThemeNameRef() != themeName) {
        configuredThemeNameRef() = themeName;
        iconPathCache().clear();
        themedIconCache().clear();
        iconCacheLoaded() = false;
        iconCacheDirty() = false;
    }
    static bool pathsConfigured = false;
    if (!pathsConfigured) {
        pathsConfigured = true;
        QStringList searchPaths = QIcon::themeSearchPaths();
        const QString home = QDir::homePath();
        searchPaths.prepend(home + QStringLiteral("/.icons"));
        searchPaths.prepend(QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation) + QStringLiteral("/icons"));
        searchPaths.append(QStringLiteral("/usr/local/share/icons"));
        searchPaths.append(QStringLiteral("/usr/share/icons"));
        searchPaths.removeDuplicates();
        QIcon::setThemeSearchPaths(searchPaths);
        QIcon::setFallbackThemeName(QStringLiteral("Adwaita"));
    }
    if (!themeName.isEmpty() && QIcon::themeName() != themeName) {
        QIcon::setThemeName(themeName);
    }
}

inline QString findDirectThemeIcon(const QString &name)
{
    const QString home = QDir::homePath();
    const QString xdgData = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
    const QString t = configuredThemeNameRef();
    QStringList themeNames{t};
    if (t.endsWith(QLatin1String("-dark"))) {
        themeNames.append(t.left(t.size() - 5));
    }
    themeNames.append(QStringLiteral("hicolor"));

    const QStringList roots{
        home + QStringLiteral("/.icons"),
        xdgData + QStringLiteral("/icons"),
        QStringLiteral("/usr/local/share/icons"),
        QStringLiteral("/usr/share/icons"),
    };
    const QStringList subdirs{
        QStringLiteral("/apps/scalable/"),
        QStringLiteral("/apps/32/"),
        QStringLiteral("/apps/22/"),
        QStringLiteral("/scalable/apps/"),
        QStringLiteral("/48x48/apps/"),
        QStringLiteral("/32x32/apps/"),
        QStringLiteral("/64x64/apps/"),
        QStringLiteral("/categories/scalable/"),
        QStringLiteral("/places/scalable/"),
    };
    const QStringList exts{QStringLiteral(".svg"), QStringLiteral(".png")};

    for (const auto &tn : themeNames) {
        for (const auto &root : roots) {
            const QString base = root + QLatin1Char('/') + tn;
            if (!QFileInfo::exists(base)) continue;
            for (const auto &sub : subdirs) {
                for (const auto &ext : exts) {
                    const QString cand = base + sub + name + ext;
                    if (QFileInfo::exists(cand)) return cand;
                }
            }
        }
    }
    for (const auto &ext : exts) {
        const QString pix = QStringLiteral("/usr/share/pixmaps/") + name + ext;
        if (QFileInfo::exists(pix)) return pix;
    }
    return {};
}

inline QIcon themedIcon(const QString &name)
{
    auto &cache = themedIconCache();
    const QString key = name.isEmpty() ? QStringLiteral("application-x-executable") : name;
    auto it = cache.constFind(key);
    if (it != cache.constEnd()) {
        return *it;
    }

    if (key.startsWith(QLatin1Char('/'))) {
        QIcon ic(key);
        cache.insert(key, ic);
        return ic;
    }

    loadIconCacheIfNeeded();
    const QString cachedFile = iconPathCache().value(key);
    if (!cachedFile.isEmpty() && QFileInfo::exists(cachedFile)) {
        QIcon ic(cachedFile);
        cache.insert(key, ic);
        return ic;
    }

    const QString direct = findDirectThemeIcon(key);
    if (!direct.isEmpty()) {
        iconPathCache().insert(key, direct);
        iconCacheDirty() = true;
        QIcon ic(direct);
        cache.insert(key, ic);
        return ic;
    }

    QIcon ic = QIcon::fromTheme(key);
    if (ic.isNull()) {
        ic = QIcon::fromTheme(QStringLiteral("application-x-executable"));
    }
    cache.insert(key, ic);
    return ic;
}

inline QFont glyphFont(const QString &glyph, int pxSize)
{
    static QHash<QString, QString> familyCache;
    static const QStringList preferred = {
        QStringLiteral("JetBrainsMono Nerd Font Propo"),
        QStringLiteral("JetBrainsMono Nerd Font"),
        QStringLiteral("JetBrainsMono NF"),
        QStringLiteral("Symbols Nerd Font"),
        QStringLiteral("Noto Color Emoji"),
    };
    const QString cacheKey = glyph + QLatin1Char(':') + QString::number(pxSize);
    QString chosen = familyCache.value(cacheKey);
    if (chosen.isEmpty() && !glyph.isEmpty()) {
        const char32_t cp = glyph.toUcs4().value(0);
        for (const auto &cand : preferred) {
            QFont f(cand);
            f.setPixelSize(pxSize);
            QRawFont rf = QRawFont::fromFont(f);
            if (rf.isValid() && cp != 0 && rf.supportsCharacter(cp)) {
                chosen = f.family();
                break;
            }
        }
        if (chosen.isEmpty()) {
            const QStringList avail = QFontDatabase::families();
            for (const auto &f : avail) {
                if (!preferred.contains(f) && (f.contains(QStringLiteral("Nerd"), Qt::CaseInsensitive) || f.contains(QStringLiteral("Emoji"), Qt::CaseInsensitive))) {
                    QFont qf(f);
                    qf.setPixelSize(pxSize);
                    QRawFont rf = QRawFont::fromFont(qf);
                    if (rf.isValid() && cp != 0 && rf.supportsCharacter(cp)) {
                        chosen = f;
                        break;
                    }
                }
            }
        }
        if (chosen.isEmpty()) {
            chosen = QStringLiteral("JetBrainsMono Nerd Font");
        }
        familyCache.insert(cacheKey, chosen);
    }
    QFont f(chosen.isEmpty() ? QStringLiteral("JetBrainsMono Nerd Font") : chosen);
    f.setPixelSize(pxSize);
    return f;
}

inline std::optional<QColor> parseColorString(const QString &raw)
{
    const QString s = raw.trimmed();
    static const QRegularExpression hexRe(QStringLiteral("^#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$"));
    const auto m = hexRe.match(s);
    if (m.hasMatch()) {
        QColor c(QStringLiteral("#") + m.captured(1));
        if (!m.captured(2).isEmpty()) {
            bool ok = false;
            const int alpha = m.captured(2).toInt(&ok, 16);
            if (ok) c.setAlpha(alpha);
        }
        return c;
    }
    QColor c(s);
    if (c.isValid()) return c;
    return std::nullopt;
}

inline QString emptyHintForPlugin(const QString &pid)
{
    if (pid == QLatin1String("web")) return QStringLiteral("Type to search the web");
    if (pid == QLatin1String("math") || pid == QLatin1String("calculator")) return QStringLiteral("Type a calculation to begin");
    if (pid == QLatin1String("windows")) return QStringLiteral("No open windows");
    if (pid == QLatin1String("files")) return QStringLiteral("This folder is empty");
    if (pid == QLatin1String("clipboard")) return QStringLiteral("No clipboard items");
    if (pid == QLatin1String("emoji")) return QStringLiteral("No matching emoji");
    if (pid == QLatin1String("marketplace")) return QStringLiteral("No matching plugins");
    return QStringLiteral("No matching results");
}

inline QString placeholderForPlugin(const QString &pid)
{
    if (pid.startsWith(QLatin1String("mp_detail:"))) return QStringLiteral("Plugin details");
    if (pid == QLatin1String("clipboard")) return QStringLiteral("Search clipboard…");
    if (pid == QLatin1String("windows")) return QStringLiteral("Switch to window…");
    if (pid == QLatin1String("emoji")) return QStringLiteral("Search emoji…");
    if (pid == QLatin1String("files")) return QStringLiteral("Filter files…");
    if (pid == QLatin1String("math") || pid == QLatin1String("calculator")) return QStringLiteral("Type a calculation…");
    if (pid == QLatin1String("web")) return QStringLiteral("Search the web…");
    if (pid == QLatin1String("marketplace")) return QStringLiteral("Search plugins…");
    return QStringLiteral("Search ") + pid + QStringLiteral("…");
}

inline bool isModifierOnlyKey(int key)
{
    switch (key) {
    case Qt::Key_Shift:
    case Qt::Key_Control:
    case Qt::Key_Alt:
    case Qt::Key_AltGr:
    case Qt::Key_Meta:
    case Qt::Key_Super_L:
    case Qt::Key_Super_R:
    case Qt::Key_Hyper_L:
    case Qt::Key_Hyper_R:
    case Qt::Key_CapsLock:
    case Qt::Key_NumLock:
    case Qt::Key_ScrollLock:
        return true;
    default:
        return false;
    }
}

inline void extractKeySpec(QKeyEvent *ev, QString &outName, QString &outChar, QStringList &outMods, bool &outCtrl)
{
    outMods.clear();
    const auto mods = ev->modifiers();
    outCtrl = mods.testFlag(Qt::ControlModifier);
    const bool alt = mods.testFlag(Qt::AltModifier);
    const bool shift = mods.testFlag(Qt::ShiftModifier);
    if (outCtrl) outMods.append(QStringLiteral("ctrl"));
    if (alt) outMods.append(QStringLiteral("alt"));
    if (shift) outMods.append(QStringLiteral("shift"));

    const int k = ev->key();
    outChar.clear();
    const QString txt = ev->text();
    if (!txt.isEmpty() && !txt.at(0).isNull() && txt.at(0).unicode() >= 0x20) {
        outChar = txt.left(1);
    }

    switch (k) {
    case Qt::Key_Escape: outName = QStringLiteral("Escape"); break;
    case Qt::Key_Return:
    case Qt::Key_Enter: outName = QStringLiteral("Return"); break;
    case Qt::Key_Backspace: outName = QStringLiteral("BackSpace"); break;
    case Qt::Key_Delete: outName = QStringLiteral("Delete"); break;
    case Qt::Key_Tab: outName = QStringLiteral("Tab"); break;
    case Qt::Key_Backtab: outName = QStringLiteral("ISO_Left_Tab"); break;
    case Qt::Key_Up: outName = QStringLiteral("Up"); break;
    case Qt::Key_Down: outName = QStringLiteral("Down"); break;
    case Qt::Key_Left: outName = QStringLiteral("Left"); break;
    case Qt::Key_Right: outName = QStringLiteral("Right"); break;
    case Qt::Key_Home: outName = QStringLiteral("Home"); break;
    case Qt::Key_End: outName = QStringLiteral("End"); break;
    case Qt::Key_PageUp: outName = QStringLiteral("Page_Up"); break;
    case Qt::Key_PageDown: outName = QStringLiteral("Page_Down"); break;
    case Qt::Key_Space: outName = QStringLiteral("Space"); break;
    default:
        if ((outCtrl || alt) && k == Qt::Key_BracketLeft) {
            outName = QStringLiteral("[");
        } else if (k >= Qt::Key_A && k <= Qt::Key_Z && (outCtrl || alt || outChar.isEmpty())) {
            const QChar ch(QLatin1Char(shift ? ('A' + (k - Qt::Key_A)) : ('a' + (k - Qt::Key_A))));
            outName = QString(ch);
        } else if (!outChar.isEmpty()) {
            outName = outChar;
        } else {
            outName = QKeySequence(k).toString(QKeySequence::PortableText);
        }
        break;
    }
}

} // namespace KiteUiUtil
