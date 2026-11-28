#pragma once

#include "kite_theme.h"
#include <QColor>
#include <QString>
#include <QStringList>
#include <QVector>

struct MdListItem {
    int indent = 0;
    bool ordered = false;
    int number = 1;
    int taskState = -1; // -1 = none, 0 = unchecked, 1 = checked
    QString text;
};

struct MdTable {
    enum class Align {
        Left,
        Center,
        Right,
    };
    QStringList headers;
    QVector<Align> alignments;
    QVector<QStringList> rows;
};

struct MdBlock {
    enum class Kind {
        Heading,
        Paragraph,
        CodeBlock,
        Blockquote,
        List,
        Table,
        HorizontalRule,
    };

    enum class Callout {
        None,
        Note,
        Tip,
        Important,
        Warning,
        Caution,
    };

    Kind kind = Kind::Paragraph;
    int level = 1;
    QString text;
    QString slug;
    QString lang;
    Callout callout = Callout::None;
    QVector<MdListItem> listItems;
    MdTable table;
};

struct MdDocument {
    QString title;
    QVector<MdBlock> blocks;
};

struct MdInlineSpan {
    enum class Kind {
        Text,
        Code,
        Bold,
        Italic,
        Strike,
        Link,
    };
    Kind kind = Kind::Text;
    QString text;
    QString href;
    QVector<MdInlineSpan> children;
};

namespace KiteMarkdown {

QString slugify(const QString &heading);
MdDocument parse(const QString &markdown);
QVector<MdInlineSpan> parseInlineSpans(const QString &raw);
QString inlinePlainText(const QString &raw);
QString escapeHtmlText(const QString &s);
QString codeToHtml(const QString &code, const QString &lang, const KiteTheme &theme);

} // namespace KiteMarkdown
