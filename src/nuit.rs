//! Aucun long calcul après 0 h 45, sauf « calcul --vas-y », avec ou sans heure.
use crate::guet::seconde_du_jour;
use crate::tache::{ecrire, maison, maintenant};
use std::fs;
use std::path::PathBuf;

const LIMITE: u64 = 45 * 60;
/// Reprise du matin. Ce choix n'est pas de lui.
const REPRISE: u64 = 9 * 3600;
const JOUR: u64 = 86400;
/// « en gros » : une tâche presque finie va au bout.
const MARGE: f64 = 900.0;

/// Tout en secondes à partir de maintenant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nuit {
    pub avant_limite: f64,
    pub reprise: f64,
}

impl Nuit {
    pub fn maintenant() -> Nuit {
        let permis = fs::read_to_string(fichier()).ok().and_then(|t| t.split_whitespace().next()?.parse().ok());
        calculer(maintenant(), seconde_du_jour(), permis.unwrap_or(0))
    }

    pub fn laisse_partir(&self, duree: f64) -> bool {
        duree <= self.avant_limite
    }

    pub fn gele(&self, reste: f64) -> bool {
        self.avant_limite <= 0.0 && reste > MARGE
    }

    /// Fin d'une tâche qui peut partir dans « depart » secondes.
    pub fn fin(&self, depart: f64, duree: f64) -> f64 {
        if depart + duree <= self.avant_limite { depart + duree } else { depart.max(self.reprise) + duree }
    }
}

/// Partagé entre les deux PC par Syncthing.
fn fichier() -> PathBuf {
    maison().join(".local/state/calculs/vas-y-nuit")
}

/// Début du jour de la nuit qui vient, ou de celle en cours.
fn jour(t: u64, s: u64) -> u64 {
    if s < REPRISE { t - s } else { t - s + JOUR }
}

fn calculer(t: u64, s: u64, permis: u64) -> Nuit {
    let j = jour(t, s);
    let (debut, fin) = (j + LIMITE, j + REPRISE);
    let (limite, reprise) = if permis >= fin { (debut + JOUR, fin + JOUR) } else { (debut.max(permis), fin) };
    Nuit { avant_limite: limite.saturating_sub(t) as f64, reprise: (reprise - t) as f64 }
}

/// « 2h », « 2h30 » : une heure de la nuit, entre 0 h 45 et la reprise.
fn lire_heure(texte: &str) -> Option<u64> {
    let (h, m) = texte.split_once(['h', ':'])?;
    let (h, m): (u64, u64) = (h.parse().ok()?, if m.is_empty() { 0 } else { m.parse().ok()? });
    let s = h * 3600 + m * 60;
    (m < 60 && s > LIMITE && s < REPRISE).then_some(s)
}

pub fn vas_y(heure: Option<&str>) -> Result<String, String> {
    let j = jour(maintenant(), seconde_du_jour());
    let (permis, dit) = match heure {
        Some("non") => (0, "limite remise à 0 h 45".to_string()),
        None => (j + REPRISE, "toute cette nuit, puis de nouveau 0 h 45".to_string()),
        Some(h) => (j + lire_heure(h).ok_or("une heure entre 0h45 et 9h : 2h, 2h30 ; ou « non »")?, format!("cette nuit jusqu'à {h}, puis de nouveau 0 h 45")),
    };
    ecrire(&fichier(), &format!("{permis}\n")).map_err(|e| e.to_string())?;
    Ok(dit)
}

#[cfg(test)]
mod essais {
    use super::*;

    const MINUIT: u64 = 1_798_066_800;
    fn a(h: u64, m: u64, permis: u64) -> Nuit {
        let s = h * 3600 + m * 60;
        calculer(MINUIT + s, s, permis)
    }

    #[test]
    fn sans_vas_y() {
        assert_eq!(a(23, 45, 0), Nuit { avant_limite: 3600.0, reprise: 33300.0 });
        assert_eq!(a(0, 15, 0).avant_limite, 1800.0);
        assert_eq!(a(3, 0, 0), Nuit { avant_limite: 0.0, reprise: 21600.0 });
        assert_eq!(a(9, 0, 0).avant_limite, 15.75 * 3600.0);
        assert!(a(23, 45, 0).laisse_partir(3600.0) && !a(23, 45, 0).laisse_partir(3601.0));
        assert!(!a(3, 0, 0).laisse_partir(60.0));
    }

    #[test]
    fn avec_vas_y() {
        let deux_heures = MINUIT + 2 * 3600;
        assert_eq!(a(0, 0, deux_heures).avant_limite, 7200.0);
        assert_eq!(a(2, 30, deux_heures).avant_limite, 0.0);
        assert_eq!(a(23, 45, deux_heures).avant_limite, 3600.0);
        assert_eq!(a(3, 0, MINUIT + REPRISE).avant_limite, 21.75 * 3600.0);
        assert_eq!(a(23, 45, MINUIT + REPRISE).avant_limite, 3600.0);
        let heures = ["2h", "2h30", "02:30", "0h30", "9h", "2h75", "vite"].map(lire_heure);
        assert_eq!(heures, [Some(7200), Some(9000), Some(9000), None, None, None, None]);
    }

    #[test]
    fn gel_et_fin() {
        assert!(a(1, 0, 0).gele(901.0) && !a(1, 0, 0).gele(900.0) && !a(23, 0, 0).gele(9000.0));
        assert_eq!(a(23, 45, 0).fin(600.0, 600.0), 1200.0);
        assert_eq!(a(23, 45, 0).fin(600.0, 7200.0), 33300.0 + 7200.0);
    }
}
