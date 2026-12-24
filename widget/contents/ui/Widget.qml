// Calculs du PC fixe : « calcul --attendre » dort et rend la main quand il y a du neuf, rien ne tourne entre-temps.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami

Contenu {
    id: root

    readonly property string outil: "\"$HOME/.local/bin/calcul\" --attendre "
    property string cle: "rien"
    property var calculs: []
    property var attente: []
    property var tout: null
    // faux : la barre montre la première tâche au lieu de toute la file
    readonly property bool barreTout: true
    readonly property var barre: barreTout && tout ? tout : premier
    property var finis: []
    property double recu: 0
    property int echecs: 0

    readonly property var premier: calculs.length ? calculs[0] : null
    readonly property string resume: {
        const t = [];
        if (calculs.length)
            t.push(calculs.length + " en cours");
        if (attente.length)
            t.push(attente.length + " en attente");
        if (tout && t.length)
            t.push("fini vers " + heure(tout.reste));
        return t.join(", ") || "rien en cours";
    }

    Plasmoid.icon: "computer"
    Plasmoid.status: calculs.length || attente.length || expanded ? PlasmaCore.Types.ActiveStatus : PlasmaCore.Types.HiddenStatus
    toolTipMainText: "PC fixe : " + resume
    toolTipSubText: calculs.map(c => c.titre + " : " + reste(c)).join("\n")
    toolTipTextFormat: Text.PlainText

    P5Support.DataSource {
        id: commande
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            disconnectSource(source);
            const vif = source.endsWith(" vif");
            const ok = root.lu(data["stdout"] || "");
            if (vif) {
                if (ok && root.expanded)
                    Qt.callLater(root.guetterVif);
                return;
            }
            root.echecs = ok ? 0 : root.echecs + 1;
            // PC fixe éteint : une minute, puis toutes les cinq minutes
            relance.interval = ok ? 200 : root.echecs < 3 ? 60000 : 300000;
            relance.restart();
        }
    }

    Timer {
        id: relance
        interval: 200
        running: true
        onTriggered: commande.connectSource(root.outil + root.cle)
    }

    function guetterVif() {
        commande.connectSource(outil + cle + " vif");
    }
    onExpandedChanged: {
        const ouverte = expanded;
        if (ouverte)
            guetterVif();
    }

    function lu(texte) {
        let e;
        try {
            e = JSON.parse(texte);
            if (!e.cle)
                throw new Error("version trop ancienne de calcul");
        } catch (err) {
            cle = "rien";
            calculs = [];
            attente = [];
            return false;
        }
        recu = Date.now();
        cle = e.cle;
        calculs = e.calculs;
        attente = e.attente;
        tout = e.tout || null;
        const minuit = new Date().setHours(0, 0, 0, 0) / 1000;
        finis = e.finis.filter(f => f.quand >= minuit);
        return true;
    }

    function duree(s) {
        const m = Math.round(s / 60);
        if (m < 60)
            return m < 1 ? "<1m" : m + "m";
        return Math.floor(m / 60) + "h" + (m % 60 ? String(m % 60).padStart(2, "0") : "");
    }
    // « ≈ » : estimé, pas mesuré
    function environ(sure) {
        return sure ? "" : "≈";
    }
    function heure(dans) {
        const fin = new Date(recu + dans * 1000);
        return fin.getHours() + "h" + String(fin.getMinutes()).padStart(2, "0");
    }
    function pourcent(c) {
        return Math.floor(c.part * 100);
    }
    function reste(c) {
        if (c.pause !== null)
            return "en pause";
        return "reste " + environ(c.sure) + duree(c.reste);
    }
    function sousReste(c) {
        if (c.pause !== null)
            return c.pause;
        return "fini vers " + heure(c.reste);
    }
    function enCours(e) {
        const t = e.texte || "en cours";
        const nom = t.charAt(0).toUpperCase() + t.slice(1);
        return e.total > 1 ? nom + " : " + e.fait.toLocaleString(Qt.locale(), "f", 0) + " sur " + e.total.toLocaleString(Qt.locale(), "f", 0) : nom;
    }

    preferredRepresentation: compactRepresentation
    compactRepresentation: MouseArea {
        id: barre
        readonly property int base: Math.min(height, Kirigami.Units.iconSizes.smallMedium)
        Layout.minimumWidth: ligne.implicitWidth
        Layout.preferredWidth: Layout.minimumWidth
        Layout.maximumWidth: Layout.minimumWidth
        Layout.fillHeight: true
        onClicked: root.expanded = !root.expanded

        RowLayout {
            id: ligne
            anchors.centerIn: parent
            spacing: Math.round(Kirigami.Units.smallSpacing / 2)
            Kirigami.Icon {
                source: Qt.resolvedUrl("../icons/pc-fixe.svg")
                isMask: true
                color: Kirigami.Theme.highlightColor
                Layout.preferredWidth: barre.base
                Layout.preferredHeight: Layout.preferredWidth
                // le dessin n'occupe que le milieu de son carré
                Layout.leftMargin: -Math.round(Layout.preferredWidth * 0.2)
                Layout.rightMargin: Layout.leftMargin
            }
            Anneau {
                visible: root.premier !== null
                valeur: root.barre ? root.pourcent(root.barre) : -1
                Layout.preferredWidth: Math.round(barre.base * 0.78)
                Layout.preferredHeight: Layout.preferredWidth
            }
            PlasmaComponents.Label {
                text: {
                    // rien ne tourne mais la file attend : c'est aussi une pause
                    const c = root.premier;
                    if (!c || c.pause !== null)
                        return "||";
                    return root.environ(root.barre.sure) + root.duree(root.barre.reste);
                }
                visible: text !== ""
                color: Kirigami.Theme.highlightColor
                font.pixelSize: Math.max(10, Math.round(barre.base * 0.55))
                font.weight: Font.DemiBold
                font.features: ({ "tnum": 1 })
            }
        }
    }

    fullRepresentation: Carte { w: root }
}
