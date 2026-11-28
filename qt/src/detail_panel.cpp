#include "detail_panel.h"
#include "kite_models.h"
#include "node_view.h"

#include <QHBoxLayout>
#include <QJsonArray>
#include <QPainter>
#include <QPixmap>
#include <QVBoxLayout>

class ColorSwatchWidget : public QWidget {
public:
    explicit ColorSwatchWidget(QWidget *parent = nullptr)
        : QWidget(parent)
    {
        setFixedSize(96, 96);
    }
    void setColor(const QColor &c)
    {
        m_color = c;
        update();
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        if (!m_color.isValid()) return;
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        p.setBrush(m_color);
        p.setPen(QPen(m_color.darker(125), 1.5));
        p.drawEllipse(rect().adjusted(4, 4, -4, -4));
    }

private:
    QColor m_color;
};

DetailPanel::DetailPanel(const KiteTheme &theme, QWidget *parent)
    : QWidget(parent), m_theme(theme)
{
    auto *lay = new QVBoxLayout(this);
    lay->setContentsMargins(0, 0, 0, 0);
    lay->setSpacing(0);

    m_stack = new QStackedWidget(this);
    m_stack->setContentsMargins(14, 14, 14, 14);

    // 0: message
    m_msgLbl = new QLabel(QStringLiteral("Select an item to preview"), this);
    m_msgLbl->setAlignment(Qt::AlignCenter);
    m_msgLbl->setWordWrap(true);
    m_stack->addWidget(m_msgLbl);

    // 1: image
    m_imageLbl = new QLabel(this);
    m_imageLbl->setAlignment(Qt::AlignCenter);
    m_stack->addWidget(m_imageLbl);

    // 2: color swatch
    auto *colorPage = new QWidget(this);
    auto *colorLay = new QVBoxLayout(colorPage);
    colorLay->setAlignment(Qt::AlignCenter);
    colorLay->setSpacing(12);
    auto *swatch = new ColorSwatchWidget(colorPage);
    m_swatchCircle = swatch;
    m_swatchHex = new QLabel(colorPage);
    m_swatchHex->setAlignment(Qt::AlignCenter);
    colorLay->addWidget(swatch, 0, Qt::AlignCenter);
    colorLay->addWidget(m_swatchHex, 0, Qt::AlignCenter);
    m_stack->addWidget(colorPage);

    // 3: text
    m_textEdit = new QPlainTextEdit(this);
    m_textEdit->setReadOnly(true);
    m_textEdit->setFrameShape(QFrame::NoFrame);
    m_textEdit->setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
    m_textEdit->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_textEdit->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_stack->addWidget(m_textEdit);

    // 4: generic declarative Node preview
    m_nodePreview = new NodeView(theme, this);
    m_stack->addWidget(m_nodePreview);

    lay->addWidget(m_stack, 1);

    // Info footer
    m_infoBox = new QWidget(this);
    m_infoBox->setObjectName(QStringLiteral("kiteInfoBox"));
    auto *infoLay = new QVBoxLayout(m_infoBox);
    infoLay->setContentsMargins(16, 12, 16, 12);
    infoLay->setSpacing(6);

    auto *hdr = new QLabel(QStringLiteral("Information"), m_infoBox);
    hdr->setProperty("kiteInfoHdr", true);
    infoLay->addWidget(hdr);
    infoLay->addSpacing(2);

    auto addRow = [&](const QString &name, QLabel **valOut) -> QWidget * {
        auto *row = new QWidget(m_infoBox);
        row->setStyleSheet(QStringLiteral("background: transparent; border: none;"));
        auto *rl = new QHBoxLayout(row);
        rl->setContentsMargins(0, 1, 0, 1);
        rl->setSpacing(12);
        auto *k = new QLabel(name, row);
        k->setProperty("kiteInfoKey", true);
        auto *v = new QLabel(row);
        v->setProperty("kiteInfoVal", true);
        v->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
        rl->addWidget(k);
        rl->addWidget(v, 1);
        *valOut = v;
        infoLay->addWidget(row);
        return row;
    };

    addRow(QStringLiteral("Content Type"), &m_typeVal);
    m_dimRow = addRow(QStringLiteral("Dimensions"), &m_dimVal);
    addRow(QStringLiteral("Size"), &m_sizeVal);
    m_infoBox->setVisible(false);

    lay->addWidget(m_infoBox);
    applyTheme(theme);
}

