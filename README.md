# calculs

A queue for long jobs on a desktop PC, with progress and time left, visible from a laptop. [Version française](README.fr.md)

<p align="center"><img src="docs/terminal.png" width="720" alt="calculs in a terminal, with made-up jobs"></p>

```sh
calcul render --estime 45m -- ./render.sh   # queue a job (an estimate is required)
calculs                                     # progress, time left, waiting list
calcul --arreter render                     # stop it
```

- One big job at a time, in order. It freezes while a game runs and resumes after.
- Progress is read from ninja, cmake, cargo and Blender, or written by the job to `$CALCUL_AVANCEMENT`.
- A job cut by a shutdown starts again with the same command.
- By default nothing long runs past 00:45, unless you say `calcul --vas-y`.
- A KDE Plasma widget shows a ring in the panel, hidden when nothing runs.

On the laptop, put one `user@host` per line in `~/.config/calculs/hotes` (SSH keys set up). The job's folder must exist on both machines. The interface is in French.

## Install

**Download:** [latest release](https://github.com/glime32/calculs/releases/latest), built for Linux x86-64.

```sh
git clone https://github.com/glime32/calculs
cd calculs
CALCULS_HOTE=user@desktop sh poser.sh             # build, copy to both machines
CALCULS_HOTE=user@desktop sh installer-calculs.sh # resume the queue at login
```

You need Rust, systemd and rsync on Linux; KDE Plasma 6 for the widget.
