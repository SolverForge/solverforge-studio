#include "loadsurface.h"
#include <QPainter>
#include <QSet>
#include <QQuickWindow>
#include <QQuickGraphicsConfiguration>
#include <QSGImageNode>
#include <QSGVertexColorMaterial>
#include <algorithm>
#include <cmath>
#include <utility>

namespace {
qint64 tile(int x, int y) { return (qint64(y) << 32) | quint32(x); }
}

LoadSurface::LoadSurface() {
    setFlag(ItemHasContents);
    connect(this, &LoadSurface::cameraChanged, this, [this] { update(); });
    connect(this, &LoadSurface::colorsChanged, this, [this] { update(); });
}

void LoadSurface::setBoxes(const QVariantList &value) {
    source = value;
    instances.clear();
    for (const auto &entry : value) {
        const auto v = entry.toList();
        if (v.size() != 9) continue;
        instances.append(Box{v[0].toDouble(), v[1].toDouble(), v[2].toDouble(),
                             v[3].toDouble(), v[4].toDouble(), v[5].toDouble(),
                             v[6].toString(), v[7].toInt(), v[8].toBool()});
    }
    emit boxesChanged();
    update();
}

void LoadSurface::pick(double x, double y) {
    if (!boundingRect().contains(x, y)) return;
    const auto indices = tiles.value(tile(int(x / 64), int(y / 64)));
    for (auto it = indices.crbegin(); it != indices.crend(); ++it) {
        const auto &face = faces.at(*it);
        if (face.polygon.containsPoint({x, y}, Qt::OddEvenFill)) {
            const auto id = face.id;
            emit picked(id);
            return;
        }
    }
}

void LoadSurface::geometryChange(const QRectF &rect, const QRectF &previous) {
    QQuickItem::geometryChange(rect, previous);
    if (rect.size() != previous.size()) update();
}

