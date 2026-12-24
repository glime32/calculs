use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn etat() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| maison().join(".local/state"));
    base.join("calculs")
}

pub fn maison() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME"))
}

pub fn maintenant() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Un calcul demandé : un fichier texte dans file/, gardé jusqu'à sa fin, extinction comprise.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tache {
    pub id: String,
    pub nom: String,
    pub titre: String,
    pub dossier: String,
    pub petit: bool,
    pub images: u64,
    /// Durée prévue par celui qui le lance, en secondes ; 0 : demandé avant que ce soit obligatoire.
    pub estime: u64,
    /// Taille d'un téléchargement ; 0 si ce n'en est pas un.
    pub octets: u64,
    /// Lancé par quelqu'un d'autre (build-fixe) : on regarde seulement.
    pub pid: u32,
    pub journal: String,
    pub commande: String,
}

impl Tache {
    pub fn texte(&self) -> String {
        format!(
            "nom={}\ntitre={}\ndossier={}\npetit={}\nimages={}\nestime={}\noctets={}\npid={}\njournal={}\ncommande={}\n",
            self.nom, self.titre, self.dossier, self.petit as u8, self.images, self.estime, self.octets, self.pid, self.journal, self.commande
        )
    }

    pub fn lire(id: &str, texte: &str) -> Option<Tache> {
        let (tete, commande) = texte.split_once("\ncommande=")?;
        let mut t = Tache { id: id.into(), commande: commande.trim_end().into(), ..Default::default() };
        for l in tete.lines() {
            let (cle, v) = l.split_once('=')?;
            match cle {
                "nom" => t.nom = v.into(),
                "titre" => t.titre = v.into(),
                "dossier" => t.dossier = v.into(),
                "petit" => t.petit = v == "1",
                "images" => t.images = v.parse().ok()?,
                "estime" => t.estime = v.parse().ok()?,
                "octets" => t.octets = v.parse().ok()?,
                "pid" => t.pid = v.parse().ok()?,
                "journal" => t.journal = v.into(),
                _ => {}
            }
        }
        (nom_valable(&t.nom) && nom_valable(id)).then_some(t)
    }

    pub fn unite(&self) -> String {
        format!("calcul-{}.service", self.id)
    }
    pub fn fichier(&self) -> PathBuf {
        etat().join("file").join(format!("{}.calcul", self.id))
    }
    pub fn sortie(&self) -> PathBuf {
        if self.journal.is_empty() { etat().join("journaux").join(format!("{}.log", self.id)) } else { PathBuf::from(&self.journal) }
    }
    pub fn code(&self) -> PathBuf {
        etat().join("journaux").join(format!("{}.code", self.id))
    }
    pub fn avancement(&self) -> PathBuf {
        etat().join("journaux").join(format!("{}.avancement", self.id))
    }
}

/// « 3h30 », « 45m », « 90s », « 2h »
pub fn lire_duree(t: &str) -> Option<u64> {
    let (mut s, mut n, mut unite) = (0, String::new(), 's');
    for c in t.chars() {
        match c {
            '0'..='9' => n.push(c),
            'h' | 'm' | 's' if !n.is_empty() => {
                s += n.parse::<u64>().ok()? * if c == 'h' { 3600 } else if c == 'm' { 60 } else { 1 };
                n.clear();
                unite = c;
            }
            _ => return None,
        }
    }
    match (n.is_empty(), unite) {
        (true, _) => {}
        (false, 'h') => s += n.parse::<u64>().ok()? * 60,
        _ => return None,
    }
    (s > 0).then_some(s)
}

/// « 35G », « 700M »
pub fn lire_taille(t: &str) -> Option<u64> {
    let (n, x) = t.strip_suffix('G').map(|n| (n, 1_000_000_000)).or(t.strip_suffix('M').map(|n| (n, 1_000_000)))?;
    n.parse::<u64>().ok().filter(|n| *n > 0).map(|n| n * x)
}

/// Le nom sert de nom de fichier et d'unité systemd.
pub fn nom_valable(n: &str) -> bool {
    !n.is_empty() && n.len() <= 80 && !n.starts_with('-') && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn ecrire(chemin: &Path, texte: &str) -> io::Result<()> {
    if let Some(d) = chemin.parent() {
        fs::create_dir_all(d)?;
    }
    let neuf = chemin.with_extension("neuf");
    fs::write(&neuf, texte)?;
    fs::rename(neuf, chemin)
}

/// Dans l'ordre d'arrivée : l'identifiant commence par la date.
pub fn file() -> Vec<Tache> {
    let mut v: Vec<Tache> = fs::read_dir(etat().join("file"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.strip_suffix(".calcul")?.to_string();
            Tache::lire(&id, &fs::read_to_string(e.path()).ok()?)
        })
        .collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

pub fn proteger(arg: &str) -> String {
    let simple = !arg.is_empty() && arg.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./=:,+@%".contains(&b));
    if simple { arg.into() } else { format!("'{}'", arg.replace('\'', r"'\''")) }
}

#[cfg(test)]
mod essais {
    use super::*;

    #[test]
    fn durees_et_tailles() {
        let d = |t| lire_duree(t).unwrap_or(0);
        assert_eq!((d("3h30"), d("2h"), d("45m"), d("90s"), d("1h05m")), (12600, 7200, 2700, 90, 3900));
        assert_eq!((d("45"), d(""), d("bientôt"), d("0m"), d("5m30")), (0, 0, 0, 0, 0));
        assert_eq!((lire_taille("35G"), lire_taille("700M"), lire_taille("35")), (Some(35_000_000_000), Some(700_000_000), None));
    }

    #[test]
    fn aller_retour() {
        let t = Tache {
            id: "1798019543-chambre".into(),
            nom: "chambre".into(),
            titre: "Chambre : images = 4K".into(),
            dossier: "/tmp".into(),
            petit: true,
            images: 18,
            estime: 12600,
            octets: 35_000_000_000,
            commande: format!("blender -b {}\nautre", proteger("l'air de la chambre")),
            ..Default::default()
        };
        assert_eq!(Tache::lire(&t.id, &t.texte()), Some(t.clone()));
        assert!(t.commande.contains(r"'l'\''air de la chambre'"));
        assert_eq!(Tache::lire("../x", &t.texte()), None);
    }
}
