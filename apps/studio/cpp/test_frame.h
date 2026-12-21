#pragma once

#include <QEventLoop>
#include <QQuickWindow>
#include <QTimer>

// Windows clamps the initial client area to the monitor work area. Keep
// the requested logical viewport even when the scaled frame extends past it.
inline void sizeTestWindow(QQuickWindow &window, int width) {
    const QSize size(width, width == 1920 ? 1080 : width == 1280 ? 800 : 900);
    window.setMinimumSize(size);
    window.resize(size);
}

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