void LoadSurface::projectFaces() {
    // updatePaintNode synchronizes with the GUI thread. Hit testing uses
    // only the polygons of the last painted frame, including section cuts.
    tiles.clear();
    faces.clear();
    if (instances.isEmpty() || width() < 2 || height() < 2) return;
    const auto &shell = instances.first();
    const double yaw = camera.value("yaw").toDouble(), pitch = camera.value("pitch").toDouble();
    const double c = std::cos(yaw), s = std::sin(yaw), t = std::sin(pitch), u = std::cos(pitch);
    const auto pan = camera.value("pan").toPointF();
    const bool physical = camera.value("physical").toBool(), isolated = camera.value("isolated").toBool();
    const double inset = camera.value("exploded").toBool() ? 0.14 : physical ? 0 : 0.0175;
    const double section = camera.value("section").toDouble();
    const auto selected = camera.value("selection").toString();
    const auto contributors = camera.value("contributors").toStringList();
    const QSet<QString> marked(contributors.cbegin(), contributors.cend());
    double x0 = 0, y0 = 0, z0 = 0, x1 = shell.a, y1 = shell.b, z1 = camera.value("layers").toDouble();
    if (physical) for (const auto &b : std::as_const(instances)) {
        x0 = std::min(x0, b.x); y0 = std::min(y0, b.y); z0 = std::min(z0, b.z);
        x1 = std::max(x1, b.x+b.a); y1 = std::max(y1, b.y+b.b); z1 = std::max(z1, b.z+b.d);
    }
    const double dx = x1-x0, dy = y1-y0, dz = z1-z0;
    const double scale = camera.value("zoom").toDouble() * 0.91 * std::min(
        width() / (std::abs(c)*dx + std::abs(s)*dy),
        height() / ((std::abs(s)*dx + std::abs(c)*dy)*t + dz*u));
    if (!std::isfinite(scale)) return;
    const QPointF center = boundingRect().center() + pan;
    const QPointF ex(scale*c, scale*s*t), ey(-scale*s, scale*c*t), ez(0, -scale*u);
    auto project = [&](const Box &b, double cut, double gap) {
        const auto origin = center + ex*(b.x + b.a*gap - x0-dx/2) + ey*(b.y + b.b*gap - y0-dy/2) + ez*(b.z + cut*gap - z0-dz/2);
        const auto a = ex*(b.a*(1-2*gap)), d = ey*(b.b*(1-2*gap)), h = ez*(cut*(1-2*gap));
        return std::array<QPointF,8>{origin,origin+a,origin+d,origin+a+d,origin+h,origin+a+h,origin+d+h,origin+a+d+h};
    };
    auto color = [&](const char *key) { return colors.value(key).value<QColor>(); };
    const auto base = project(shell, shell.d, 0);
    faces.append(Face{{base[0],base[1],base[3],base[2]}, {}, color("surface"), color("separator"), 1});
    // Floor grid: one hairline per slot row and column, so a schematic bin
    // reads as counted positions rather than a slab.
    if (!physical && shell.a <= 64 && shell.b <= 64) {
        const auto grid = color("separator");
        const auto foot = project(shell, 0, 0);
        const QPointF along = foot[1] - foot[0], across = foot[2] - foot[0];
        for (int i = 1; i < int(shell.a); ++i) {
            const auto a = foot[0] + along * (double(i) / shell.a);
            faces.append(Face{{a, a + across, a + across, a}, {}, grid, grid, 1});
        }
        for (int j = 1; j < int(shell.b); ++j) {
            const auto a = foot[0] + across * (double(j) / shell.b);
            faces.append(Face{{a, a + along, a + along, a}, {}, grid, grid, 1});
        }
    }
    struct Cell { const Box *box; double cut, depth; };
    QList<Cell> cells;
    cells.reserve(instances.size());
    for (qsizetype i = 1; i < instances.size(); ++i) {
        const auto &b = instances.at(i);
        if (isolated && b.id != selected) continue;
        if (!physical && b.z >= std::ceil(section*dz)) continue;
        const double cut = physical && section < 1 ? std::min(b.d, section*shell.d-b.z) : b.d;
        if (cut > 0) cells.append(Cell{&b,cut,(s*(b.x+b.a/2)+c*(b.y+b.b/2))*u+(b.z+cut/2)*t});
    }
    std::stable_sort(cells.begin(), cells.end(), [](const Cell &a, const Cell &b) { return a.depth < b.depth; });
    using Quad = std::array<int,4>;
    const std::array<Quad,3> sides{s >= 0 ? Quad{1,3,7,5} : Quad{0,2,6,4},
                                   c >= 0 ? Quad{2,3,7,6} : Quad{0,1,5,4}, Quad{4,5,7,6}};
    // Anonymous load is graphite so the identified and implicated items carry
    // the colour: identified mint, contributors amber, the selection lit in
    // text. Space past capacity is drawn as a coral outline, never a crate,
    // because the overflow belongs to the total, not to one item.
    const QColor inks[] = {color("faint"), color("mint"), color("coral")};
    // One light from above and in front: shaded side, lit side, top. The
    // steps are wide enough that a face's orientation reads at a glance.
    const double brightness[] = {0.56, 0.76, 1};
    const double graphite[] = {0.26, 0.38, 0.6};
    const auto outline = color("canvas"), highlight = color("text"), contributor = color("amber");
    faces.reserve(3*cells.size()+4);
    for (const auto &cell : std::as_const(cells)) {
        const auto &b = *cell.box;
        const auto p = project(b, cell.cut, inset);
        const int tone = std::clamp(b.tone,0,2);
        const bool chosen = !b.id.isEmpty() && b.id == selected;
        const bool implicated = !b.id.isEmpty() && marked.contains(b.id);
        const auto ink = implicated && tone != 2 ? contributor : inks[tone];
        for (int j = 0; j < 3; ++j) {
            const auto &q = sides[j];
            QPolygonF path{p[q[0]],p[q[1]],p[q[2]],p[q[3]]};
            const auto rect = path.boundingRect().intersected(boundingRect());
            if (rect.isEmpty()) continue;
            const auto light = tone == 0 && !implicated ? graphite[j] : brightness[j];
            const double alpha = b.empty ? 0.06 : tone == 2 ? 0.14 : 1;
            const auto fill = QColor::fromRgbF(ink.redF()*light,ink.greenF()*light,ink.blueF()*light,alpha);
            const auto edge = chosen ? highlight : tone == 2 ? inks[2] : outline;
            const int index = faces.size();
            faces.append(Face{std::move(path), b.id, fill, edge, chosen ? 2.0 : tone == 2 ? 1.5 : 0.8});
            for (int y = int(rect.top()/64); y <= int(rect.bottom()/64); ++y)
                for (int x = int(rect.left()/64); x <= int(rect.right()/64); ++x)
                    tiles[tile(x,y)].append(index);
        }
    }
    // The shell is the capacity: clear walls, with the rim drawn in text so
    // the limit reads like the wall on a gauge.
    const auto glass = QColor::fromRgbF(0.7,0.8,0.9,0.035);
    auto rim = color("text");
    rim.setAlphaF(0.55);
    for (const auto &q : sides)
        faces.append(Face{{base[q[0]],base[q[1]],base[q[2]],base[q[3]]}, {}, glass, q == sides[2] ? rim : color("faint"), q == sides[2] ? 1.5 : 1});
}

