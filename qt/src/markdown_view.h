#pragma once

#include "kite_theme.h"
#include <QTextBrowser>

class MarkdownView : public QTextBrowser {
    Q_OBJECT
public:
    explicit MarkdownView(const KiteTheme &theme, QWidget *parent = nullptr);
    void applyTheme(const KiteTheme &theme);
    void setMarkdownContent(const QString &md);
};
