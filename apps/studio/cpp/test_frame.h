#pragma once

#include <QEventLoop>
#include <QQuickWindow>
#include <QTimer>

// A threaded renderer can swap between testing a spy and entering wait().
// Queue the notification on the GUI thread before sending the input.
class TestFrame {
    QEventLoop loop;
    bool swapped = false;
public:
    explicit TestFrame(QQuickWindow *window) {
        QObject::connect(window, &QQuickWindow::frameSwapped, &loop, [this] {
            swapped = true;
            loop.quit();
        }, Qt::QueuedConnection);
    }

    bool wait(int timeoutMs) {
        if (!swapped) {
            QTimer::singleShot(timeoutMs, &loop, &QEventLoop::quit);
            loop.exec();
        }
        return swapped;
    }
};
