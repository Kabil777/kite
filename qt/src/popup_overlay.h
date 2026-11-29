#pragma once

#include "kite_theme.h"
#include <QFrame>
#include <QLabel>
#include <QPushButton>
#include <QTimer>
#include <QVector>
#include <QWidget>
#include <functional>

class ToastPopup : public QFrame {
    Q_OBJECT
public:
    explicit ToastPopup(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void showMessage(const QString &title, const QString &body, bool isError, int bottomReservePx);
    void repositionInParent();

protected:
    void paintEvent(QPaintEvent *ev) override;

private:
    KiteTheme m_theme;
    QLabel *m_iconLbl = nullptr;
    QLabel *m_titleLbl = nullptr;
    QLabel *m_bodyLbl = nullptr;
    QTimer *m_timer = nullptr;
    bool m_isError = false;
    int m_bottomReservePx = 56;
};

struct ConfirmAction {
    QString id;
    QString label;
    enum Role { Subtle, Primary, Danger } role = Subtle;
};

class ConfirmPopup : public QWidget {
    Q_OBJECT
public:
    explicit ConfirmPopup(const KiteTheme &theme, QWidget *parent = nullptr);

    void applyTheme(const KiteTheme &theme);
    void openConfirm(
        const QString &title,
        const QString &body,
        const QVector<ConfirmAction> &actions,
        std::function<void(const QString &actionId)> onDecision,
        const QString &glyph = QStringLiteral("\uf071"),
        bool isDanger = false);
    void closePopup();
    bool isOpen() const { return isVisible(); }
    void repositionInParent();

signals:
    void closed();

protected:
    void paintEvent(QPaintEvent *ev) override;
    void mousePressEvent(QMouseEvent *ev) override;
    void keyPressEvent(QKeyEvent *ev) override;
    bool eventFilter(QObject *obj, QEvent *ev) override;

private:
    void rebuildCard();
    void triggerDecision(const QString &actionId);

    KiteTheme m_theme;
    QFrame *m_card = nullptr;
    QLabel *m_glyphLbl = nullptr;
    QLabel *m_titleLbl = nullptr;
    QWidget *m_headerSep = nullptr;
    QLabel *m_bodyLbl = nullptr;
    QWidget *m_footerSep = nullptr;
    QWidget *m_btnRowHost = nullptr;
    QVector<QPushButton *> m_buttons;
    QVector<ConfirmAction> m_actions;
    QString m_title;
    QString m_body;
    QString m_glyph = QStringLiteral("\uf071");
    bool m_isDanger = false;
    std::function<void(const QString &)> m_onDecision;
};
