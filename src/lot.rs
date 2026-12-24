use crate::tache::{ecrire, etat};
use std::collections::HashMap;
use std::fs;

/// Tout le travail de la file, de la première tâche à la dernière : un seul pourcentage, pesé par les durées.
/// Il ne recule jamais : il attend, ou il repart de zéro si une tâche ajoute beaucoup de travail.
#[derive(Debug, Default, PartialEq)]
pub struct Lot {
    fini: f64,
    part: f64,
    /// Temps déjà passé au départ du lot, puis au dernier relevé.
    taches: HashMap<String, (f64, f64)>,
}

/// Une tâche : son nom unique, le temps passé, le temps qui reste.
pub type Ligne = (String, f64, f64);

impl Lot {
    pub fn suivre(&mut self, lignes: &[Ligne]) -> f64 {
        if lignes.is_empty() {
            *self = Lot::default();
            return 0.0;
        }
        let parties: Vec<String> = self.taches.keys().filter(|id| !lignes.iter().any(|l| l.0 == **id)).cloned().collect();
        for id in parties {
            let (depart, vu) = self.taches.remove(&id).unwrap_or_default();
            self.fini += vu - depart;
        }
        let premier = self.taches.is_empty() && self.fini == 0.0;
        let (connues, neuves): (Vec<&Ligne>, Vec<&Ligne>) = lignes.iter().partition(|l| self.taches.contains_key(&l.0));
        let somme = |v: &[&Ligne]| v.iter().map(|l| l.2).sum::<f64>();
        if !premier && somme(&neuves) > 120.0 && somme(&neuves) > somme(&connues) * 0.2 {
            *self = Lot::default();
        }
        for (id, passe, _) in lignes {
            let depart = if premier { 0.0 } else { *passe };
            self.taches.entry(id.clone()).or_insert((depart, *passe)).1 = *passe;
        }
        let fait = self.fini + self.taches.values().map(|(depart, vu)| vu - depart).sum::<f64>();
        let reste: f64 = lignes.iter().map(|l| l.2).sum();
        self.part = self.part.max(fait / (fait + reste).max(1.0)).min(0.99);
        self.part
    }

    pub fn lire() -> Lot {
        let t = fs::read_to_string(etat().join("lot")).unwrap_or_default();
        let mut l = Lot::default();
        for ligne in t.lines() {
            let c: Vec<&str> = ligne.split('\t').collect();
            let [id, a, b] = c[..] else { continue };
            let (Ok(a), Ok(b)) = (a.parse(), b.parse()) else { continue };
            if id == "lot" {
                (l.fini, l.part) = (a, b);
            } else {
                l.taches.insert(id.into(), (a, b));
            }
        }
        l
    }

    pub fn garder(&self) {
        let mut t = format!("lot\t{:.0}\t{:.4}\n", self.fini, self.part);
        for (id, (depart, vu)) in &self.taches {
            t += &format!("{id}\t{depart:.0}\t{vu:.0}\n");
        }
        let _ = ecrire(&etat().join("lot"), &t);
    }
}

#[cfg(test)]
mod essais {
    use super::*;

    fn l(id: &str, passe: f64, reste: f64) -> Ligne {
        (id.into(), passe, reste)
    }
    fn pct(p: f64) -> f64 {
        (p * 100.0).round()
    }

    #[test]
    fn un_seul_pourcentage() {
        let mut lot = Lot::default();
        // une heure faite sur deux, plus deux heures en attente
        assert_eq!(pct(lot.suivre(&[l("a", 3600.0, 3600.0), l("b", 0.0, 7200.0)])), 25.0);
        // a finit : son travail compte toujours, rien ne recule
        assert_eq!(pct(lot.suivre(&[l("a", 7200.0, 0.0), l("b", 0.0, 7200.0)])), 50.0);
        assert_eq!(pct(lot.suivre(&[l("b", 0.0, 7200.0)])), 50.0);
        assert_eq!(pct(lot.suivre(&[l("b", 3600.0, 3600.0)])), 75.0);
        assert_eq!(lot.suivre(&[]), 0.0);
        assert_eq!(lot, Lot::default());
    }

    #[test]
    fn une_tache_de_plus() {
        let mut lot = Lot::default();
        lot.suivre(&[l("a", 1800.0, 1800.0)]);
        // petite : le chiffre attend, sans reculer
        assert_eq!(pct(lot.suivre(&[l("a", 1800.0, 1800.0), l("p", 0.0, 300.0)])), 50.0);
        // grosse : il repart de zéro
        assert_eq!(pct(lot.suivre(&[l("a", 1800.0, 1800.0), l("p", 0.0, 300.0), l("g", 0.0, 7200.0)])), 0.0);
        assert_eq!(pct(lot.suivre(&[l("a", 2730.0, 870.0), l("p", 0.0, 300.0), l("g", 0.0, 7200.0)])), 10.0);
    }

    #[test]
    fn une_estimation_qui_s_allonge_ne_fait_pas_reculer() {
        let mut lot = Lot::default();
        lot.suivre(&[l("a", 900.0, 100.0)]);
        assert_eq!(pct(lot.suivre(&[l("a", 910.0, 910.0)])), 90.0);
    }
}
