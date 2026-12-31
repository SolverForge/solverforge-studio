#include "native.h"

#include <initializer_list>

#include <QtCore/QtLogging>
#include <QtGui/QFont>
#include <QtGui/QFontDatabase>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>
#include <QtQuickControls2/QQuickStyle>
#include <QtGui/QClipboard>
#include <QtGui/QDesktopServices>
#include <QtCore/QFileInfo>
#include <QtCore/QUrl>
#include <QtGui/QImage>
#include <QtCore/QSaveFile>
#ifdef Q_OS_WIN
#include <QtQuick/QQuickWindow>
#include <dxgi.h>
#endif

namespace studio {

void configure_renderer()
{
#ifdef Q_OS_WIN
    // On display-only adapters D3D11 emulates a GPU on the CPU. Use Qt's
    // raster scene graph instead, without overriding an explicit backend.
    if (!qEnvironmentVariableIsEmpty("QT_QUICK_BACKEND") ||
        !qEnvironmentVariableIsEmpty("QSG_RHI_BACKEND") ||
        !qEnvironmentVariableIsEmpty("QSG_RHI_PREFER_SOFTWARE_RENDERER"))
        return;
    IDXGIFactory1 *factory = nullptr;
    if (FAILED(CreateDXGIFactory1(IID_PPV_ARGS(&factory))))
        return;
    for (UINT i = 0; ; ++i) {
        IDXGIAdapter1 *adapter = nullptr;
        const HRESULT result = factory->EnumAdapters1(i, &adapter);
        if (result == DXGI_ERROR_NOT_FOUND) {
            QQuickWindow::setSceneGraphBackend(QStringLiteral("software"));
            break;
        }
        if (FAILED(result))
            break;
        DXGI_ADAPTER_DESC1 desc{};
        const HRESULT status = adapter->GetDesc1(&desc);
        adapter->Release();
        // The display-attached Microsoft Basic Render Driver can report
        // flags=0 even though its headless twin carries the software flag.
        const bool basic = desc.VendorId == 0x1414 && desc.DeviceId == 0x008c;
        if (FAILED(status) || (!basic && !(desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE)))
            break;
    }
    factory->Release();
#endif
}

bool save_clipboard_image(const QString& path)
{
    const QImage image = QGuiApplication::clipboard()->image();
    QSaveFile file(path);
    return !image.isNull() && file.open(QIODevice::WriteOnly)
        && file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner)
        && image.save(&file, "PNG") && file.commit();
}

void copy_text(const QString& text)
{
    QGuiApplication::clipboard()->setText(text);
}

bool open_folder(const QString& path)
{
    return QFileInfo(path).isDir() && QDesktopServices::openUrl(QUrl::fromLocalFile(path));
}

int register_bundled_fonts()
{
    static const char* const files[] = {
        ":/qt/qml/ai/solverforge/studio/fonts/MonaSans.ttf",
        ":/qt/qml/ai/solverforge/studio/fonts/JetBrainsMono-Regular.ttf",
        ":/qt/qml/ai/solverforge/studio/fonts/JetBrainsMono-Bold.ttf",
        ":/qt/qml/ai/solverforge/studio/fonts/JetBrainsMono-Italic.ttf",
        ":/qt/qml/ai/solverforge/studio/fonts/JetBrainsMono-BoldItalic.ttf",
        ":/qt/qml/ai/solverforge/studio/fonts/STIXTwoMath-Regular.ttf",
    };
    int failed = 0;
    for (const char* file : files) {
        if (QFontDatabase::addApplicationFont(QString::fromLatin1(file)) < 0) {
            qCritical("studio: cannot register bundled font %s", file);
            ++failed;
        }
    }
    return failed;
}

void apply_application_font(const QString& family)
{
    QFont font = QGuiApplication::font();
    font.setFamily(family);
    font.setPixelSize(14);
    QGuiApplication::setFont(font);
}

QStringList font_families()
{
    QStringList families;
    for (const QString& family : QFontDatabase::families()) {
        if (!QFontDatabase::isPrivateFamily(family)) {
            families.append(family);
        }
    }
    return families;
}

void apply_controls_style(const QString& uri)
{
    QQuickStyle::setStyle(uri);
}

void set_application_icon()
{
    // On Wayland the compositor finds the icon through the desktop entry;
    // a window icon there only lands in Qt's own title bar, beside the
    // rail's logo. Elsewhere it is the taskbar and switcher icon.
    QGuiApplication::setDesktopFileName(QStringLiteral("ai.solverforge.studio"));
    if (QGuiApplication::platformName().startsWith(QLatin1String("wayland")))
        return;
    QIcon icon;
    for (int size : {16, 32, 48, 64, 128, 256, 512}) {
        icon.addFile(QStringLiteral(":/qt/qml/ai/solverforge/studio/assets/brand/icon-%1.png").arg(size));
    }
    QGuiApplication::setWindowIcon(icon);
}

} // namespace studio
