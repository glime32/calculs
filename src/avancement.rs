use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Etape {
    pub fait: u64,
    /// 0 : on ne sait pas combien il y en a.
    pub total: u64,
    pub prevu: Option<f64>,
    /// Prévu à vue de nez (« ~1200 ») : sert au temps restant, jamais au pourcentage.
    pub estime: bool,
    pub texte: String,
}

impl Etape {
    pub fn finie(&self) -> bool {
        self.total > 0 && self.fait >= self.total
    }
    fn part(&self) -> f64 {
        if self.total == 0 { 0.0 } else { self.fait.min(self.total) as f64 / self.total as f64 }
    }
}

/// Une ligne par étape : FAIT TOTAL PRÉVU TEXTE (prévu en secondes, « ~600 » si c'est estimé, « ? » si inconnu),
/// et si besoin une ligne « pause RAISON », ou « pause » seul si on ne sait pas pourquoi.
pub fn lire_etapes(texte: &str) -> (Vec<Etape>, Option<String>) {
    let (mut etapes, mut pause) = (Vec::new(), None);
    for l in texte.lines() {
        if let Some(raison) = l.strip_prefix("pause") {
            pause = Some(raison.trim().to_string());
            continue;
        }
        let mut mots = l.splitn(4, ' ');
        let (Some(f), Some(t), Some(p)) = (mots.next(), mots.next(), mots.next()) else { continue };
        // « 12000000000o » : un téléchargement compté en octets, montré en Mo
        let en_octets = t.ends_with('o');
        let lire = |m: &str| m.trim_end_matches('o').parse::<u64>().map(|n| if en_octets { n / 1_000_000 } else { n });
        let (Ok(fait), Ok(total)) = (lire(f), lire(t)) else { continue };
        let mut texte = mots.next().unwrap_or("").trim().to_string();
        if en_octets {
            texte += ", en Mo";
        }
        let prevu = p.trim_start_matches('~').parse().ok();
        // un script qui ajoute ses lignes au lieu de remplacer le fichier : la dernière compte
        if etapes.last().is_some_and(|e: &Etape| e.texte == texte && e.total == total) {
            etapes.pop();
        }
        etapes.push(Etape { fait, total, prevu, estime: p.starts_with('~'), texte });
    }
    (etapes, pause)
}

/// « [12/340] … » (ninja, siso, cmake) ou « Building [==>  ] 12/340: … » (cargo)
pub fn lire_ligne(ligne: &str) -> Option<(u64, u64)> {
    let l = sans_couleurs(ligne);
    let l = l.trim_start();
    let compte = match l.strip_prefix("Building [") {
        Some(r) => r.split_once("] ")?.1.split([':', ' ']).next()?,
        None => l.strip_prefix('[')?.split_once(']')?.0,
    };
    let (f, t) = compte.split_once('/')?;
    let (f, t) = (f.trim().parse().ok()?, t.trim().parse().ok()?);
    (t > 0 && f <= t).then_some((f, t))
}

fn sans_couleurs(s: &str) -> String {
    let (mut r, mut dans) = (String::new(), false);
    for c in s.chars() {
        match c {
            '\x1b' => dans = true,
            _ if dans => dans = !c.is_ascii_alphabetic(),
            _ => r.push(c),
        }
    }
    r
}

/// Une durée prévue : « sûre » si elle vient d'une vraie mesure, sinon elle s'affiche avec « ≈ ».
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duree {
    pub s: f64,
    pub sure: bool,
}

/// Ce qui reste d'une durée prévue. Dépassée, elle s'allonge : on compte encore autant que le retard pris.
pub fn restant(prevue: f64, ecoule: f64) -> f64 {
    (prevue - ecoule).max(prevue * 0.05).max(ecoule - prevue)
}

pub fn mediane(durees: &[f64]) -> Option<f64> {
    let mut v: Vec<f64> = durees.iter().copied().filter(|d| *d >= 1.0).collect();
    v.sort_by(f64::total_cmp);
    if v.is_empty() { durees.first().map(|_| 1.0) } else { Some(v[v.len() / 2]) }
}

/// Ce qu'on a vu avancer dans l'étape en cours. Le temps ne compte pas les pauses.
#[derive(Default)]
pub struct Rythme {
    pub etape: String,
    total: u64,
    pub actif: f64,
    /// L'étape a commencé sous nos yeux : sa durée peut servir la prochaine fois.
    pub entiere: bool,
    /// Une seule ligne dont le nom change en route : des étapes inégales, pas des morceaux pareils.
    pub inegales: bool,
    /// Une seule ligne, mais des étapes comptées chacune à sa façon : le compte affiché n'est pas celui du tout.
    pub plusieurs: bool,
    points: Vec<(f64, u64)>,
    /// Suivi pris en route : temps déjà passé sur le morceau en cours.
    pub retard: f64,
}

