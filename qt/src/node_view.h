#pragma once

#include "kite_theme.h"

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QWidget>
#include <functional>

class QScrollArea;
class QVBoxLayout;

class NodeView : public QWidget {
    Q_OBJECT
public:
    explicit NodeView(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void setNodes(const QJsonArray &nodes, bool compact = false);
    void clear();
    QJsonObject collectInputs() const;
    void focusFirstInput();
    int renderedNodeCount() const { return m_nodeCount; }

signals:
    void nodeEventTriggered(
        const QString &nodeId,
        const QString &eventName,
        const QJsonValue &value,
        const QJsonObject &inputs);

private:
    QWidget *buildNode(const QJsonObject &node, const QString &formId, QWidget *parent);
    void rebuild();

    KiteTheme m_theme;
    QJsonArray m_nodes;
    bool m_compact = false;
    int m_nodeCount = 0;

    QScrollArea *m_scroll = nullptr;
    QWidget *m_canvas = nullptr;
    QVBoxLayout *m_rootLayout = nullptr;
    QHash<QString, std::function<QString()>> m_inputGetters;
    QWidget *m_firstFocusable = nullptr;
};
