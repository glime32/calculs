# calculs

Une file pour les longs calculs d'un PC fixe, avec l'avancement et le temps restant, visibles d'un portable. [English version](README.md)

<p align="center"><img src="docs/terminal.png" width="720" alt="calculs dans un terminal, avec des tâches inventées"></p>

```sh
calcul rendu --estime 45m -- ./rendu.sh   # met dans la file (l'estimation est obligatoire)
calculs                                   # avancement, temps restant, file d'attente
calcul --arreter rendu                    # arrête
```

- Un gros calcul à la fois, dans l'ordre. Il est gelé pendant un jeu, puis reprend.
- L'avancement est lu chez ninja, cmake, cargo et Blender, ou écrit par la tâche dans `$CALCUL_AVANCEMENT`.
- Coupé par une extinction, il repart avec la même commande.
- Par défaut, rien de long ne tourne après 0 h 45, sauf avec `calcul --vas-y`.
- Un widget KDE Plasma affiche un anneau dans la barre, caché quand rien ne calcule.

Sur le portable, une ligne `utilisateur@machine` dans `~/.config/calculs/hotes` (clés SSH en place). Le dossier du calcul doit exister sur les deux machines.

## Installer

**Télécharger :** [dernière version](https://github.com/glime32/calculs/releases/latest), déjà compilé pour Linux x86-64.

```sh
git clone https://github.com/glime32/calculs
cd calculs
CALCULS_HOTE=utilisateur@fixe sh poser.sh             # compile, copie sur les deux machines
CALCULS_HOTE=utilisateur@fixe sh installer-calculs.sh # la file repart à l'ouverture de session
```

Il faut Rust, systemd et rsync sous Linux ; KDE Plasma 6 pour le widget.
