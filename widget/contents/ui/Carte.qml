import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami

Item {
    id: carte
    required property var w
    readonly property int marge: Kirigami.Units.largeSpacing + Kirigami.Units.smallSpacing
    readonly property color gris: Kirigami.Theme.disabledTextColor

    Layout.preferredWidth: Kirigami.Units.gridUnit * 22
    Layout.minimumWidth: Layout.preferredWidth
    Layout.maximumWidth: Layout.preferredWidth
    Layout.preferredHeight: colonne.implicitHeight + 2 * marge
    Layout.minimumHeight: Layout.preferredHeight
    Layout.maximumHeight: Layout.preferredHeight

    component Mot: PlasmaComponents.Label {
        textFormat: Text.PlainText
        elide: Text.ElideRight
        font.features: ({ "tnum": 1 })
    }
    // un nom à gauche, une valeur à droite
    component Ligne: RowLayout {
        property alias nom: gauche.text
        property alias valeur: droite.text
        property alias couleur: gauche.color
        property bool titre: false
        spacing: Kirigami.Units.largeSpacing
        Mot { id: gauche; Layout.fillWidth: true; font.weight: parent.titre ? Font.DemiBold : Font.Normal }
        Mot { id: droite; color: carte.gris }
    }

    ColumnLayout {
        id: colonne
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: carte.marge }
        spacing: Kirigami.Units.largeSpacing

        Ligne {
            Layout.fillWidth: true
            titre: true
            nom: "PC fixe"
            valeur: carte.w.resume
        }

        Repeater {
            model: carte.w.calculs
            Rectangle {
                id: bloc
                required property var modelData
                readonly property var c: modelData
                readonly property var etape: c.etapes[c.etape] || ({})
                Layout.fillWidth: true
                implicitHeight: dedans.implicitHeight + 2 * carte.marge
                radius: Kirigami.Units.cornerRadius
                color: Qt.alpha(Kirigami.Theme.textColor, 0.04)
                border.color: Qt.alpha(Kirigami.Theme.highlightColor, 0.4)

                ColumnLayout {
                    id: dedans
                    anchors { fill: parent; margins: carte.marge }
                    spacing: Kirigami.Units.smallSpacing * 2

                    Ligne {
                        Layout.fillWidth: true
                        titre: true
                        nom: bloc.c.titre
                        valeur: bloc.c.etapes.length > 1 ? "étape " + (bloc.c.etape + 1) + " sur " + bloc.c.etapes.length : ""
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Mot {
                            Layout.fillWidth: true
                            readonly property int pct: carte.w.pourcent(bloc.c)
                            text: carte.w.environ(bloc.c.part_sure) + pct + "%"
                            font.pixelSize: Math.round(Kirigami.Theme.defaultFont.pixelSize * 2.1)
                            font.weight: Font.DemiBold
                        }
                        ColumnLayout {
                            spacing: 0
                            Mot { Layout.alignment: Qt.AlignRight; text: carte.w.reste(bloc.c); font.weight: Font.DemiBold }
                            Mot { Layout.alignment: Qt.AlignRight; text: carte.w.sousReste(bloc.c); color: carte.gris; visible: text !== "" }
                        }
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 6
                        radius: 3
                        color: Qt.alpha(Kirigami.Theme.highlightColor, 0.25)
                        Rectangle {
                            height: parent.height
                            radius: 3
                            width: Math.round(parent.width * Math.max(0, carte.w.pourcent(bloc.c)) / 100)
                            color: Kirigami.Theme.highlightColor
                        }
                    }
                    Mot {
                        Layout.fillWidth: true
                        text: carte.w.enCours(bloc.etape)
                    }
                }
            }
        }

        Mot { visible: carte.w.attente.length > 0; text: "En attente"; color: carte.gris; Layout.topMargin: Kirigami.Units.smallSpacing }
        Repeater {
            model: carte.w.attente
            RowLayout {
                required property var modelData
                required property int index
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing
                Mot { text: index + 1; color: carte.gris; Layout.preferredWidth: Kirigami.Units.gridUnit }
                Ligne {
                    Layout.fillWidth: true
                    nom: modelData.titre
                    valeur: carte.w.environ(modelData.sure) + carte.w.duree(modelData.prevu) + ", vers " +carte.w.heure(modelData.fin)
                }
            }
        }

        Mot { visible: carte.w.finis.length > 0; text: "Finis aujourd'hui"; color: carte.gris; Layout.topMargin: Kirigami.Units.smallSpacing }
        Repeater {
            model: carte.w.finis
            Ligne {
                required property var modelData
                Layout.fillWidth: true
                nom: modelData.titre
                couleur: modelData.code === "0" ? carte.gris : Kirigami.Theme.textColor
                valeur: modelData.code === "0" ? carte.w.duree(modelData.duree) : "pas fini"
            }
        }
    }
}
