use crate::avancement::{Duree, mediane};
use crate::tache::{ecrire, etat};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

/// Les huit dernières durées de chaque étape d'un calcul, la plus récente à la fin.
#[derive(Default)]
pub struct Passages {
    nom: String,
    durees: HashMap<String, Vec<f64>>,
}

impl Passages {
    pub fn lire(nom: &str) -> Passages {
        let mut p = Passages { nom: nom.into(), ..Default::default() };
        let t = fs::read_to_string(fichier(nom)).unwrap_or_default();
        for (s, texte) in t.lines().filter_map(|l| l.split_once('\t')) {
            if let Ok(s) = s.parse() {
                p.durees.entry(texte.into()).or_default().push(s);
            }
        }
        p
    }

    pub fn ajouter(&mut self, texte: &str, s: f64) {
        if texte.is_empty() {
            return;
        }
        let v = self.durees.entry(texte.into()).or_default();
        v.push(s);
        v.drain(..v.len().saturating_sub(8));
        let mut etapes: Vec<_> = self.durees.iter().collect();
        etapes.sort_by(|a, b| a.0.cmp(b.0));
        let lignes: String = etapes.iter().flat_map(|(t, v)| v.iter().map(move |s| format!("{s:.0}\t{t}\n"))).collect();
        let _ = ecrire(&fichier(&self.nom), &lignes);
    }

    pub fn medianes(&self) -> HashMap<String, f64> {
        self.durees.iter().filter_map(|(t, v)| Some((t.clone(), mediane(v)?))).collect()
    }
}

fn fichier(nom: &str) -> PathBuf {
    etat().join("passages").join(nom)
}

pub fn finis() -> String {
    fs::read_to_string(etat().join("finis.tsv")).unwrap_or_default()
}

/// Combien de temps ce calcul devrait durer. Il y a toujours une réponse, de la plus sûre à la plus vague :
/// ses propres passages, la même tâche à un numéro près, l'estimation de celui qui le lance, les calculs du même
/// projet, tous les calculs.
pub fn prevoir(finis: &str, nom: &str, estime: u64) -> Duree {
    let passes: Vec<(&str, f64)> = finis
        .lines()
        .rev()
        .filter_map(|l| {
            let c: Vec<&str> = l.splitn(5, '\t').collect();
            let [_, n, "0", s, _] = c[..] else { return None };
            Some((n, s.parse().ok()?))
        })
        .collect();
    let chercher = |garder: &dyn Fn(&str) -> bool, combien: usize| {
        let v: Vec<f64> = passes.iter().filter(|(n, _)| garder(n)).map(|p| p.1).take(combien).collect();
        mediane(&v)
    };
    let souche = |n: &str| n.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_').to_string();
    let projet = |n: &str| n.split('-').next().unwrap_or(n).to_string();
    let annonce = (estime > 0).then_some(estime as f64);

    let avant = chercher(&|n| n == nom, 5).map(|s| Duree { s, sure: true });
    let avant = avant.or_else(|| chercher(&|n| souche(n) == souche(nom), 5).map(|s| Duree { s, sure: false }));
    // très loin de ce qui est annoncé : ce n'est pas le même travail sous le même nom
    let avant = avant.filter(|d| annonce.is_none_or(|a| d.s > a / 3.0 && d.s < a * 3.0));
    avant.unwrap_or_else(|| {
        let s = annonce.or_else(|| chercher(&|n| projet(n) == projet(nom), 10)).or_else(|| chercher(&|_| true, 20));
        Duree { s: s.unwrap_or(600.0), sure: false }
    })
}

#[cfg(test)]
mod essais {
    use super::*;

    #[test]
    fn du_plus_sur_au_plus_vague() {
        let f = "1\tfilm\t0\t240\tFilm\n2\tfilm\t0\t260\tFilm\n3\tfilm\t1\t9\tFilm\n4\tcompil-a\t0\t30\tA\n5\tsaison-3\t0\t3600\tS\n";
        let p = |nom, estime| prevoir(f, nom, estime);
        assert_eq!(p("film", 0), Duree { s: 260.0, sure: true });
        assert_eq!(p("film", 300), Duree { s: 260.0, sure: true });
        // même nom, mais annoncé dix fois plus long
        assert_eq!(p("film", 3000), Duree { s: 3000.0, sure: false });
        assert_eq!(p("saison-4", 0), Duree { s: 3600.0, sure: false });
        assert_eq!(p("compil-b", 0), Duree { s: 30.0, sure: false });
        assert_eq!(p("neuf", 12600), Duree { s: 12600.0, sure: false });
        assert_eq!(p("neuf", 0).s, 260.0);
        assert_eq!(prevoir("", "neuf", 0).s, 600.0);
    }
}
