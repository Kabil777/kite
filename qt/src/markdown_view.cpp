#include "markdown_view.h"

#include <QScrollBar>
#include <QTextDocument>

MarkdownView::MarkdownView(const KiteTheme &theme, QWidget *parent)
    : QTextBrowser(parent)
{
    setFrameShape(QFrame::NoFrame);
    setOpenExternalLinks(true);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    applyTheme(theme);
}

void MarkdownView::applyTheme(const KiteTheme &theme)
{
    setFont(KiteTheme::pixelFont(theme.resFontFamily, 14, QFont::Normal));
    viewport()->setAutoFillBackground(false);
    setStyleSheet(QStringLiteral(
        "QTextBrowser { background: transparent; color: %1; padding: 14px 20px; border: none; }"
        "QScrollBar:vertical { width: 6px; background: transparent; }"
        "QScrollBar::handle:vertical { background: %2; border-radius: 3px; }")
                      .arg(theme.text.name(), KiteTheme::withAlpha(theme.text, 0.18).name(QColor::HexArgb)));
    document()->setDefaultStyleSheet(
        QStringLiteral("a { color: %1; } code, pre { background-color: %2; padding: 2px 4px; border-radius: 4px; }")
            .arg(theme.accent.name(), KiteTheme::withAlpha(theme.text, 0.08).name(QColor::HexArgb)));
}

void MarkdownView::setMarkdownContent(const QString &md)
{
    setMarkdown(md);
    verticalScrollBar()->setValue(0);
}