QSGNode *LoadSurface::updatePaintNode(QSGNode *old, UpdatePaintNodeData *) {
    projectFaces();
    if (faces.isEmpty()) {
        delete old;
        return nullptr;
    }
    if (window()->rendererInterface()->graphicsApi() == QSGRendererInterface::Software) {
        // The raster backend does not implement custom geometry. Rasterize at
        // logical resolution so scaling the desktop does not quadruple work.
        // Only composite the projected load. At high DPI the transparent
        // margins around a tall or narrow load otherwise cost a full frame.
        QRectF bounds;
        for (const auto &face : std::as_const(faces))
            bounds |= face.polygon.boundingRect();
        const QRectF target = QRectF(bounds.adjusted(-2, -2, 2, 2).toAlignedRect()).intersected(boundingRect());
        if (target.isEmpty()) {
            delete old;
            return nullptr;
        }
        const QSize size = target.toAlignedRect().size().boundedTo(QSize(2048,2048));
        QImage image(size, QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::transparent);
        QPainter painter(&image);
        painter.scale(size.width()/target.width(), size.height()/target.height());
        painter.translate(-target.topLeft());
        for (const auto &face : std::as_const(faces)) {
            painter.setBrush(face.fill);
            painter.setPen(QPen(face.edge, face.line > 1 ? face.line : 0));
            painter.drawPolygon(face.polygon);
        }
        painter.end();
        auto *node = old ? static_cast<QSGImageNode *>(old) : window()->createImageNode();
        node->setOwnsTexture(true);
        node->setTexture(window()->createTextureFromImage(image));
        node->setRect(target);
        node->setFiltering(QSGTexture::Linear);
        return node;
    }
    // Qt's opaque pass uses strict depth testing. At a shared depth the first
    // fragment wins, so submit solid quads front to back, outlines first.
    // Glass and everything behind a partial opacity must use painter order.
    auto *root = old ? old : new QSGNode;
    auto *next = root->firstChild();
    auto stream = [&](int first, int end, bool frontToBack) {
        auto *node = static_cast<QSGGeometryNode *>(next);
        if (node) {
            next = node->nextSibling();
        } else {
            node = new QSGGeometryNode;
            auto *geometry = new QSGGeometry(QSGGeometry::defaultAttributes_ColoredPoint2D(), 0);
            geometry->setDrawingMode(QSGGeometry::DrawTriangles);
            geometry->setVertexDataPattern(QSGGeometry::StreamPattern);
            node->setGeometry(geometry);
            node->setFlag(QSGNode::OwnsGeometry);
            auto *material = new QSGVertexColorMaterial;
            node->setMaterial(material);
            node->setFlag(QSGNode::OwnsMaterial);
            root->appendChildNode(node);
        }
        node->material()->setFlag(QSGMaterial::Blending, !frontToBack);
        node->markDirty(QSGNode::DirtyMaterial);
        const int count = (end - first) * 30;
        auto *geometry = node->geometry();
        if (geometry->vertexCount() != count) geometry->allocate(count);
        auto *vertex = geometry->vertexDataAsColoredPoint2D();
        if (frontToBack) vertex += count;
        auto quad = [&](QPointF a, QPointF b, QPointF c, QPointF d, QColor color) {
            const auto rgba = qPremultiply(color.rgba());
            if (frontToBack) vertex -= 6;
            auto *out = vertex;
            if (!frontToBack) vertex += 6;
            for (const auto &p : {a,b,c,a,c,d})
                (out++)->set(p.x(),p.y(),qRed(rgba),qGreen(rgba),qBlue(rgba),qAlpha(rgba));
        };
        for (int index = first; index < end; ++index) {
            const auto &face = faces.at(index);
            const auto &p = face.polygon;
            quad(p[0],p[1],p[2],p[3],face.fill);
            for (int i = 0; i < 4; ++i) {
                const auto a = p[i], b = p[(i+1)%4], delta = b-a;
                const auto normal = QPointF(-delta.y(),delta.x()) * (face.line / (2*std::max(0.001,QLineF(a,b).length())));
                quad(a-normal,b-normal,b+normal,a+normal,face.edge);
            }
        }
        geometry->markVertexDataDirty();
        node->markDirty(QSGNode::DirtyGeometry);
    };
    int split = 0;
    bool depth = window()->graphicsConfiguration().isDepthBufferEnabledFor2D();
    for (QQuickItem *item = this; depth && item; item = item->parentItem())
        depth = item->opacity() == 1;
    if (depth) {
        while (split < faces.size() && faces.at(split).fill.alpha() == 255 && faces.at(split).edge.alpha() == 255)
            ++split;
    }
    // Qt Quick can generate 16-bit indices even for non-indexed triangles.
    // Keep each node below that limit without cutting through a face.
    constexpr int batch = 1024;
    for (int i = 0; i < split; i += batch)
        stream(i, std::min(i + batch, split), true);
    for (int i = split; i < faces.size(); i += batch)
        stream(i, std::min(i + batch, int(faces.size())), false);
    while (next) {
        auto *unused = next;
        next = next->nextSibling();
        root->removeChildNode(unused);
        delete unused;
    }
    return root;
}
