#pragma once

#include "kite_theme.h"
#include "markdown_doc.h"

#include <QHash>
#include <QVector>
#include <QWidget>

class QKeyEvent;
class QLabel;
class QPushButton;
class QScrollArea;
class QVBoxLayout;
class QVariantAnimation;

class MarkdownView : public QWidget {
    Q_OBJECT
public:
    explicit MarkdownView(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void setMarkdownContent(const QString &md, const QString &docId = QString());

    void scrollByPixels(int deltaY);
    void scrollByPage(double fraction);
    void scrollToEdge(bool toBottom);
    bool handleReaderKey(QKeyEvent *ev);

    void toggleOutline();
    bool isOutlineOpen() const { return m_outlineOpen; }

    int headingCount() const { return m_headings.size(); }
    int blockCount() const { return m_doc.blocks.size(); }
    QString documentTitle() const { return m_doc.title; }
    bool scrollToAnchor(const QString &slug);

signals:
    void backRequested();
    void actionsRequested();
    void copiedText(const QString &preview);

protected:
    void resizeEvent(QResizeEvent *ev) override;

private:
    struct HeadingEntry {
        int level = 1;
        QString text;
        QString slug;
        QWidget *widget = nullptr;
    };

    void buildUi();
    void rebuildDocumentWidgets();
    void rebuildOutline();
    void updateCanvasMargins();
    void updateScrollProgress();
    void updateOutlineHighlight();
    void updateToolbarStyles();
    void smoothScrollTo(int targetY);
    void jumpSection(int delta);
    void handleLinkActivated(const QString &href);

    KiteTheme m_theme;
    QString m_rawMarkdown;
    QString m_docId;
    MdDocument m_doc;

    // Header bar
    QWidget *m_toolbar = nullptr;
    QPushButton *m_backBtn = nullptr;
    QLabel *m_contextLbl = nullptr;
    QLabel *m_sectionLbl = nullptr;
    QPushButton *m_outlineToggleBtn = nullptr;

    QWidget *m_progressBar = nullptr;
    double m_scrollRatio = 0.0;

    // Body: ScrollArea + collapsible Outline
    QWidget *m_bodyWrap = nullptr;
    QScrollArea *m_scrollArea = nullptr;
    QWidget *m_scrollCanvas = nullptr;
    QVBoxLayout *m_canvasLayout = nullptr;
    QWidget *m_docColumn = nullptr;
    QVBoxLayout *m_docLayout = nullptr;

    QWidget *m_outlinePanel = nullptr;
    QVBoxLayout *m_outlineLayout = nullptr;
    QVector<QPushButton *> m_outlineButtons;

    QVector<HeadingEntry> m_headings;
    QHash<QString, QWidget *> m_anchorMap;
    int m_activeHeadingIdx = -1;

    QVariantAnimation *m_scrollAnim = nullptr;
    bool m_outlineOpen = false;
    bool m_pendingG = false;
};
