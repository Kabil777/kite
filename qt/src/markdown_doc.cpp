#include "markdown_doc.h"

#include <QHash>
#include <algorithm>
#include <cstring>

namespace {

bool isHorizontalRuleLine(const QString &trimmed)
{
    if (trimmed.size() < 3) return false;
    const QChar ch = trimmed.at(0);
    if (ch != QLatin1Char('-') && ch != QLatin1Char('*') && ch != QLatin1Char('_')) return false;
    int count = 0;
    for (const QChar c : trimmed) {
        if (c == ch) {
            ++count;
        } else if (!c.isSpace()) {
            return false;
        }
    }
    return count >= 3;
}

int parseHeadingLevel(const QString &trimmed, QString &titleOut)
{
    int lvl = 0;
    while (lvl < trimmed.size() && lvl < 6 && trimmed.at(lvl) == QLatin1Char('#')) {
        ++lvl;
    }
    if (lvl == 0 || lvl > 6 || lvl >= trimmed.size() || !trimmed.at(lvl).isSpace()) {
        return 0;
    }
    QString rest = trimmed.mid(lvl).trimmed();
    while (rest.endsWith(QLatin1Char('#')) && rest.size() > 1 && rest.at(rest.size() - 2).isSpace()) {
        rest.chop(1);
        rest = rest.trimmed();
    }
    titleOut = rest;
    return std::min(lvl, 4);
}

bool isTableRowLine(const QString &trimmed)
{
    if (!trimmed.startsWith(QLatin1Char('|'))) return false;
    return trimmed.indexOf(QLatin1Char('|'), 1) > 0;
}

QStringList splitTableRow(const QString &trimmed)
{
    QString inner = trimmed;
    if (inner.startsWith(QLatin1Char('|'))) inner = inner.mid(1);
    if (inner.endsWith(QLatin1Char('|')) && !inner.endsWith(QLatin1String("\\|"))) {
        inner.chop(1);
    }
    QStringList cells;
    QString cur;
    bool inCode = false;
    for (int i = 0; i < inner.size(); ++i) {
        const QChar c = inner.at(i);
        if (c == QLatin1Char('\\') && i + 1 < inner.size()) {
            cur += inner.at(i + 1);
            ++i;
            continue;
        }
        if (c == QLatin1Char('`')) {
            inCode = !inCode;
            cur += c;
            continue;
        }
        if (c == QLatin1Char('|') && !inCode) {
            cells.append(cur.trimmed());
            cur.clear();
            continue;
        }
        cur += c;
    }
    cells.append(cur.trimmed());
    return cells;
}

bool parseTableSeparatorLine(const QString &trimmed, QVector<MdTable::Align> &alignsOut)
{
    if (!isTableRowLine(trimmed)) return false;
    const QStringList cells = splitTableRow(trimmed);
    if (cells.isEmpty()) return false;
    alignsOut.clear();
    for (const QString &cell : cells) {
        if (cell.isEmpty()) return false;
        const bool leftColon = cell.startsWith(QLatin1Char(':'));
        const bool rightColon = cell.endsWith(QLatin1Char(':'));
        int dashes = 0;
        for (int i = 0; i < cell.size(); ++i) {
            const QChar c = cell.at(i);
            if (c == QLatin1Char('-')) {
                ++dashes;
            } else if (c == QLatin1Char(':') && (i == 0 || i == cell.size() - 1)) {
                continue;
            } else {
                return false;
            }
        }
        if (dashes < 1) return false;
        if (leftColon && rightColon) alignsOut.append(MdTable::Align::Center);
        else if (rightColon) alignsOut.append(MdTable::Align::Right);
        else alignsOut.append(MdTable::Align::Left);
    }
    return true;
}

bool parseListLine(const QString &rawLine, MdListItem &itemOut)
{
    int spaces = 0;
    while (spaces < rawLine.size() && (rawLine.at(spaces) == QLatin1Char(' ') || rawLine.at(spaces) == QLatin1Char('\t'))) {
        ++spaces;
    }
    const QString rest = rawLine.mid(spaces);
    if (rest.isEmpty()) return false;

    int indent = spaces / 2;
    bool ordered = false;
    int number = 1;
    QString body;

    if (rest.startsWith(QLatin1String("- ")) || rest.startsWith(QLatin1String("* ")) || rest.startsWith(QLatin1String("+ "))) {
        ordered = false;
        body = rest.mid(2).trimmed();
    } else {
        int d = 0;
        while (d < rest.size() && d < 6 && rest.at(d).isDigit()) ++d;
        if (d > 0 && d + 1 < rest.size() && (rest.at(d) == QLatin1Char('.') || rest.at(d) == QLatin1Char(')')) && rest.at(d + 1).isSpace()) {
            ordered = true;
            number = rest.left(d).toInt();
            body = rest.mid(d + 2).trimmed();
        } else {
            return false;
        }
    }

    int taskState = -1;
    if (body.startsWith(QLatin1String("[ ] "))) {
        taskState = 0;
        body = body.mid(4).trimmed();
    } else if (body.startsWith(QLatin1String("[x] ")) || body.startsWith(QLatin1String("[X] "))) {
        taskState = 1;
        body = body.mid(4).trimmed();
    }

    itemOut.indent = indent;
    itemOut.ordered = ordered;
    itemOut.number = number;
    itemOut.taskState = taskState;
    itemOut.text = body;
    return true;
}

bool isBoundaryChar(const QString &s, int idx)
{
    if (idx < 0 || idx >= s.size()) return true;
    return !s.at(idx).isLetterOrNumber();
}

int findClosingDelimiter(const QString &s, int start, const QString &delim, bool requireBoundary = false)
{
    const int dLen = delim.size();
    for (int i = start; i <= s.size() - dLen; ++i) {
        if (s.at(i) == QLatin1Char('\\')) {
            ++i;
            continue;
        }
        if (s.mid(i, dLen) == delim) {
            if (i == start) continue;
            if (s.at(i - 1).isSpace()) continue;
            if (requireBoundary && !isBoundaryChar(s, i + dLen)) continue;
            return i;
        }
    }
    return -1;
}

void collectPlainFromSpans(const QVector<MdInlineSpan> &spans, QString &out)
{
    for (const auto &sp : spans) {
        if (sp.kind == MdInlineSpan::Kind::Text || sp.kind == MdInlineSpan::Kind::Code) {
            out += sp.text;
        } else {
            collectPlainFromSpans(sp.children, out);
        }
    }
}

QColor syntaxColor(const KiteTheme &theme, const char *role)
{
    const bool dark = theme.bg.lightnessF() < 0.5;
    if (std::strcmp(role, "comment") == 0) {
        return KiteTheme::withAlpha(theme.muted, 0.85);
    }
    if (std::strcmp(role, "string") == 0) {
        return dark ? QColor(QStringLiteral("#a6da95")) : QColor(QStringLiteral("#2e7d32"));
    }
    if (std::strcmp(role, "keyword") == 0) {
        return theme.accent;
    }
    if (std::strcmp(role, "flag") == 0) {
        return dark ? QColor(QStringLiteral("#eed49f")) : QColor(QStringLiteral("#9c6500"));
    }
    if (std::strcmp(role, "var") == 0) {
        return dark ? QColor(QStringLiteral("#f5a97f")) : QColor(QStringLiteral("#b44c1e"));
    }
    if (std::strcmp(role, "number") == 0) {
        return dark ? QColor(QStringLiteral("#c6a0f6")) : QColor(QStringLiteral("#6b3fa0"));
    }
    return theme.text;
}

QString highlightCodeLine(
    const QString &line,
    const QString &langLow,
    const KiteTheme &theme)
{
    const bool isShell = (langLow == QLatin1String("sh") || langLow == QLatin1String("bash") ||
                          langLow == QLatin1String("zsh") || langLow == QLatin1String("shell") ||
                          langLow == QLatin1String("console"));
    const bool isYaml = (langLow == QLatin1String("yaml") || langLow == QLatin1String("yml") ||
                         langLow == QLatin1String("toml"));
    const bool isJson = (langLow == QLatin1String("json") || langLow == QLatin1String("jsonc"));
    const bool isCode = isShell || isYaml || isJson ||
                        langLow == QLatin1String("py") || langLow == QLatin1String("python") ||
                        langLow == QLatin1String("rs") || langLow == QLatin1String("rust") ||
                        langLow == QLatin1String("js") || langLow == QLatin1String("ts") ||
                        langLow == QLatin1String("cpp") || langLow == QLatin1String("c");

    if (!isCode) {
        return KiteMarkdown::escapeHtmlText(line);
    }

    auto spanCol = [&](const QString &txt, const QColor &col, bool bold = false) {
        return QStringLiteral("<span style=\"color:%1;%2\">%3</span>")
            .arg(col.name(QColor::HexArgb),
                 bold ? QStringLiteral("font-weight:600;") : QString(),
                 KiteMarkdown::escapeHtmlText(txt));
    };

    const QString trimmed = line.trimmed();
    if ((isShell || isYaml || langLow == QLatin1String("py") || langLow == QLatin1String("python")) &&
        trimmed.startsWith(QLatin1Char('#'))) {
        return spanCol(line, syntaxColor(theme, "comment"));
    }
    if ((langLow == QLatin1String("rs") || langLow == QLatin1String("rust") ||
         langLow == QLatin1String("js") || langLow == QLatin1String("ts") ||
         langLow == QLatin1String("cpp") || langLow == QLatin1String("c")) &&
        trimmed.startsWith(QLatin1String("//"))) {
        return spanCol(line, syntaxColor(theme, "comment"));
    }

    QString out;
    int i = 0;
    const int n = line.size();
    bool lineStartToken = true;

    while (i < n) {
        const QChar ch = line.at(i);

        if ((isShell || isYaml || langLow == QLatin1String("py") || langLow == QLatin1String("python")) &&
            ch == QLatin1Char('#') && (i == 0 || line.at(i - 1).isSpace())) {
            out += spanCol(line.mid(i), syntaxColor(theme, "comment"));
            break;
        }

        if (ch == QLatin1Char('"') || ch == QLatin1Char('\'')) {
            int j = i + 1;
            while (j < n) {
                if (line.at(j) == QLatin1Char('\\') && ch == QLatin1Char('"') && j + 1 < n) {
                    j += 2;
                    continue;
                }
                if (line.at(j) == ch) {
                    ++j;
                    break;
                }
                ++j;
            }
            out += spanCol(line.mid(i, j - i), syntaxColor(theme, "string"));
            i = j;
            lineStartToken = false;
            continue;
        }

        if (isShell && ch == QLatin1Char('$') && i + 1 < n) {
            int j = i + 1;
            if (line.at(j) == QLatin1Char('{')) {
                const int close = line.indexOf(QLatin1Char('}'), j + 1);
                j = (close > 0) ? (close + 1) : n;
            } else {
                while (j < n && (line.at(j).isLetterOrNumber() || line.at(j) == QLatin1Char('_'))) ++j;
            }
            out += spanCol(line.mid(i, j - i), syntaxColor(theme, "var"));
            i = j;
            lineStartToken = false;
            continue;
        }

        if (isShell && ch == QLatin1Char('-') && (i == 0 || line.at(i - 1).isSpace()) &&
            i + 1 < n && (line.at(i + 1).isLetterOrNumber() || line.at(i + 1) == QLatin1Char('-'))) {
            int j = i;
            while (j < n && !line.at(j).isSpace()) ++j;
            out += spanCol(line.mid(i, j - i), syntaxColor(theme, "flag"));
            i = j;
            lineStartToken = false;
            continue;
        }

        if (isYaml && lineStartToken && !ch.isSpace()) {
            const int colon = line.indexOf(QLatin1Char(':'), i);
            if (colon > i) {
                const QString keyPart = line.mid(i, colon - i);
                if (!keyPart.contains(QLatin1Char('"'))) {
                    out += spanCol(keyPart, syntaxColor(theme, "keyword"), true);
                    out += QLatin1Char(':');
                    i = colon + 1;
                    lineStartToken = false;
                    continue;
                }
            }
        }

        if (ch.isLetter() || ch == QLatin1Char('_')) {
            int j = i + 1;
            while (j < n && (line.at(j).isLetterOrNumber() || line.at(j) == QLatin1Char('_') || line.at(j) == QLatin1Char('-'))) {
                ++j;
            }
            const QString word = line.mid(i, j - i);
            const bool isKw =
                (isShell && lineStartToken) ||
                word == QLatin1String("true") || word == QLatin1String("false") || word == QLatin1String("null") ||
                word == QLatin1String("if") || word == QLatin1String("then") || word == QLatin1String("else") ||
                word == QLatin1String("fi") || word == QLatin1String("for") || word == QLatin1String("in") ||
                word == QLatin1String("do") || word == QLatin1String("done") || word == QLatin1String("fn") ||
                word == QLatin1String("let") || word == QLatin1String("pub") || word == QLatin1String("def") ||
                word == QLatin1String("return") || word == QLatin1String("import");
            if (isKw) {
                out += spanCol(word, syntaxColor(theme, "keyword"), isShell && lineStartToken);
            } else {
                out += KiteMarkdown::escapeHtmlText(word);
            }
            i = j;
            lineStartToken = false;
            continue;
        }

        if (ch.isDigit() && (i == 0 || !line.at(i - 1).isLetterOrNumber())) {
            int j = i + 1;
            while (j < n && (line.at(j).isDigit() || line.at(j) == QLatin1Char('.'))) ++j;
            out += spanCol(line.mid(i, j - i), syntaxColor(theme, "number"));
            i = j;
            lineStartToken = false;
            continue;
        }

        if (!ch.isSpace()) {
            lineStartToken = false;
        }
        out += KiteMarkdown::escapeHtmlText(QString(ch));
        ++i;
    }
    return out;
}

} // namespace

