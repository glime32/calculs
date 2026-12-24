#!/bin/sh
# Installe le widget « Calculs du PC fixe » sur ce PC et le met dans la barre, avant le bouton du clavier.
# Plasma n'est pas relancé.
#   poser-widget.sh             installer ou mettre à jour (une mise à jour se voit au prochain démarrage de Plasma)
#   poser-widget.sh --remplacer mettre à jour, l'ôter de la barre et l'y remettre
#   poser-widget.sh --retirer   l'enlever de la barre et le désinstaller
ID=org.glime.calculs
SRC=$(dirname "$(readlink -f "$0")")/widget
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=/run/user/$(id -u)/bus}"
script() { qdbus6 org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript "$1"; }

if [ "$1" = --retirer ]; then
    script "for (const p of panels()) for (const w of p.widgets('$ID')) w.remove();"
    kpackagetool6 -t Plasma/Applet -r "$ID"
    exit
fi

if [ "$1" = --remplacer ]; then
    script "for (const p of panels()) for (const w of p.widgets('$ID')) w.remove();"
    sleep 1
fi
if kpackagetool6 -t Plasma/Applet -s "$ID" >/dev/null 2>&1; then a=-u; else a=-i; fi
kpackagetool6 -t Plasma/Applet $a "$SRC" || exit 1

# Posé dans le vide à gauche du clavier (60 % de la largeur) : la barre le range à cet endroit tout de suite.
pose=$(script "
for (const p of panels())
    if (p.widgets('org.glime.claudeusage').length && !p.widgets('$ID').length)
        print(p.addWidget('$ID', Math.round(screenGeometry(p.screen).width * 0.6), 10, 10, 10).id);
")
[ -n "$pose" ] || { echo "déjà dans la barre, ou barre introuvable"; exit 0; }
# la barre vient d'enregistrer son ordre : on écrit la place exacte, prise à son prochain démarrage
sleep 1
script "
for (const p of panels()) {
    const neuf = p.widgets('$ID').map(w => String(w.id))[0];
    if (!neuf) continue;
    p.currentConfigGroup = ['General'];
    const ordre = String(p.readConfig('AppletOrder')).split(';').filter(i => i && i !== neuf);
    const repere = p.widgets('org.kde.plasma.icon').concat(p.widgets('org.glime.claudeusage'))
        .map(w => ordre.indexOf(String(w.id))).filter(i => i >= 0);
    ordre.splice(Math.min(...repere), 0, neuf);
    p.writeConfig('AppletOrder', ordre.join(';'));
    p.reloadConfig();
    print('ordre de la barre : ' + ordre.join(';'));
}
"