#[derive(Debug, PartialEq)]
pub struct Estimation {
    pub part: f64,
    pub part_sure: bool,
    pub reste: f64,
    pub sure: bool,
}

const FENETRE: f64 = 600.0;

impl Rythme {
    pub fn repris(etape: &str, actif: f64, inegales: bool, plusieurs: bool) -> Rythme {
        Rythme { etape: etape.into(), actif, inegales, plusieurs, ..Default::default() }
    }

    /// Rend (texte, durée) quand une étape vue en entier vient de finir.
    pub fn suivre(&mut self, e: &Etape, seule: bool, dt: f64, debut_du_calcul: bool) -> Option<(String, f64)> {
        let mut finie = None;
        if self.etape != e.texte || self.points.is_empty() {
            let premiere = self.points.is_empty();
            if !premiere && self.entiere {
                finie = Some((self.etape.clone(), self.actif));
            }
            let change = seule && !premiere && !self.etape.is_empty();
            let inegales = self.inegales || (change && self.total == e.total);
            let plusieurs = self.plusieurs || (change && self.total != e.total);
            // repris après un redémarrage du suivi : même étape, on garde son temps
            let actif = if premiere && self.etape == e.texte { self.actif } else { 0.0 };
            let retard = if premiere { self.retard } else { 0.0 };
            *self = Rythme { etape: e.texte.clone(), actif, entiere: !premiere || debut_du_calcul, inegales, plusieurs, retard, ..Default::default() };
        } else {
            self.actif += dt;
        }
        // nouvelle passe : l'ancien rythme ne vaut plus rien. Un total qui bouge un peu est normal (siso le corrige en route).
        if self.total.abs_diff(e.total) * 10 > self.total || self.points.last().is_some_and(|p| e.fait < p.1) {
            self.points.clear();
        }
        self.total = e.total;
        if self.points.last().is_none_or(|p| p.1 != e.fait) {
            self.points.push((self.actif - std::mem::take(&mut self.retard), e.fait));
        }
        while self.points.len() > 4 && self.actif - self.points[1].0 > FENETRE {
            self.points.remove(0);
        }
        finie
    }

    /// Le temps d'un morceau sur les dernières minutes.
    fn vitesse(&self) -> Option<f64> {
        let (&(t0, f0), &(t1, f1)) = (self.points.first()?, self.points.last()?);
        // un compteur qui défile (ninja) : quelques secondes ne disent rien de la suite
        let assez = if self.total < 500 { t1 > t0 } else { t1 - t0 >= 60.0 };
        (f1 > f0 && assez && self.actif >= 10.0).then(|| (t1 - t0) / (f1 - f0) as f64)
    }

    /// Un téléchargement, en Mo. Débit des dernières minutes s'il y en a deux au moins, sinon moyenne depuis le début.
    /// Taille annoncée dépassée : elle ne dit plus rien, il ne reste que la durée prévue.
    pub fn estimer_octets(&self, fait: u64, taille: u64, prevue: f64, ecoule: f64) -> Estimation {
        let (t0, f0) = self.points.first().copied().unwrap_or((self.actif, fait));
        let vu = self.actif - t0;
        let un = if vu >= 120.0 && fait > f0 { vu / (fait - f0) as f64 } else { ecoule / fait.max(1) as f64 };
        let (part, reste) = if fait == 0 || fait >= taille {
            let reste = restant(prevue, ecoule);
            (ecoule / (ecoule + reste).max(1.0), reste)
        } else {
            (fait as f64 / taille as f64, (taille - fait) as f64 * un)
        };
        Estimation { part: part.min(0.99), part_sure: false, reste, sure: false }
    }

    /// Les morceaux qui restent, celui en cours compris : lui seul s'allonge s'il traîne.
    fn morceaux(&self, e: &Etape, un: f64) -> f64 {
        let n = e.total - e.fait.min(e.total);
        let attente = self.actif - self.points.last().map_or(0.0, |p| p.0);
        restant(un, attente) + n.saturating_sub(1) as f64 * un
    }

