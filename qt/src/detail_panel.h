#pragma once

#include "kite_theme.h"
#include <QColor>
#include <QJsonObject>
#include <QLabel>
#include <QPlainTextEdit>
#include <QStackedWidget>
#include <QWidget>

class NodeView;

class DetailPanel : public QWidget {
    Q_OBJECT
public:
    explicit DetailPanel(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void clear();
    void showMessage(const QString &msg);
    void showNode(const QJsonObject &node);
    void showPreview(
        const QString &contentType,
        const QString &previewText,
        const QByteArray &imageBytes,
        const QString &dimensions,
        qint64 byteSize);

protected:
    void paintEvent(QPaintEvent *ev) override;

private:
    static QString formatSize(qint64 bytes);

    KiteTheme m_theme;
    QStackedWidget *m_stack = nullptr;
    QLabel *m_msgLbl = nullptr;
    QLabel *m_imageLbl = nullptr;
    QWidget *m_swatchCircle = nullptr;
    QLabel *m_swatchHex = nullptr;
    QPlainTextEdit *m_textEdit = nullptr;
    NodeView *m_nodePreview = nullptr;

    QWidget *m_infoBox = nullptr;
    QLabel *m_typeVal = nullptr;
    QWidget *m_dimRow = nullptr;
    QLabel *m_dimVal = nullptr;
    QLabel *m_sizeVal = nullptr;
    QColor m_swatchColor;
};
