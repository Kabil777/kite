#pragma once

#include "kite_models.h"
#include "kite_theme.h"
#include <QLabel>
#include <QWidget>
#include <optional>

class FooterActionButton : public QWidget {
    Q_OBJECT
public:
    explicit FooterActionButton(QWidget *parent = nullptr);
    void setColors(const QColor &hoverBg, const QColor &pressedBg);

signals:
    void clicked();

protected:
    void paintEvent(QPaintEvent *ev) override;
    void enterEvent(QEnterEvent *ev) override;
    void leaveEvent(QEvent *ev) override;
    void mousePressEvent(QMouseEvent *ev) override;
    void mouseReleaseEvent(QMouseEvent *ev) override;

private:
    QColor m_hoverBg;
    QColor m_pressedBg;
    bool m_hovered = false;
    bool m_pressed = false;
};

class FooterBar : public QWidget {
    Q_OBJECT
public:
    explicit FooterBar(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void updateForItem(std::optional<KiteResultItem> item, const QString &countSummary);
    void setDetailsText(const QString &text);
    void setPrimaryLabel(const QString &text);
    void setPrimaryVisible(bool visible);
    void setActionsVisible(bool visible);
    void setModeBadge(const QString &label, const QString &tooltip);

signals:
    void modeClicked();
    void primaryClicked();
    void actionsClicked();

protected:
    void paintEvent(QPaintEvent *ev) override;

private:
    QLabel *makeKeyBadge(const QString &text, QWidget *parent);

    KiteTheme m_theme;
    QLabel *m_logo = nullptr;
    QLabel *m_details = nullptr;
    FooterActionButton *m_modeBtn = nullptr;
    QLabel *m_modeBadge = nullptr;
    QWidget *m_modeSep = nullptr;
    QWidget *m_actionsSep = nullptr;
    FooterActionButton *m_primaryBtn = nullptr;
    QLabel *m_primaryLabel = nullptr;
    FooterActionButton *m_actionsBtn = nullptr;
};