    /// `passages` : durée de chaque étape les fois d'avant ; `tout` : durée prévue du calcul entier ; `ecoule` : son temps déjà passé.
    pub fn estimer(&self, etapes: &[Etape], passages: &HashMap<String, f64>, tout: Duree, ecoule: f64) -> Estimation {
        let Some(i) = etapes.iter().position(|e| !e.finie()) else {
            // tout est fait, la commande se termine
            let attente = self.actif - self.points.last().map_or(0.0, |p| p.0);
            if etapes.len() == 1 && tout.s > ecoule * 1.2 {
                // « 96 sur 96 », mais bien plus court que prévu : ce n'était qu'une étape
                return Estimation { part: ecoule / tout.s, part_sure: false, reste: tout.s - ecoule, sure: false };
            }
            return Estimation { part: 0.99, part_sure: true, reste: attente.max(1.0), sure: false };
        };
        let e = &etapes[i];
        if etapes.len() == 1 {
            let x = self.estimer_seule(e, tout, ecoule);
            // ce que dit l'étape ne vaut pour tout le calcul que si elle est seule
            let noms = passages.keys().filter(|t| !t.is_empty() && *t != "TOTAL").count();
            let une_etape = self.plusieurs || (noms > 1 && !self.inegales) || ecoule + x.reste < tout.s / 2.0;
            if e.total == 0 || !une_etape {
                return x;
            }
            let reste = restant(tout.s.max(ecoule + x.reste), ecoule).max(x.reste);
            return Estimation { part: (ecoule / (ecoule + reste)).min(0.99), part_sure: false, reste, sure: false };
        }

        let connue = |e: &Etape| {
            let avant = passages.get(&e.texte).map(|s| Duree { s: *s, sure: true });
            avant.or(e.prevu.map(|s| Duree { s, sure: !e.estime }))
        };
        let connues: f64 = etapes.iter().filter_map(connue).map(|d| d.s).sum();
        let inconnues = etapes.iter().filter(|e| connue(e).is_none()).count().max(1) as f64;
        let duree = |e: &Etape| connue(e).unwrap_or(Duree { s: ((tout.s - connues) / inconnues).max(tout.s * 0.05), sure: false });

        let d = duree(e);
        let (fait, reste, sure) = if e.total > 0 {
            let vu = self.vitesse();
            let un = vu.unwrap_or(d.s / e.total as f64);
            (e.fait as f64 * un, self.morceaux(e, un), vu.is_some() || d.sure)
        } else {
            (self.actif, restant(d.s, self.actif), d.sure && self.actif < d.s)
        };
        let fait = fait + etapes[..i].iter().map(|e| duree(e).s).sum::<f64>();
        let reste = reste + etapes[i + 1..].iter().map(|e| duree(e).s).sum::<f64>();
        let sure = sure && etapes[i + 1..].iter().all(|e| duree(e).sure);
        let part = (fait / (fait + reste).max(1.0)).min(0.99);
        Estimation { part, part_sure: sure && etapes[..i].iter().all(|e| duree(e).sure), reste, sure }
    }

    fn estimer_seule(&self, e: &Etape, tout: Duree, ecoule: f64) -> Estimation {
        let part = e.part();
        if e.total > 0
            && !self.inegales
            && let Some(un) = self.vitesse()
        {
            return Estimation { part, part_sure: true, reste: self.morceaux(e, un), sure: true };
        }
        // temps passé et part faite, d'autant plus crus qu'on est avancé
        let prevue = if e.fait > 0 { part * (ecoule / part) + (1.0 - part) * tout.s } else { tout.s };
        let reste = restant(prevue, ecoule);
        if e.total > 0 && !self.inegales {
            return Estimation { part, part_sure: true, reste, sure: false };
        }
        let part = (ecoule / (ecoule + reste).max(1.0)).min(0.99);
        Estimation { part, part_sure: false, reste, sure: tout.sure && e.fait == 0 && ecoule < tout.s }
    }
}

#[cfg(test)]
mod essais {
    use super::*;

    const RIEN: Duree = Duree { s: 1000.0, sure: false };

    fn etape(fait: u64, total: u64, prevu: Option<f64>, texte: &str) -> Etape {
        Etape { fait, total, prevu, estime: false, texte: texte.into() }
    }

