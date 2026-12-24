#!/bin/sh
# Depuis le portable : compile, puis copie « calcul », « calculs » sur le PC fixe et ici, et pose le widget
# dans la barre du fixe (ici : ./poser-widget.sh). Plasma n'est pas relancé.
# Aucun démarrage automatique : installer-calculs.sh s'en charge.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
FIXE=${CALCULS_HOTE:?mets CALCULS_HOTE=utilisateur@pc-fixe}
SSH="ssh -o BatchMode=yes -o ConnectTimeout=5"
cargo test --release -q && cargo build --release || exit 1
mkdir -p ~/.local/bin ~/.config/calculs
install -m 755 target/release/calcul ~/.local/bin/calcul && ln -sfn calcul ~/.local/bin/calculs
[ -s ~/.config/calculs/hotes ] || echo "$FIXE" >~/.config/calculs/hotes
rsync -a -e "$SSH" target/release/calcul $FIXE:.local/bin/calcul.neuf &&
    rsync -a --mkpath --delete -e "$SSH" widget poser-widget.sh $FIXE:.local/share/calculs/ &&
    $SSH $FIXE sh <<'E2'
mv ~/.local/bin/calcul.neuf ~/.local/bin/calcul && ln -sfn calcul ~/.local/bin/calculs && echo "posé sur le fixe"
sh ~/.local/share/calculs/poser-widget.sh
E2
