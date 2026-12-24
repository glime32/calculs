#!/bin/sh
# Depuis le portable, après poser.sh : la file du PC fixe repart seule à l'ouverture de session, et les calculs
# lancés par leurs propres scripts s'affichent dès leur départ.   --retirer : défait tout.
# Dans les deux sens, la file en cours n'est pas arrêtée.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
FIXE=${CALCULS_HOTE:?mets CALCULS_HOTE=utilisateur@pc-fixe}
SSH="ssh -o BatchMode=yes -o ConnectTimeout=5"
if [ "$1" = --retirer ]; then
    $SSH $FIXE sh <<'E2'
cd ~/.config/systemd/user || exit 1
[ ! -e calculs.path ] || systemctl --user disable --now calculs.path
for f in default.target.wants/calculs.service calculs.service calculs.path *.service.d/calculs.conf; do
    if [ -e "$f" ] || [ -L "$f" ]; then rm "$f"; fi
done
systemctl --user daemon-reload && echo "retiré"
E2
    exit
fi
rsync -a --mkpath -e "$SSH" systemd/ $FIXE:.config/systemd/user/ || exit 1
$SSH $FIXE sh <<'E2'
mkdir -p ~/.local/state/calculs/a-venir ~/.config/systemd/user/default.target.wants
cd ~/.config/systemd/user || exit 1
for s in ~/.local/share/calculs/sondes/*; do
    [ -e "$s" ] || continue
    mkdir -p "${s##*/}.service.d"
    printf '[Unit]\nWants=calculs.service\nBefore=calculs.service\n' >"${s##*/}.service.d/calculs.conf"
done
# Lien fait à la main : « enable » refuse calculs.service tant qu'il tourne en unité provisoire.
ln -sfn ../calculs.service default.target.wants/calculs.service
systemctl --user daemon-reload && systemctl --user enable --now calculs.path && systemctl --user -q is-active calculs.path && echo "installé"
E2