    #[test]
    fn lignes_connues() {
        assert_eq!(lire_ligne("[12/340] CXX obj/base.o"), Some((12, 340)));
        assert_eq!(lire_ligne("\x1b[1m   Building\x1b[0m [====>    ] 45/120: serde, libc"), Some((45, 120)));
        assert_eq!(lire_ligne("Compiling libc v0.2 [12/34]"), None);
        assert_eq!(lire_ligne("[error/x] rien"), None);
        let (e, _) = lire_etapes("12000000000o 35000000000o ~3600 sources");
        assert_eq!((e[0].fait, e[0].total, e[0].texte.as_str()), (12000, 35000, "sources, en Mo"));
        let (e, _) = lire_etapes("1 96 ~720 mesures\n2 96 ~700 mesures\n0 3 ? tri\n");
        assert_eq!(e.iter().map(|e| (e.fait, e.total)).collect::<Vec<_>>(), [(2, 96), (0, 3)]);
    }

    #[test]
    fn une_estimation_depassee_s_allonge() {
        assert_eq!(restant(600.0, 100.0), 500.0);
        assert_eq!(restant(600.0, 600.0), 30.0);
        assert_eq!(restant(600.0, 900.0), 300.0);
        assert_eq!(restant(120.0, 720.0), 600.0);
    }

    #[test]
    fn rythme_et_pause() {
        let mut r = Rythme::default();
        for i in 0..=5 {
            r.suivre(&etape(i, 18, None, "images"), true, if i == 0 { 0.0 } else { 200.0 }, true);
        }
        let e = [etape(5, 18, None, "images")];
        let reste = |r: &Rythme| r.estimer(&e, &HashMap::new(), RIEN, 1000.0).reste.round();
        assert_eq!(reste(&r), 2600.0);
        // gelé : dt nul, rien ne bouge
        r.suivre(&e[0], true, 0.0, true);
        assert_eq!(reste(&r), 2600.0);
        r.suivre(&e[0], true, 150.0, true);
        assert_eq!(reste(&r), 2450.0);
        // l'image traîne : elle seule s'allonge
        r.suivre(&e[0], true, 450.0, true);
        assert_eq!(reste(&r), 2800.0);
        assert!(r.estimer(&e, &HashMap::new(), RIEN, 1000.0).sure);
    }

    #[test]
    fn jamais_inconnu() {
        let mut r = Rythme::default();
        let e = [etape(0, 0, None, "")];
        r.suivre(&e[0], true, 0.0, true);
        r.suivre(&e[0], true, 250.0, true);
        let x = r.estimer(&e, &HashMap::new(), RIEN, 250.0);
        assert_eq!(x, Estimation { part: 0.25, part_sure: false, reste: 750.0, sure: false });
        let x = r.estimer(&e, &HashMap::new(), Duree { s: 1000.0, sure: true }, 1600.0);
        assert_eq!((x.reste, x.sure), (600.0, false));
    }

    #[test]
    fn telechargement() {
        // vu le 23/12 : suivi relancé depuis une minute, disque presque muet, « reste 1 h 23 » pour 1 366 Mo
        let mut r = Rythme::default();
        for (fait, dt) in [(38620, 0.0), (38630, 30.0), (38634, 30.0)] {
            r.suivre(&etape(fait, 40000, None, "téléchargement"), true, dt, false);
        }
        let x = r.estimer_octets(38634, 40000, 3600.0, 2400.0);
        assert_eq!((x.reste.round(), (x.part * 100.0).round()), (85.0, 97.0));
        // 40 Go annoncés, déjà 41 : la durée prévue prend le relais
        let x = r.estimer_octets(40971, 40000, 3600.0, 2400.0);
        assert_eq!((x.reste, (x.part * 100.0).round()), (1200.0, 67.0));
        // le débit des dernières minutes : 1 000 Mo en 200 s
        let mut r = Rythme::default();
        r.suivre(&etape(10000, 40000, None, "téléchargement"), true, 0.0, false);
        r.suivre(&etape(11000, 40000, None, "téléchargement"), true, 200.0, false);
        assert_eq!(r.estimer_octets(11000, 40000, 3600.0, 9000.0).reste, 5800.0);
    }

    #[test]
    fn suivi_pris_en_route() {
        let mut r = Rythme::repris("images", 700.0, false, false);
        r.retard = 400.0;
        let e = [etape(3, 9, None, "images")];
        r.suivre(&e[0], true, 0.0, false);
        // 300 s par image prévues, 400 s déjà passées sur la quatrième
        let x = [etape(1, 1, Some(5.0), "a"), etape(3, 9, Some(2700.0), "images")];
        assert_eq!(r.estimer(&x, &HashMap::new(), RIEN, 700.0).reste, 1600.0);
    }