namespace KiteMarkdown {

QString escapeHtmlText(const QString &s)
{
    QString out;
    out.reserve(s.size() + 16);
    for (const QChar ch : s) {
        if (ch == QLatin1Char('&')) out += QLatin1String("&amp;");
        else if (ch == QLatin1Char('<')) out += QLatin1String("&lt;");
        else if (ch == QLatin1Char('>')) out += QLatin1String("&gt;");
        else if (ch == QLatin1Char('"')) out += QLatin1String("&quot;");
        else out += ch;
    }
    return out;
}

QString slugify(const QString &heading)
{
    const QString plain = inlinePlainText(heading);
    QString slug;
    bool prevDash = false;
    for (const QChar c : plain.trimmed().toLower()) {
        if (c.isLetterOrNumber()) {
            slug += c;
            prevDash = false;
        } else if (c.isSpace() || c == QLatin1Char('-')) {
            if (!slug.isEmpty() && !prevDash) {
                slug += QLatin1Char('-');
                prevDash = true;
            }
        }
    }
    while (slug.endsWith(QLatin1Char('-'))) slug.chop(1);
    return slug;
}

MdDocument parse(const QString &markdown)
{
    MdDocument doc;
    QString normalized = markdown;
    normalized.replace(QStringLiteral("\r\n"), QStringLiteral("\n"));
    normalized.replace(QLatin1Char('\r'), QLatin1Char('\n'));
    const QStringList lines = normalized.split(QLatin1Char('\n'));

    QHash<QString, int> slugCounts;
    auto uniqueSlug = [&](const QString &title) {
        QString base = slugify(title);
        if (base.isEmpty()) base = QStringLiteral("section");
        const int count = slugCounts.value(base, 0);
        slugCounts.insert(base, count + 1);
        return count == 0 ? base : QStringLiteral("%1-%2").arg(base).arg(count);
    };

    int i = 0;
    const int n = lines.size();
    while (i < n) {
        const QString &raw = lines.at(i);
        const QString trimmed = raw.trimmed();

        if (trimmed.isEmpty()) {
            ++i;
            continue;
        }

        if (trimmed.startsWith(QLatin1String("```")) || trimmed.startsWith(QLatin1String("~~~"))) {
            const QString fence = trimmed.left(3);
            const QString lang = trimmed.mid(3).trimmed();
            QStringList body;
            ++i;
            while (i < n) {
                if (lines.at(i).trimmed().startsWith(fence)) {
                    ++i;
                    break;
                }
                body.append(lines.at(i));
                ++i;
            }
            MdBlock b;
            b.kind = MdBlock::Kind::CodeBlock;
            b.lang = lang;
            b.text = body.join(QLatin1Char('\n'));
            doc.blocks.append(std::move(b));
            continue;
        }

        QString headingTitle;
        if (const int hLvl = parseHeadingLevel(trimmed, headingTitle)) {
            if (hLvl == 1 && doc.title.isEmpty()) {
                doc.title = headingTitle;
            }
            MdBlock b;
            b.kind = MdBlock::Kind::Heading;
            b.level = hLvl;
            b.text = headingTitle;
            b.slug = uniqueSlug(headingTitle);
            doc.blocks.append(std::move(b));
            ++i;
            continue;
        }

        if (isHorizontalRuleLine(trimmed)) {
            MdBlock b;
            b.kind = MdBlock::Kind::HorizontalRule;
            doc.blocks.append(std::move(b));
            ++i;
            continue;
        }

        if (trimmed.startsWith(QLatin1Char('>'))) {
            QStringList qLines;
            while (i < n && lines.at(i).trimmed().startsWith(QLatin1Char('>'))) {
                QString q = lines.at(i).trimmed().mid(1);
                if (q.startsWith(QLatin1Char(' '))) q = q.mid(1);
                qLines.append(q);
                ++i;
            }
            MdBlock b;
            b.kind = MdBlock::Kind::Blockquote;
            if (!qLines.isEmpty()) {
                const QString firstLow = qLines.first().trimmed().toUpper();
                if (firstLow == QLatin1String("[!NOTE]")) { b.callout = MdBlock::Callout::Note; qLines.removeFirst(); }
                else if (firstLow == QLatin1String("[!TIP]")) { b.callout = MdBlock::Callout::Tip; qLines.removeFirst(); }
                else if (firstLow == QLatin1String("[!IMPORTANT]")) { b.callout = MdBlock::Callout::Important; qLines.removeFirst(); }
                else if (firstLow == QLatin1String("[!WARNING]")) { b.callout = MdBlock::Callout::Warning; qLines.removeFirst(); }
                else if (firstLow == QLatin1String("[!CAUTION]")) { b.callout = MdBlock::Callout::Caution; qLines.removeFirst(); }
            }
            b.text = qLines.join(QLatin1Char('\n')).trimmed();
            doc.blocks.append(std::move(b));
            continue;
        }

        if (i + 1 < n && isTableRowLine(trimmed)) {
            QVector<MdTable::Align> aligns;
            if (parseTableSeparatorLine(lines.at(i + 1).trimmed(), aligns)) {
                MdBlock b;
                b.kind = MdBlock::Kind::Table;
                b.table.headers = splitTableRow(trimmed);
                b.table.alignments = aligns;
                const int cols = std::max(b.table.headers.size(), aligns.size());
                while (b.table.headers.size() < cols) b.table.headers.append(QString());
                while (b.table.alignments.size() < cols) b.table.alignments.append(MdTable::Align::Left);
                i += 2;
                while (i < n && isTableRowLine(lines.at(i).trimmed())) {
                    QStringList row = splitTableRow(lines.at(i).trimmed());
                    while (row.size() < cols) row.append(QString());
                    if (row.size() > cols) row.resize(cols);
                    b.table.rows.append(std::move(row));
                    ++i;
                }
                doc.blocks.append(std::move(b));
                continue;
            }
        }

        MdListItem firstItem;
        if (parseListLine(raw, firstItem)) {
            MdBlock b;
            b.kind = MdBlock::Kind::List;
            b.listItems.append(firstItem);
            ++i;
            while (i < n) {
                const QString &nextRaw = lines.at(i);
                const QString nextTrim = nextRaw.trimmed();
                if (nextTrim.isEmpty()) {
                    if (i + 1 < n) {
                        MdListItem peek;
                        if (parseListLine(lines.at(i + 1), peek)) {
                            ++i;
                            continue;
                        }
                    }
                    break;
                }
                MdListItem nextItem;
                if (parseListLine(nextRaw, nextItem)) {
                    b.listItems.append(nextItem);
                    ++i;
                    continue;
                }
                if (nextRaw.startsWith(QLatin1String("  ")) || nextRaw.startsWith(QLatin1Char('\t'))) {
                    b.listItems.last().text += QLatin1Char(' ') + nextTrim;
                    ++i;
                    continue;
                }
                break;
            }
            doc.blocks.append(std::move(b));
            continue;
        }

        QStringList pLines;
        while (i < n) {
            const QString &pRaw = lines.at(i);
            const QString pTrim = pRaw.trimmed();
            if (pTrim.isEmpty()) break;
            if (!pLines.isEmpty()) {
                QString dummyTitle;
                MdListItem dummyItem;
                QVector<MdTable::Align> dummyAligns;
                if (pTrim.startsWith(QLatin1String("```")) ||
                    pTrim.startsWith(QLatin1String("~~~")) ||
                    parseHeadingLevel(pTrim, dummyTitle) > 0 ||
                    isHorizontalRuleLine(pTrim) ||
                    pTrim.startsWith(QLatin1Char('>')) ||
                    parseListLine(pRaw, dummyItem) ||
                    (i + 1 < n && isTableRowLine(pTrim) && parseTableSeparatorLine(lines.at(i + 1).trimmed(), dummyAligns))) {
                    break;
                }
            }
            pLines.append(pTrim);
            ++i;
        }
        if (!pLines.isEmpty()) {
            MdBlock b;
            b.kind = MdBlock::Kind::Paragraph;
            b.text = pLines.join(QLatin1Char(' '));
            doc.blocks.append(std::move(b));
        }
    }

    return doc;
}

QVector<MdInlineSpan> parseInlineSpans(const QString &raw)
{
    QVector<MdInlineSpan> out;
    int i = 0;
    const int n = raw.size();
    QString plainBuf;

    auto flushPlain = [&]() {
        if (!plainBuf.isEmpty()) {
            MdInlineSpan sp;
            sp.kind = MdInlineSpan::Kind::Text;
            sp.text = plainBuf;
            out.append(std::move(sp));
            plainBuf.clear();
        }
    };

    while (i < n) {
        const QChar c = raw.at(i);

        if (c == QLatin1Char('\\') && i + 1 < n) {
            plainBuf += raw.at(i + 1);
            i += 2;
            continue;
        }

        if (c == QLatin1Char('`')) {
            const int tickLen = (i + 1 < n && raw.at(i + 1) == QLatin1Char('`')) ? 2 : 1;
            const QString delim = tickLen == 2 ? QStringLiteral("``") : QStringLiteral("`");
            const int close = raw.indexOf(delim, i + tickLen);
            if (close > i + tickLen) {
                flushPlain();
                MdInlineSpan sp;
                sp.kind = MdInlineSpan::Kind::Code;
                sp.text = raw.mid(i + tickLen, close - (i + tickLen)).trimmed();
                out.append(std::move(sp));
                i = close + tickLen;
                continue;
            }
        }

        if (c == QLatin1Char('*') && i + 1 < n && raw.at(i + 1) == QLatin1Char('*')) {
            const int close = findClosingDelimiter(raw, i + 2, QStringLiteral("**"));
            if (close > i + 2) {
                flushPlain();
                MdInlineSpan sp;
                sp.kind = MdInlineSpan::Kind::Bold;
                sp.children = parseInlineSpans(raw.mid(i + 2, close - (i + 2)));
                out.append(std::move(sp));
                i = close + 2;
                continue;
            }
        }

        if (c == QLatin1Char('_') && i + 1 < n && raw.at(i + 1) == QLatin1Char('_') && isBoundaryChar(raw, i - 1)) {
            const int close = findClosingDelimiter(raw, i + 2, QStringLiteral("__"), true);
            if (close > i + 2) {
                flushPlain();
                MdInlineSpan sp;
                sp.kind = MdInlineSpan::Kind::Bold;
                sp.children = parseInlineSpans(raw.mid(i + 2, close - (i + 2)));
                out.append(std::move(sp));
                i = close + 2;
                continue;
            }
        }

        if (c == QLatin1Char('~') && i + 1 < n && raw.at(i + 1) == QLatin1Char('~')) {
            const int close = findClosingDelimiter(raw, i + 2, QStringLiteral("~~"));
            if (close > i + 2) {
                flushPlain();
                MdInlineSpan sp;
                sp.kind = MdInlineSpan::Kind::Strike;
                sp.children = parseInlineSpans(raw.mid(i + 2, close - (i + 2)));
                out.append(std::move(sp));
                i = close + 2;
                continue;
            }
        }

        if (c == QLatin1Char('*') && (i + 1 >= n || raw.at(i + 1) != QLatin1Char('*')) &&
            (i + 1 < n && !raw.at(i + 1).isSpace())) {
            const int close = findClosingDelimiter(raw, i + 1, QStringLiteral("*"));
            if (close > i + 1) {
                flushPlain();
                MdInlineSpan sp;
                sp.kind = MdInlineSpan::Kind::Italic;
                sp.children = parseInlineSpans(raw.mid(i + 1, close - (i + 1)));
                out.append(std::move(sp));
                i = close + 1;
                continue;
            }
        }

        if (c == QLatin1Char('_') && isBoundaryChar(raw, i - 1) &&
            (i + 1 < n && !raw.at(i + 1).isSpace() && raw.at(i + 1) != QLatin1Char('_'))) {
            const int close = findClosingDelimiter(raw, i + 1, QStringLiteral("_"), true);
            if (close > i + 1) {
                flushPlain();
                MdInlineSpan sp;
                sp.kind = MdInlineSpan::Kind::Italic;
                sp.children = parseInlineSpans(raw.mid(i + 1, close - (i + 1)));
                out.append(std::move(sp));
                i = close + 1;
                continue;
            }
        }

        if (c == QLatin1Char('[')) {
            const int closeBr = raw.indexOf(QLatin1Char(']'), i + 1);
            if (closeBr > i + 1 && closeBr + 1 < n && raw.at(closeBr + 1) == QLatin1Char('(')) {
                const int closePr = raw.indexOf(QLatin1Char(')'), closeBr + 2);
                if (closePr > closeBr + 2) {
                    flushPlain();
                    MdInlineSpan sp;
                    sp.kind = MdInlineSpan::Kind::Link;
                    sp.href = raw.mid(closeBr + 2, closePr - (closeBr + 2)).trimmed();
                    sp.children = parseInlineSpans(raw.mid(i + 1, closeBr - (i + 1)));
                    out.append(std::move(sp));
                    i = closePr + 1;
                    continue;
                }
            }
        }

        if ((raw.mid(i, 8) == QLatin1String("https://") || raw.mid(i, 7) == QLatin1String("http://")) &&
            (i == 0 || raw.at(i - 1).isSpace() || raw.at(i - 1) == QLatin1Char('('))) {
            int j = i;
            while (j < n && !raw.at(j).isSpace() && raw.at(j) != QLatin1Char(')') && raw.at(j) != QLatin1Char('>')) {
                ++j;
            }
            while (j > i && (raw.at(j - 1) == QLatin1Char('.') || raw.at(j - 1) == QLatin1Char(',') ||
                             raw.at(j - 1) == QLatin1Char(';') || raw.at(j - 1) == QLatin1Char(':'))) {
                --j;
            }
            if (j > i + 8) {
                flushPlain();
                const QString url = raw.mid(i, j - i);
                MdInlineSpan sp;
                sp.kind = MdInlineSpan::Kind::Link;
                sp.href = url;
                MdInlineSpan txt;
                txt.kind = MdInlineSpan::Kind::Text;
                txt.text = url;
                sp.children.append(std::move(txt));
                out.append(std::move(sp));
                i = j;
                continue;
            }
        }

        plainBuf += c;
        ++i;
    }

    flushPlain();
    return out;
}

QString inlinePlainText(const QString &raw)
{
    QString out;
    collectPlainFromSpans(parseInlineSpans(raw), out);
    return out;
}

QString codeToHtml(const QString &code, const QString &lang, const KiteTheme &theme)
{
    const QString langLow = lang.trimmed().toLower();
    const QStringList lines = code.split(QLatin1Char('\n'));
    QStringList htmlLines;
    htmlLines.reserve(lines.size());

    for (const QString &ln : lines) {
        const QString h = highlightCodeLine(ln, langLow, theme);
        QString preserved;
        preserved.reserve(h.size() + 16);
        bool inTag = false;
        bool prevSpace = true;
        for (int idx = 0; idx < h.size(); ++idx) {
            const QChar ch = h.at(idx);
            if (ch == QLatin1Char('<')) {
                inTag = true;
                preserved += ch;
                continue;
            }
            if (inTag) {
                if (ch == QLatin1Char('>')) inTag = false;
                preserved += ch;
                continue;
            }
            if (ch == QLatin1Char(' ')) {
                preserved += prevSpace ? QLatin1String("&nbsp;") : QLatin1String(" ");
                prevSpace = true;
            } else if (ch == QLatin1Char('\t')) {
                preserved += QLatin1String("&nbsp;&nbsp;&nbsp;&nbsp;");
                prevSpace = true;
            } else {
                preserved += ch;
                prevSpace = false;
            }
        }
        htmlLines.append(preserved.isEmpty() ? QStringLiteral("&nbsp;") : preserved);
    }

    return QStringLiteral("<div style=\"margin:0;padding:0;font-family:'%1',monospace;font-size:12.5px;line-height:148%;\">%2</div>")
        .arg(escapeHtmlText(theme.resFontFamily), htmlLines.join(QStringLiteral("<br/>")));
}

} // namespace KiteMarkdown
