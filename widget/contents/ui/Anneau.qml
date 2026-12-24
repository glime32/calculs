// Anneau redessiné seulement quand la valeur change.
import QtQuick
import QtQuick.Shapes
import org.kde.kirigami as Kirigami

Item {
    id: g
    property int valeur: -1
    readonly property color trait: Kirigami.Theme.highlightColor
    readonly property real epaisseur: Math.max(2, Math.round(width / 8))
    readonly property real r: (width - epaisseur) / 2

    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: Qt.alpha(Kirigami.Theme.highlightColor, 0.25)
            strokeWidth: g.epaisseur
            fillColor: "transparent"
            PathAngleArc { centerX: g.width / 2; centerY: g.height / 2; radiusX: g.r; radiusY: g.r; startAngle: 0; sweepAngle: 360 }
        }
        ShapePath {
            strokeColor: g.valeur > 0 ? Kirigami.Theme.highlightColor : "transparent"
            strokeWidth: g.epaisseur
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathAngleArc {
                centerX: g.width / 2; centerY: g.height / 2; radiusX: g.r; radiusY: g.r
                startAngle: -90
                sweepAngle: 3.6 * Math.min(100, Math.max(0, g.valeur))
            }
        }
    }
    TextMetrics { id: tm; font: chiffre.font; text: chiffre.text }
    Text {
        id: chiffre
        x: Math.round((g.width - tm.tightBoundingRect.width) / 2 - tm.tightBoundingRect.x)
        y: Math.round((g.height - tm.tightBoundingRect.height) / 2 - tm.tightBoundingRect.y - baselineOffset)
        text: g.valeur < 0 ? "?" : g.valeur
        color: g.trait
        font.family: Kirigami.Theme.defaultFont.family
        font.pixelSize: Math.max(7, Math.round(g.width * (g.valeur >= 100 ? 0.36 : 0.48)))
        font.weight: Font.Bold
        font.features: ({ "tnum": 1 })
    }
}
