#pragma once

#include <QtQuick/QQuickItem>
#include <QtQml/qqmlregistration.h>
#include <QPolygonF>
#include <array>

// Native paint bridge. The model, placement and verdict stay outside Qt.
class LoadSurface : public QQuickItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QVariantList boxes READ boxes WRITE setBoxes NOTIFY boxesChanged)
    Q_PROPERTY(QVariantMap camera MEMBER camera NOTIFY cameraChanged)
    Q_PROPERTY(QVariantMap colors MEMBER colors NOTIFY colorsChanged)
public:
    LoadSurface();
    QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;
    void geometryChange(const QRectF &rect, const QRectF &previous) override;
    Q_INVOKABLE void pick(double x, double y);
    QVariantList boxes() const { return source; }
    void setBoxes(const QVariantList &value);
signals:
    void boxesChanged();
    void cameraChanged();
    void colorsChanged();
    void picked(const QString &id);
private:
    struct Box {
        double x, y, z, a, b, d;
        QString id;
        int tone;
        bool empty;
    };
    void projectFaces();
    struct Face { QPolygonF polygon; QString id; QColor fill, edge; double line; };
    QVariantList source;
    QVariantMap camera, colors;
    QList<Box> instances;
    QList<Face> faces;
    QHash<qint64, QList<int>> tiles;
};
