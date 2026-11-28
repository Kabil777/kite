#include "kite_core.h"
#include "kite_theme.h"
#include "launcher_window.h"

#include <QApplication>
#include <QElapsedTimer>
#include <QFile>
#include <QKeyEvent>
#include <QTimer>
#include <cstdio>
#include <filesystem>

static void printUsage()
{
    std::printf(
        "kite-shell — KITE Qt6 Launcher & Dmenu\n\n"
        "Usage:\n"
        "  kite-shell [OPTIONS]\n\n"
        "Dmenu options:\n"
        "  -d, --dmenu              Read newline-separated items from stdin and print selection to stdout\n"
        "  -p, --prompt <TEXT>      Set search bar placeholder/prompt text\n"
        "  -i, --insensitive        Case-insensitive matching (enabled by default)\n"
        "  -l, --lines <N>          Display up to N result rows\n"
        "      --index              Print 0-based line index instead of line text\n"
        "      --only-match         Do not accept typed text when nothing matches\n"
        "      --password           Mask input characters\n"
        "  -h, --help               Show this help\n");
}

int main(int argc, char *argv[])
{
    bool dmenuMode = false;
    bool dmenuIndex = false;
    bool dmenuOnlyMatch = false;
    bool dmenuPassword = false;
    int dmenuLines = 0;
    QString dmenuPrompt;
    for (int i = 1; i < argc; ++i) {
        const QString a = QString::fromLocal8Bit(argv[i]);
        if (a == QLatin1String("-h") || a == QLatin1String("--help")) {
            printUsage();
            return 0;
        }
        if (a == QLatin1String("-d") || a == QLatin1String("--dmenu")) {
            dmenuMode = true;
        } else if (a == QLatin1String("--index")) {
            dmenuIndex = true;
        } else if (a == QLatin1String("--only-match")) {
            dmenuOnlyMatch = true;
        } else if (a == QLatin1String("--password")) {
            dmenuPassword = true;
        } else if (a == QLatin1String("-i") || a == QLatin1String("--insensitive")) {
            // Case-insensitive matching is already the default.
        } else if ((a == QLatin1String("-p") || a == QLatin1String("--prompt")) && i + 1 < argc) {
            dmenuPrompt = QString::fromLocal8Bit(argv[++i]);
        } else if (a.startsWith(QLatin1String("--prompt="))) {
            dmenuPrompt = a.mid(9);
        } else if ((a == QLatin1String("-l") || a == QLatin1String("--lines")) && i + 1 < argc) {
            dmenuLines = QString::fromLocal8Bit(argv[++i]).toInt();
        } else if (a.startsWith(QLatin1String("--lines="))) {
            dmenuLines = a.mid(8).toInt();
        }
    }

    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM")) {
        qputenv("QT_QPA_PLATFORM", "wayland;xcb");
    }
    if (qEnvironmentVariableIsEmpty("QT_WAYLAND_SHELL_INTEGRATION")) {
        qputenv("QT_WAYLAND_SHELL_INTEGRATION", "kite-layer-shell");
    }

    std::error_code ec;
    const auto exePath = std::filesystem::read_symlink("/proc/self/exe", ec);
    if (!ec && exePath.has_parent_path()) {
        const QString exeDir = QString::fromStdString(exePath.parent_path().string());
        QString pluginPaths = exeDir + QStringLiteral("/plugins:") + exeDir + QStringLiteral("/../lib/kite-shell/plugins");
        const QByteArray existing = qgetenv("QT_PLUGIN_PATH");
        if (!existing.isEmpty()) {
            pluginPaths += QLatin1Char(':') + QString::fromLocal8Bit(existing);
        }
        qputenv("QT_PLUGIN_PATH", pluginPaths.toLocal8Bit());
    }

    const bool prof = !qEnvironmentVariableIsEmpty("KITE_PROFILE_BOOT");
    QElapsedTimer bt;
    bt.start();

    QApplication app(argc, argv);
    const qint64 tApp = bt.elapsed();

    struct CoreGuard {
        KiteCore *ptr = kite_core_new();
        ~CoreGuard() { kite_core_free(ptr); }
    } core;
    const qint64 tCore = bt.elapsed();

    if (dmenuMode) {
        QFile inFile;
        if (inFile.open(stdin, QIODevice::ReadOnly)) {
            const QByteArray raw = inFile.readAll();
            kite_core_set_dmenu_lines(core.ptr, raw.constData());
        }
    }

    char *cfgRaw = kite_core_config_json(core.ptr);
    const KiteTheme theme = KiteTheme::fromJson(QByteArray(cfgRaw));
    kite_string_free(cfgRaw);

    LauncherWindow win(core.ptr, theme);
    if (dmenuMode) {
        win.configureDmenu(dmenuPrompt, dmenuIndex, dmenuOnlyMatch, dmenuPassword, dmenuLines);
    }
    const qint64 tWin = bt.elapsed();
    win.show();
    if (prof) {
        qWarning("BOOT app=%lldms core=%lldms win=%lldms show=%lldms",
                 (long long)tApp, (long long)tCore, (long long)tWin, (long long)bt.elapsed());
    }

    const QStringList args = app.arguments();
    if (args.contains(QStringLiteral("--self-test"))) {
        return win.runSelfTest();
    }
    if (!dmenuMode) {
        const int qIdx = args.indexOf(QStringLiteral("--test-query"));
        const QString testQuery = (qIdx >= 0 && qIdx + 1 < args.size()) ? args.at(qIdx + 1) : QString();
        const int pIdx = args.indexOf(QStringLiteral("--test-plugin"));
        const QString testPlugin = (pIdx >= 0 && pIdx + 1 < args.size()) ? args.at(pIdx + 1) : QString();
        const bool wantActions = args.contains(QStringLiteral("--test-action-menu"));

        if (!testPlugin.isEmpty()) {
            QTimer::singleShot(250, &win, [&win, testPlugin, testQuery, wantActions]() {
                win.openTestPlugin(testPlugin);
                if (!testQuery.isEmpty()) {
                    QTimer::singleShot(220, &win, [&win, testQuery, wantActions]() {
                        win.openTestQuery(testQuery);
                        if (wantActions) QTimer::singleShot(250, &win, &LauncherWindow::openTestActionMenu);
                    });
                } else if (wantActions) {
                    QTimer::singleShot(350, &win, &LauncherWindow::openTestActionMenu);
                }
            });
        } else if (!testQuery.isEmpty()) {
            QTimer::singleShot(250, &win, [&win, testQuery, wantActions]() {
                win.openTestQuery(testQuery);
                if (wantActions) {
                    QTimer::singleShot(450, &win, &LauncherWindow::openTestActionMenu);
                }
            });
        } else if (wantActions) {
            QTimer::singleShot(250, &win, &LauncherWindow::openTestActionMenu);
        } else if (const int mpIdx = args.indexOf(QStringLiteral("--test-mp-detail"));
                   mpIdx >= 0 && mpIdx + 1 < args.size()) {
            const QString pid = args.at(mpIdx + 1);
            QTimer::singleShot(250, &win, [&win, pid]() { win.openTestMarketplaceDetail(pid); });
        } else if (args.contains(QStringLiteral("--test-clip-filter"))) {
            QTimer::singleShot(350, &win, &LauncherWindow::openTestClipFilter);
        } else if (const int htIdx = args.indexOf(QStringLiteral("--test-howto"));
                   htIdx >= 0 && htIdx + 1 < args.size()) {
            const QString pid = args.at(htIdx + 1);
            QTimer::singleShot(250, &win, [&win, pid]() { win.openTestHowto(pid); });
        } else if (args.contains(QStringLiteral("--test-ex-c"))) {
            QTimer::singleShot(450, &win, [&win]() {
                if (auto *w = win.focusWidget()) {
                    QKeyEvent e1(QEvent::KeyPress, Qt::Key_Colon, Qt::ShiftModifier, QStringLiteral(":"));
                    QCoreApplication::sendEvent(w, &e1);
                    QKeyEvent e2(QEvent::KeyPress, Qt::Key_C, Qt::NoModifier, QStringLiteral("c"));
                    QCoreApplication::sendEvent(w, &e2);
                }
            });
        } else if (args.contains(QStringLiteral("--test-block-text"))) {
            QTimer::singleShot(450, &win, [&win]() {
                if (auto *w = win.focusWidget()) {
                    QKeyEvent e1(QEvent::KeyPress, Qt::Key_I, Qt::NoModifier, QStringLiteral("i"));
                    QCoreApplication::sendEvent(w, &e1);
                    for (const QChar ch : QStringLiteral("kitty")) {
                        QKeyEvent ek(QEvent::KeyPress, ch.toUpper().unicode(), Qt::NoModifier, QString(ch));
                        QCoreApplication::sendEvent(w, &ek);
                    }
                    QKeyEvent esc(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
                    QCoreApplication::sendEvent(w, &esc);
                    QKeyEvent h1(QEvent::KeyPress, Qt::Key_H, Qt::NoModifier, QStringLiteral("h"));
                    QCoreApplication::sendEvent(w, &h1);
                    QCoreApplication::sendEvent(w, &h1);
                }
            });
        }
    }
    const int rc = app.exec();
    if (dmenuMode) {
        return win.dmenuAccepted() ? 0 : 1;
    }
    return rc;
}
