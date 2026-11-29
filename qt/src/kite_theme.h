#pragma once

#include <QColor>
#include <QFont>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <algorithm>
#include <cmath>

struct KiteTheme {
    int winWidth = 750;
    int winHeight = 520;
    int winPadding = 8;
    int winRadius = 8;
    double winOpacity = 0.92;
    bool winBlur = true;

    QString sansFontFamily = QStringLiteral("Adwaita Sans");
    QString monoFontFamily = QStringLiteral("JetBrainsMono Nerd Font");

    int searchHeight = 72;
    int searchPadding = 18;
    QString searchFontFamily = QStringLiteral("JetBrainsMono Nerd Font");
    int searchFontSize = 20;
    QString searchPlaceholder = QStringLiteral("Search for apps and commands…");

    int rowHeight = 48;
    bool inlineLayout = true;
    int resPadding = 12;
    int resGap = 0;
    int resLimit = 60;
    QString resFontFamily = QStringLiteral("JetBrainsMono Nerd Font");
    int resFontSize = 16;

    QString iconTheme = QStringLiteral("Adwaita");
    int iconSize = 28;
    int searchIconSize = 20;

    bool footerVisible = true;
    int footerHeight = 46;

    QColor bg{QStringLiteral("#232428")};
    QColor searchBg{QStringLiteral("#2a2b30")};
    QColor selected{QStringLiteral("#373940")};
    QColor text{QStringLiteral("#f1f2f5")};
    QColor muted{QStringLiteral("#a1a4af")};
    QColor border{QStringLiteral("#41434b")};
    QColor accent{QStringLiteral("#8fb9ff")};

    int emojiColumns = 8;
    int emojiFontSize = 32;
    int webSuggestionFontSize = 16;

    double effectiveOpacity() const
    {
        return std::isfinite(winOpacity) ? std::clamp(winOpacity, 0.20, 1.0) : 0.92;
    }

    bool shouldBlur() const
    {
        return winBlur && effectiveOpacity() < 0.999;
    }

    QColor panelBackground() const
    {
        QColor c = bg;
        c.setAlphaF(effectiveOpacity());
        return c;
    }

    QColor panelBorder() const
    {
        QColor c = border;
        c.setAlphaF(std::clamp(effectiveOpacity() * 0.90 + 0.10, 0.30, 1.0));
        return c;
    }

    QColor popupBackground() const
    {
        QColor c = bg;
        c.setAlphaF(std::clamp(effectiveOpacity() + 0.05, 0.80, 1.0));
        return c;
    }

    static QColor withAlpha(QColor c, double alpha)
    {
        c.setAlphaF(std::clamp(alpha, 0.0, 1.0));
        return c;
    }

    static QFont pixelFont(const QString &family, int px, QFont::Weight weight = QFont::Normal)
    {
        QFont f(family);
        f.setPixelSize(std::max(8, px));
        f.setWeight(weight);
        return f;
    }

    static KiteTheme fromJson(const QByteArray &jsonBytes)
    {
        KiteTheme t;
        const auto doc = QJsonDocument::fromJson(jsonBytes);
        if (!doc.isObject()) {
            return t;
        }
        const QJsonObject root = doc.object();
        const QJsonObject w = root.value(QStringLiteral("window")).toObject();
        t.winWidth = w.value(QStringLiteral("width")).toInt(750);
        t.winHeight = w.value(QStringLiteral("height")).toInt(520);
        t.winPadding = w.value(QStringLiteral("padding")).toInt(8);
        t.winRadius = w.value(QStringLiteral("radius")).toInt(8);
        t.winOpacity = w.value(QStringLiteral("opacity")).toDouble(0.92);
        t.winBlur = w.value(QStringLiteral("blur")).toBool(true);

        const QJsonObject f = root.value(QStringLiteral("fonts")).toObject();
        t.sansFontFamily = f.value(QStringLiteral("sans")).toString(QStringLiteral("Adwaita Sans"));
        if (t.sansFontFamily.trimmed().isEmpty()) t.sansFontFamily = QStringLiteral("Adwaita Sans");
        t.monoFontFamily = f.value(QStringLiteral("mono")).toString(QStringLiteral("JetBrainsMono Nerd Font"));
        if (t.monoFontFamily.trimmed().isEmpty()) t.monoFontFamily = QStringLiteral("JetBrainsMono Nerd Font");

        const QJsonObject s = root.value(QStringLiteral("search")).toObject();
        t.searchHeight = s.value(QStringLiteral("height")).toInt(72);
        t.searchPadding = s.value(QStringLiteral("padding")).toInt(18);
        t.searchFontFamily = s.value(QStringLiteral("font_family")).toString(t.monoFontFamily);
        if (t.searchFontFamily.trimmed().isEmpty()) t.searchFontFamily = t.monoFontFamily;
        t.searchFontSize = s.value(QStringLiteral("font_size")).toInt(20);
        t.searchPlaceholder = s.value(QStringLiteral("placeholder")).toString(t.searchPlaceholder);

        const QJsonObject r = root.value(QStringLiteral("results")).toObject();
        t.rowHeight = r.value(QStringLiteral("row_height")).toInt(48);
        t.inlineLayout = r.value(QStringLiteral("layout")).toString(QStringLiteral("inline")) != QLatin1String("stacked");
        t.resPadding = r.value(QStringLiteral("padding")).toInt(12);
        t.resGap = r.value(QStringLiteral("gap")).toInt(0);
        t.resLimit = r.value(QStringLiteral("limit")).toInt(60);
        t.resFontFamily = r.value(QStringLiteral("font_family")).toString(t.monoFontFamily);
        if (t.resFontFamily.trimmed().isEmpty()) t.resFontFamily = t.monoFontFamily;
        t.resFontSize = r.value(QStringLiteral("font_size")).toInt(16);

        const QJsonObject ic = root.value(QStringLiteral("icons")).toObject();
        t.iconTheme = ic.value(QStringLiteral("theme")).toString(QStringLiteral("Adwaita"));
        t.iconSize = ic.value(QStringLiteral("size")).toInt(28);
        t.searchIconSize = ic.value(QStringLiteral("search_size")).toInt(20);

        const QJsonObject ft = root.value(QStringLiteral("footer")).toObject();
        t.footerVisible = ft.value(QStringLiteral("visible")).toBool(true);
        t.footerHeight = ft.value(QStringLiteral("height")).toInt(46);

        const QJsonObject c = root.value(QStringLiteral("colors")).toObject();
        auto parseColor = [&](const char *key, const QColor &fallback) {
            const QString sCol = c.value(QLatin1String(key)).toString();
            if (sCol.isEmpty()) return fallback;
            QColor qc(sCol);
            return qc.isValid() ? qc : fallback;
        };
        t.bg = parseColor("background", t.bg);
        t.searchBg = parseColor("search", t.searchBg);
        t.selected = parseColor("selected", t.selected);
        t.text = parseColor("text", t.text);
        t.muted = parseColor("muted", t.muted);
        t.border = parseColor("border", t.border);
        t.accent = parseColor("accent", t.accent);

        const QJsonObject em = root.value(QStringLiteral("emoji")).toObject();
        t.emojiColumns = std::max(1, em.value(QStringLiteral("columns")).toInt(8));
        t.emojiFontSize = std::max(12, em.value(QStringLiteral("font_size")).toInt(32));

        const QJsonObject wb = root.value(QStringLiteral("web")).toObject();
        t.webSuggestionFontSize = wb.value(QStringLiteral("suggestion_font_size")).toInt(16);
        return t;
    }
};