    #[test]
    fn une_etape_n_est_pas_le_tout() {
        // vu le 23/12 : « 99 » et « <1m » pour une étape, alors qu'il restait beaucoup de travail
        let heure = Duree { s: 3600.0, sure: false };
        let mut r = Rythme::default();
        r.suivre(&etape(0, 96, None, "mesures"), true, 0.0, true);
        r.suivre(&etape(90, 96, None, "mesures"), true, 270.0, true);
        let x = r.estimer(&[etape(90, 96, None, "mesures")], &HashMap::new(), heure, 270.0);
        assert_eq!((x.reste, x.sure, (x.part * 1000.0).round()), (3330.0, false, 75.0));
        r.suivre(&etape(96, 96, None, "mesures"), true, 20.0, true);
        let x = r.estimer(&[etape(96, 96, None, "mesures")], &HashMap::new(), heure, 290.0);
        assert_eq!(x.reste, 3310.0);
        r.suivre(&etape(1, 40, None, "comparaison"), true, 10.0, true);
        assert!(r.plusieurs);
        // la même compilation, prévue à peu près juste : sa vitesse vaut pour le tout
        let mut r = Rythme::default();
        r.suivre(&etape(0, 1000, None, "fichiers"), true, 0.0, true);
        r.suivre(&etape(500, 1000, None, "fichiers"), true, 1500.0, true);
        let x = r.estimer(&[etape(500, 1000, None, "fichiers")], &HashMap::new(), heure, 1500.0);
        assert_eq!((x.reste, x.part, x.sure), (1500.0, 0.5, true));
    }

    #[test]
    fn etapes_inegales() {
        // une ligne à la fois, le nom change : 4 faites sur 8, une demi-heure passée, trois heures prévues
        let mut r = Rythme::default();
        r.suivre(&etape(3, 8, None, "patchs"), true, 0.0, true);
        r.suivre(&etape(4, 8, None, "dépendances"), true, 60.0, true);
        assert!(r.inegales);
        let x = r.estimer(&[etape(4, 8, None, "dépendances")], &HashMap::new(), Duree { s: 10800.0, sure: false }, 1800.0);
        assert_eq!((x.reste, x.sure, x.part_sure), (5400.0, false, false));
        assert_eq!((x.part * 100.0).round(), 25.0);
    }

    #[test]
    fn plusieurs_etapes() {
        let mut r = Rythme::default();
        let e = [etape(1, 1, None, "a"), etape(2, 9, None, "b"), etape(0, 9, Some(60.0), "c"), etape(0, 0, None, "d")];
        r.suivre(&e[1], false, 0.0, false);
        let passages = HashMap::from([("a".into(), 40.0), ("b".into(), 900.0)]);
        let x = r.estimer(&e, &passages, RIEN, 240.0);
        // b : 7 morceaux de 100 s ; c : 60 s ; d, inconnue : 5 % des 1000 s prévues au moins
        assert_eq!((x.reste.round(), x.sure), (810.0, false));
        let sues = HashMap::from([("a".into(), 40.0), ("b".into(), 900.0), ("d".into(), 10.0)]);
        let x = r.estimer(&e, &sues, RIEN, 240.0);
        assert_eq!((x.reste.round(), x.sure, (x.part * 100.0).round()), (770.0, true, 24.0));
    }

    #[test]
    fn total_qui_bouge() {
        let mut r = Rythme::default();
        for i in 0..=10 {
            r.suivre(&etape(100 * i, 5000 - i, None, "x"), true, 6.0, false);
        }
        let x = r.estimer(&[etape(1000, 4990, None, "x")], &HashMap::new(), Duree { s: 300.0, sure: false }, 60.0);
        assert_eq!(x.reste.round(), 239.0);
    }

    #[test]
    fn passage_note_une_fois_fini() {
        let mut r = Rythme::default();
        assert_eq!(r.suivre(&etape(0, 2, None, "a"), false, 0.0, true), None);
        assert_eq!(r.suivre(&etape(1, 2, None, "a"), false, 30.0, true), None);
        assert_eq!(r.suivre(&etape(0, 0, None, "b"), false, 3.0, true), Some(("a".into(), 30.0)));
        let mut milieu = Rythme::default();
        milieu.suivre(&etape(1, 2, None, "a"), false, 0.0, false);
        assert_eq!(milieu.suivre(&etape(0, 0, None, "b"), false, 3.0, false), None);
    }

    #[test]
    fn mediane_sans_les_zeros() {
        assert_eq!(mediane(&[0.0, 96.0, 0.0, 5.0, 90.0]), Some(90.0));
        assert_eq!((mediane(&[0.0]), mediane(&[])), (Some(1.0), None));
    }
}