void DetailPanel::applyTheme(const KiteTheme &theme)
{
    m_theme = theme;
    m_msgLbl->setFont(KiteTheme::pixelFont(theme.resFontFamily, 14, QFont::Medium));
    m_msgLbl->setStyleSheet(QStringLiteral("color: %1;").arg(theme.muted.name()));

    m_swatchHex->setFont(KiteTheme::pixelFont(theme.resFontFamily, 15, QFont::DemiBold));
    m_swatchHex->setStyleSheet(QStringLiteral("color: %1;").arg(theme.text.name()));

    m_textEdit->setFont(KiteTheme::pixelFont(theme.resFontFamily, 14, QFont::Normal));
    m_textEdit->setStyleSheet(QStringLiteral("QPlainTextEdit { background: transparent; color: %1; }").arg(theme.text.name()));
    if (m_nodePreview) {
        m_nodePreview->applyTheme(theme);
    }

    m_infoBox->setStyleSheet(QStringLiteral("#kiteInfoBox { border-top: 1px solid %1; background: %2; }")
                                 .arg(KiteTheme::withAlpha(theme.text, 0.10).name(QColor::HexArgb),
                                      KiteTheme::withAlpha(theme.text, 0.025).name(QColor::HexArgb)));
    for (auto *lbl : m_infoBox->findChildren<QLabel *>()) {
        if (lbl->property("kiteInfoHdr").toBool()) {
            lbl->setFont(KiteTheme::pixelFont(theme.resFontFamily, 12, QFont::Bold));
            lbl->setStyleSheet(QStringLiteral("border: none; background: transparent; color: %1;")
                                   .arg(KiteTheme::withAlpha(theme.text, 0.72).name(QColor::HexArgb)));
        } else if (lbl->property("kiteInfoKey").toBool()) {
            lbl->setFont(KiteTheme::pixelFont(theme.resFontFamily, 12, QFont::Medium));
            lbl->setStyleSheet(QStringLiteral("border: none; background: transparent; color: %1;").arg(theme.muted.name()));
        } else if (lbl->property("kiteInfoVal").toBool()) {
            lbl->setFont(KiteTheme::pixelFont(theme.resFontFamily, 12, QFont::DemiBold));
            lbl->setStyleSheet(QStringLiteral("border: none; background: transparent; color: %1;").arg(theme.text.name()));
        }
    }
    update();
}

void DetailPanel::clear()
{
    m_infoBox->setVisible(false);
    m_stack->setCurrentIndex(0);
    m_msgLbl->setText(QStringLiteral("Select an item to preview"));
}

void DetailPanel::showMessage(const QString &msg)
{
    m_infoBox->setVisible(false);
    m_stack->setCurrentIndex(0);
    m_msgLbl->setText(msg);
}

void DetailPanel::showNode(const QJsonObject &node)
{
    m_infoBox->setVisible(false);
    if (node.isEmpty()) {
        m_stack->setCurrentIndex(0);
        m_msgLbl->setText(QStringLiteral("Select an item to preview"));
        return;
    }
    m_nodePreview->setNodes(QJsonArray{node}, true);
    m_stack->setCurrentIndex(4);
}

QString DetailPanel::formatSize(qint64 bytes)
{
    if (bytes < 1024) return QStringLiteral("%1 B").arg(bytes);
    if (bytes < 1024 * 1024) return QStringLiteral("%1 KB").arg(double(bytes) / 1024.0, 0, 'f', 1);
    return QStringLiteral("%1 MB").arg(double(bytes) / (1024.0 * 1024.0), 0, 'f', 2);
}

void DetailPanel::showPreview(
    const QString &contentType,
    const QString &previewText,
    const QByteArray &imageBytes,
    const QString &dimensions,
    qint64 byteSize)
{
    m_typeVal->setText(contentType);
    m_sizeVal->setText(formatSize(byteSize));
    QString dims = dimensions;

    if (!imageBytes.isEmpty()) {
        QPixmap px;
        if (px.loadFromData(imageBytes) && !px.isNull()) {
            if (dims.isEmpty()) {
                dims = QStringLiteral("%1 × %2").arg(px.width()).arg(px.height());
            }
            const QSize avail = m_stack->size().boundedTo(QSize(380, 260)).expandedTo(QSize(260, 180));
            m_imageLbl->setPixmap(px.scaled(avail, Qt::KeepAspectRatio, Qt::SmoothTransformation));
            m_stack->setCurrentIndex(1);
        } else {
            m_stack->setCurrentIndex(0);
            m_msgLbl->setText(QStringLiteral("Unable to decode image"));
        }
    } else if (contentType == QLatin1String("Color")) {
        if (const auto col = KiteUiUtil::parseColorString(previewText.trimmed())) {
            static_cast<ColorSwatchWidget *>(m_swatchCircle)->setColor(*col);
            m_swatchHex->setText(previewText.trimmed());
            m_stack->setCurrentIndex(2);
        } else {
            m_textEdit->setPlainText(previewText);
            m_stack->setCurrentIndex(3);
        }
    } else {
        m_textEdit->setPlainText(previewText);
        m_stack->setCurrentIndex(3);
    }

    if (!dims.isEmpty()) {
        m_dimVal->setText(dims);
        m_dimRow->setVisible(true);
    } else {
        m_dimRow->setVisible(false);
    }
    m_infoBox->setVisible(true);
}

void DetailPanel::paintEvent(QPaintEvent *ev)
{
    Q_UNUSED(ev);
    QPainter p(this);
    p.fillRect(rect(), KiteTheme::withAlpha(m_theme.text, 0.03));
    p.fillRect(0, 0, 1, height(), KiteTheme::withAlpha(m_theme.text, 0.12));
}
