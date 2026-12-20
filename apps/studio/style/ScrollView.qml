import QtQuick
import QtQuick.Templates as T

T.ScrollView {
    id: view
    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    T.ScrollBar.vertical: ScrollBar {
        parent: view
        z: 1
        x: view.mirrored ? 0 : view.width - width
        y: view.topPadding
        height: view.availableHeight
    }
    T.ScrollBar.horizontal: ScrollBar {
        parent: view
        z: 1
        x: view.leftPadding
        y: view.height - height
        width: view.availableWidth
    }
}
