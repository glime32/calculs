use crate::avancement::{Duree, Estimation, Etape, Rythme, lire_etapes, lire_ligne, restant};
use crate::historique::{self, Passages, prevoir};
use crate::lot::{Ligne, Lot};
use crate::nuit::Nuit;
use crate::tache::{self, Tache, ecrire, etat, maintenant};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Seek, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const TOUR: Duration = Duration::from_secs(3);
/// Il s'arrête tout seul après ce temps sans rien à suivre.
const REPOS: Duration = Duration::from_secs(30);

/// Un calcul lancé par ailleurs, dont une petite sonde lit l'avancement sans y toucher.
struct Sonde {
    unite: String,
    titre: String,
    petit: bool,
    script: PathBuf,
}

struct Suivi {
    titre: String,
    nom: String,
    petit: bool,
    /// Une compilation de build-fixe, regardée seulement : elle ne compte pas dans le total de la file.
    de_passage: bool,
    depuis: u64,
    neuf: bool,
    etapes: Vec<Etape>,
    pause: Option<String>,
    rythme: Rythme,
    passages: Passages,
    medianes: HashMap<String, f64>,
    prevue: Duree,
    lu: u64,
    images: u64,
    /// Octets écrits avant une coupure, puis au dernier relevé.
    octets: (u64, u64),
    /// Ce qui s'affiche à la place du compte, pour un téléchargement.
    legende: Option<String>,
    actif: f64,
    memoire: PathBuf,
    garde: Option<Instant>,
}

impl Suivi {
    fn nouveau(cle: &str, nom: &str, titre: &str, petit: bool, neuf: bool, estime: u64) -> Suivi {
        let passages = Passages::lire(nom);
        let mut s = Suivi {
            titre: titre.into(),
            nom: nom.into(),
            petit,
            de_passage: false,
            depuis: maintenant(),
            neuf,
            etapes: vec![Etape::default()],
            pause: None,
            rythme: Rythme::default(),
            medianes: passages.medianes(),
            passages,
            prevue: prevoir(&historique::finis(), nom, estime),
            lu: 0,
            images: 0,
            octets: (0, 0),
            legende: None,
            actif: 0.0,
            memoire: etat().join("suivis").join(cle),
            garde: None,
        };
        s.reprendre();
        s
    }

    /// Le temps déjà passé, gardé sur le disque : ni une relance du suivi ni une extinction ne le remettent à zéro.
    fn reprendre(&mut self) {
        let t = fs::read_to_string(&self.memoire).unwrap_or_default();
        let c: Vec<&str> = t.trim_end_matches('\n').splitn(6, '\t').collect();
        let [actif, neuf, inegales, octets, etape_actif, etape] = c[..] else { return };
        self.actif = actif.parse().unwrap_or(0.0);
        self.neuf = neuf == "1";
        let (avant, vus) = octets.split_once('+').unwrap_or((octets, "0"));
        self.octets = (avant.parse().unwrap_or(0), vus.parse().unwrap_or(0));
        self.rythme = Rythme::repris(etape, etape_actif.parse().unwrap_or(0.0), matches!(inegales, "1" | "3"), matches!(inegales, "2" | "3"));
    }

    fn garder(&mut self) {
        if self.garde.is_some_and(|g| g.elapsed() < Duration::from_secs(60)) {
            return;
        }
        self.garde = Some(Instant::now());
        let r = &self.rythme;
        let (avant, vus) = self.octets;
        let t = format!("{:.0}\t{}\t{}\t{avant}+{vus}\t{:.0}\t{}\n", self.actif, self.neuf as u8, r.inegales as u8 + 2 * r.plusieurs as u8, r.actif, r.etape);
        let _ = ecrire(&self.memoire, &t);
    }

    fn oublier(&self) {
        let _ = fs::remove_file(&self.memoire);
    }

    /// Suivi pris en route, sans rien de gardé : l'unité sait depuis quand elle tourne.
    fn rattraper(&mut self, lancee_depuis: f64) {
        if self.actif == 0.0 && !self.neuf {
            self.actif = lancee_depuis;
        }
    }

    fn avancer(&mut self, dt: f64) {
        let dt = if self.pause.is_some() { 0.0 } else { dt };
        self.actif += dt;
        let Some(e) = self.etapes.iter().find(|e| !e.finie()).or(self.etapes.last()).cloned() else { return };
        if let Some((texte, s)) = self.rythme.suivre(&e, self.etapes.len() == 1, dt, self.neuf) {
            self.passages.ajouter(&texte, s);
            self.medianes = self.passages.medianes();
            self.garde = None;
        }
        self.garder();
    }

    /// Fin réussie : la durée de la dernière étape sert au prochain passage.
    fn retenir(&mut self) {
        if self.rythme.entiere
            && let Some(e) = self.etapes.last()
        {
            self.passages.ajouter(&e.texte, self.rythme.actif);
        }
    }

    fn estimer(&self) -> Estimation {
        if let (Some(_), [e]) = (&self.legende, &self.etapes[..]) {
            return self.rythme.estimer_octets(e.fait, e.total, self.prevue.s, self.actif);
        }
        self.rythme.estimer(&self.etapes, &self.medianes, self.prevue, self.actif)
    }

    /// Un téléchargement : ce que la tâche a écrit sur le disque, face à la taille annoncée.
    fn compter_octets(&mut self, unite: &str, taille: u64, avancement: &str) {
        let ecrits = octets_ecrits(unite);
        if ecrits < self.octets.1 {
            self.octets.0 += self.octets.1;
        }
        self.octets.1 = ecrits;
        let fait = (self.octets.0 + self.octets.1) / 1_000_000;
        let total = taille / 1_000_000;
        self.etapes = vec![Etape { fait, total, texte: "téléchargement".into(), ..Default::default() }];
        // l'étape en cours, si la tâche en note une
        let etape = match lire_etapes(avancement).0.iter().find(|e| !e.finie()) {
            Some(e) if e.total > 1 => format!("{}, étape {} sur {}", e.texte, e.fait + 1, e.total),
            Some(e) => e.texte.clone(),
            None => "téléchargement".into(),
        };
        let go = |mo: u64| format!("{:.1}", mo as f64 / 1000.0).replace('.', ",");
        self.legende = Some(match fait < total {
            true => format!("{etape} : {} Go écrits sur {}", go(fait), go(total)),
            false => format!("{etape} : {} Go écrits, plus que les {} prévus", go(fait), go(total)),
        });
    }
}

fn octets_ecrits(unite: &str) -> u64 {
    let groupe = systemctl(&["show", "-P", "ControlGroup", unite]);
    let t = fs::read_to_string(format!("/sys/fs/cgroup{}/io.stat", groupe.trim())).unwrap_or_default();
    let disques = t.lines().filter_map(|l| l.split(' ').find_map(|m| m.strip_prefix("wbytes="))?.parse().ok());
    // le plus gros : le disque lui-même, sans compter deux fois ses couches
    disques.max().unwrap_or(0)
}

fn systemctl(args: &[&str]) -> String {
    let r = Command::new("systemctl").arg("--user").args(args).output();
    r.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

#[derive(Default)]
struct Unite {
    active: bool,
    gelee: bool,
    /// En secondes depuis l'allumage du PC.
    lancee: f64,
}

fn allume_depuis() -> f64 {
    let t = fs::read_to_string("/proc/uptime").unwrap_or_default();
    t.split(' ').next().and_then(|s| s.parse().ok()).unwrap_or(0.0)
}

fn unites(noms: &[String]) -> HashMap<String, Unite> {
    if noms.is_empty() {
        return HashMap::new();
    }
    let mut args = vec!["show", "-p", "Id", "-p", "ActiveState", "-p", "FreezerState", "-p", "ActiveEnterTimestampMonotonic", "--"];
    args.extend(noms.iter().map(String::as_str));
    systemctl(&args)
        .split("\n\n")
        .filter_map(|bloc| {
            let v = |c: &str| bloc.lines().find_map(|l| l.strip_prefix(c)).unwrap_or("");
            let actif = matches!(v("ActiveState="), "active" | "activating" | "deactivating" | "reloading");
            let lancee = v("ActiveEnterTimestampMonotonic=").parse().unwrap_or(0.0) / 1e6;
            Some((v("Id=").to_string(), Unite { active: actif, gelee: v("FreezerState=").starts_with("frozen"), lancee }))
        })
        .collect()
}

/// Le groupe de contrôle de chaque unité : là ou non, et gelé ou non. Se lit sans rien lancer.
fn groupes(noms: &[String]) -> Vec<Option<bool>> {
    let moi = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let tranche = moi.trim().trim_start_matches("0::").rsplit_once('/').map_or("", |x| x.0).to_string();
    noms.iter()
        .map(|n| fs::read_to_string(format!("/sys/fs/cgroup{tranche}/{n}/cgroup.events")).ok().map(|t| t.contains("frozen 1")))
        .collect()
}

/// Ce que systemctl a dit la dernière fois, tant que les groupes le confirment ; redemandé au moins toutes les 30 s.
#[derive(Default)]
struct Connues {
    noms: Vec<String>,
    etats: HashMap<String, Unite>,
    tours: u8,
}

impl Connues {
    fn a_jour(&mut self, noms: Vec<String>) -> &HashMap<String, Unite> {
        self.tours += 1;
        let pareil = |(n, g): (&String, Option<bool>)| {
            let e = self.etats.get(n);
            g == e.filter(|e| e.active).map(|e| e.gelee)
        };
        if self.tours >= 10 || noms != self.noms || !noms.iter().zip(groupes(&noms)).all(pareil) {
            *self = Connues { etats: unites(&noms), noms, tours: 0 };
        }
        &self.etats
    }
}

fn sondes() -> Vec<Sonde> {
    let d = tache::maison().join(".local/share/calculs/sondes");
    fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let texte = fs::read_to_string(e.path()).ok()?;
            let v = |c: &str| texte.lines().take(6).find_map(|l| l.strip_prefix(c)).map(|x| x.trim().to_string());
            Some(Sonde {
                unite: format!("{}.service", e.file_name().to_str()?),
                titre: v("# titre :")?,
                petit: v("# petit :").is_some_and(|x| x == "oui"),
                script: e.path(),
            })
        })
        .collect()
}

fn lire_sonde(s: &Sonde) -> (Vec<Etape>, Option<String>) {
    let sortie = Command::new("timeout").args(["5", "sh"]).arg(&s.script).output();
    lire_etapes(&sortie.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default())
}

fn jeu() -> bool {
    let (mut trouve, mut essai) = (false, false);
    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(comm) = fs::read_to_string(format!("/proc/{pid}/comm")) else { continue };
        let comm = comm.trim_end();
        if !matches!(comm, "wineserver" | "sober" | "cs2" | "reaper") && !comm.starts_with("java") && !comm.starts_with("gamescope") {
            continue;
        }
        // un jeu lancé par un calcul ou par jeu-cache.sh est un essai, pas une partie
        let groupe = fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap_or_default();
        if ["/calcul-", "/jeux-caches"].iter().any(|g| groupe.contains(g)) {
            essai |= comm.starts_with("gamescope") || comm.starts_with("java");
            continue;
        }
        trouve |= matches!(comm, "wineserver" | "sober" | "cs2") || comm.starts_with("gamescope");
        if matches!(comm, "java" | "reaper") {
            let cmd = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
            let cmd = String::from_utf8_lossy(&cmd);
            // le client de Minecraft, pas un serveur ni un outil Java
            trouve |= ["SteamLaunch", "net.minecraft.client", "KnotClient", "prismlauncher", "--assetIndex"].iter().any(|m| cmd.contains(m));
        }
        if trouve {
            return true;
        }
    }
    // gamemode ne dit pas qui l'a demandé : pendant un essai caché, il ne prouve rien
    if essai {
        return false;
    }
    let r = Command::new("gamemoded").arg("-s").output();
    r.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("is active"))
}

fn lancer(t: &Tache) -> bool {
    let _ = fs::create_dir_all(etat().join("journaux"));
    for f in [t.code(), t.avancement()] {
        let _ = fs::remove_file(f);
    }
    let r = Command::new("systemd-run")
        .args(["--user", "--quiet", "--collect", "-p", "CPUWeight=idle", "-p", "Nice=19", "-p", "IOSchedulingClass=idle"])
        .args(["-p", "OOMScoreAdjust=800", "-p", "StandardError=inherit", "--setenv=CARGO_TERM_PROGRESS_WHEN=always"])
        .args(["--setenv=CARGO_TERM_PROGRESS_WIDTH=80", "-E", "PATH"])
        .arg(format!("--unit={}", t.unite()))
        .arg(format!("--description=Calcul : {}", t.titre))
        .arg(format!("--working-directory={}", t.dossier))
        .arg(format!("--property=StandardOutput=append:{}", t.sortie().display()))
        .arg(format!("--setenv=CALCUL_AVANCEMENT={}", t.avancement().display()))
        .args(["sh", "-c", r#"sh -c "$1"; echo $? >"$2""#, "calcul", &t.commande])
        .arg(t.code())
        .status();
    r.is_ok_and(|s| s.success())
}

/// Lit ce qui s'est ajouté à la sortie et y cherche la dernière ligne d'avancement connue.
fn lire_sortie(chemin: &Path, s: &mut Suivi, images: u64) {
    let Ok(mut f) = fs::File::open(chemin) else { return };
    let taille = f.metadata().map_or(0, |m| m.len());
    if taille < s.lu {
        s.lu = 0;
    }
    // raccourci : au plus 1 Mo par tour, le milieu d'une sortie énorme est sauté
    let debut = s.lu.max(taille.saturating_sub(1 << 20));
    let mut octets = Vec::new();
    if f.seek(SeekFrom::Start(debut)).is_err() || f.take(1 << 20).read_to_end(&mut octets).is_err() {
        return;
    }
    let Some(fin) = octets.iter().rposition(|b| matches!(b, b'\n' | b'\r')) else { return };
    s.lu = debut + fin as u64 + 1;
    let texte = String::from_utf8_lossy(&octets[..fin]);
    if images > 0 {
        s.images += texte.lines().filter(|l| l.contains("Saved: ")).count() as u64;
        s.etapes = vec![Etape { fait: s.images.min(images), total: images, prevu: None, estime: false, texte: "images".into() }];
    } else if let Some((fait, total)) = texte.split(['\n', '\r']).rev().find_map(lire_ligne) {
        s.etapes = vec![Etape { fait, total, prevu: None, estime: false, texte: "fichiers compilés".into() }];
    }
}

fn geler(unite: &str, oui: bool) {
    systemctl(&[if oui { "freeze" } else { "thaw" }, unite]);
}

fn finir(t: &Tache, s: &mut Suivi, code: &str) {
    if code == "0" {
        s.retenir();
    }
    noter_fin(&s.nom, &s.titre, code, s.actif);
    s.oublier();
    for f in [t.fichier(), t.code(), t.avancement()] {
        let _ = fs::remove_file(f);
    }
}

fn noter_fin(nom: &str, titre: &str, code: &str, duree: f64) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(etat().join("finis.tsv")) {
        let _ = writeln!(f, "{}\t{nom}\t{code}\t{duree:.0}\t{titre}", maintenant());
    }
}

pub fn tourner() {
    let _ = fs::create_dir_all(etat().join("file"));
    let mut suivis: HashMap<String, Suivi> = HashMap::new();
    let mut avant = Instant::now();
    let mut utile = Instant::now();
    let mut dernier = String::new();
    let mut lot = Lot::lire();
    let mut lot_garde = Instant::now();
    let mut connues = Connues::default();
    loop {
        crate::importer();
        let dt = avant.elapsed().as_secs_f64();
        avant = Instant::now();
        let (taches, sondes) = (tache::file(), sondes());
        let noms: Vec<String> = taches.iter().map(Tache::unite).chain(sondes.iter().map(|s| s.unite.clone())).collect();
        let etats = connues.a_jour(noms);
        let active = |u: &str| etats.get(u).is_some_and(|e| e.active);
        let depuis = |u: &str| etats.get(u).map_or(0.0, |e| (allume_depuis() - e.lancee).max(0.0));

        for s in &sondes {
            if active(&s.unite) {
                let premier_tour = dernier.is_empty();
                let x = suivis.entry(s.unite.clone()).or_insert_with(|| {
                    let nom = s.unite.trim_end_matches(".service");
                    let lancee = depuis(&s.unite);
                    // ce qui a été gardé pour un passage précédent de la même unité ne compte pas
                    let memoire = etat().join("suivis").join(nom);
                    let age = fs::metadata(&memoire).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
                    if age.is_some_and(|a| a.as_secs_f64() > lancee) {
                        let _ = fs::remove_file(memoire);
                    }
                    let mut x = Suivi::nouveau(nom, nom, &s.titre, s.petit, !premier_tour, 0);
                    x.rattraper(lancee);
                    x
                });
                let (etapes, pause) = lire_sonde(s);
                if !etapes.is_empty() {
                    x.etapes = etapes;
                }
                x.pause = pause;
                x.avancer(dt);
            } else if let Some(mut x) = suivis.remove(&s.unite) {
                // la sonde a le dernier mot : une unité arrêtée en route disparaît aussi sans erreur
                let (etapes, _) = lire_sonde(s);
                let code = match etapes.iter().find(|e| !e.finie()) {
                    None if !etapes.is_empty() => {
                        x.retenir();
                        "0".into()
                    }
                    Some(e) if !e.texte.is_empty() => format!("arrêté pendant : {}", e.texte),
                    _ => "arrêté".into(),
                };
                noter_fin(&x.nom, &x.titre, &code, x.actif);
                x.oublier();
            }
        }

        // une tâche retirée de la file par « calcul --arreter »
        suivis.retain(|cle, _| cle.ends_with(".service") || taches.iter().any(|t| t.id == *cle));

        // au premier tour, rien n'est encore suivi : un gros déjà en route compte quand même
        let mut gros = suivis.values().any(|s| !s.petit) || taches.iter().any(|t| !t.petit && active(&t.unite()));
        let travail = !taches.is_empty() || !suivis.is_empty();
        let en_jeu = travail && jeu();
        let nuit = Nuit::maintenant();
        let finis = historique::finis();
        let mut attente = Vec::new();
        for t in &taches {
            let tourne = if t.pid > 0 { Path::new(&format!("/proc/{}", t.pid)).exists() } else { active(&t.unite()) };
            if !tourne {
                let code = fs::read_to_string(t.code()).ok().map(|c| c.trim().to_string());
                if code.is_some() || t.pid > 0 || suivis.contains_key(&t.id) {
                    let mut s = suivis.remove(&t.id).unwrap_or_else(|| Suivi::nouveau(&t.id, &t.nom, &t.titre, t.petit, false, t.estime));
                    // disparu sans code alors qu'on le suivait : coupé, on ne le relance pas en boucle
                    let code = code.unwrap_or_else(|| if t.pid > 0 { "0".into() } else { "coupé".into() });
                    finir(t, &mut s, &code);
                    gros = suivis.values().any(|s| !s.petit);
                    continue;
                }
                if en_jeu || (gros && !t.petit) || !nuit.laisse_partir(prevue(&finis, t).s) {
                    attente.push(t);
                    continue;
                }
                if !lancer(t) {
                    finir(t, &mut Suivi::nouveau(&t.id, &t.nom, &t.titre, t.petit, false, t.estime), "pas lancé");
                    continue;
                }
                suivis.insert(t.id.clone(), Suivi::nouveau(&t.id, &t.nom, &t.titre, t.petit, true, t.estime));
                gros |= !t.petit;
                continue;
            }
            let s = suivis.entry(t.id.clone()).or_insert_with(|| {
                let mut s = Suivi::nouveau(&t.id, &t.nom, &t.titre, t.petit, t.pid > 0, t.estime);
                s.rattraper(depuis(&t.unite()));
                s.de_passage = t.pid > 0;
                // le morceau en cours n'a pas commencé maintenant, mais au dernier avancement noté
                let note = fs::metadata(t.avancement()).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
                s.rythme.retard = note.map_or(0.0, |d| d.as_secs_f64().min(s.actif));
                s
            });
            if t.pid == 0 {
                let gelee = etats.get(&t.unite()).is_some_and(|e| e.gelee);
                // raccourci : gelé, un calcul garde sa mémoire (carte graphique comprise) pendant le jeu
                let arret = en_jeu || nuit.gele(s.estimer().reste);
                if gelee != arret {
                    geler(&t.unite(), arret);
                }
                s.pause = arret.then(|| if en_jeu { "un jeu tourne" } else { "la nuit, reprise à 9 h" }.into());
            }
            match fs::read_to_string(t.avancement()) {
                a if t.octets > 0 => s.compter_octets(&t.unite(), t.octets, &a.unwrap_or_default()),
                Ok(a) => {
                    let (etapes, pause) = lire_etapes(&a);
                    if !etapes.is_empty() {
                        s.etapes = etapes;
                    }
                    s.pause = s.pause.take().or(pause);
                }
                Err(_) => lire_sortie(&t.sortie(), s, t.images),
            }
            s.avancer(dt);
        }

        let file = ranger(&suivis, &attente, &finis, nuit);
        let tout = totaliser(&mut lot, &suivis, &file);
        if lot_garde.elapsed() > Duration::from_secs(30) {
            lot.garder();
            lot_garde = Instant::now();
        }
        let vue = json(&suivis, &file, tout, en_jeu);
        if vue != dernier {
            let _ = ecrire(&fichier_etat(), &vue);
            dernier = vue;
        }
        if travail {
            utile = Instant::now();
        } else if utile.elapsed() > REPOS {
            return;
        }
        std::thread::sleep(TOUR);
    }
}

pub fn fichier_etat() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("calculs/etat.json")
}

pub fn chaine(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => r.extend(['\\', c]),
            c if c < ' ' => _ = write!(r, "\\u{:04x}", c as u32),
            c => r.push(c),
        }
    }
    r + "\""
}

fn nombre(v: Option<f64>, precision: usize) -> String {
    v.map_or("null".into(), |v| format!("{v:.precision$}"))
}

/// Ce qui reste à faire d'une tâche en attente, même déjà commencée puis coupée par une extinction.
fn prevue(finis: &str, t: &Tache) -> Duree {
    let d = prevoir(finis, &t.nom, t.estime);
    let deja = fs::read_to_string(etat().join("suivis").join(&t.id)).unwrap_or_default();
    let deja: f64 = deja.split('\t').next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    Duree { s: if deja > 0.0 { restant(d.s, deja) } else { d.s }, sure: d.sure && deja == 0.0 }
}

/// La file d'attente : durée prévue et fin de chacune. Un gros attend la fin du gros en cours, puis de ceux d'avant
/// lui ; un petit n'attend que la fin du jeu.
fn ranger<'a>(suivis: &HashMap<String, Suivi>, attente: &[&'a Tache], finis: &str, nuit: Nuit) -> Vec<(&'a Tache, Duree, f64)> {
    let mut libre = suivis.values().filter(|s| !s.petit).map(|s| s.estimer().reste).fold(0.0, f64::max);
    attente
        .iter()
        .map(|t| {
            let d = prevue(finis, t);
            let fin = nuit.fin(if t.petit { 0.0 } else { libre }, d.s);
            if !t.petit {
                libre = fin;
            }
            (*t, d, fin)
        })
        .collect()
}

/// Tout ce que fait le PC fixe : la part faite, pesée par les durées, et le temps jusqu'à la fin de la dernière tâche.
fn totaliser(lot: &mut Lot, suivis: &HashMap<String, Suivi>, file: &[(&Tache, Duree, f64)]) -> Estimation {
    let seulement_de_passage = file.is_empty() && suivis.values().all(|s| s.de_passage);
    let comptes = || suivis.iter().filter(|(_, s)| seulement_de_passage || !s.de_passage);
    let mut lignes: Vec<Ligne> = comptes().map(|(id, s)| (id.clone(), s.actif, s.estimer().reste)).collect();
    let en_cours = lignes.iter().map(|l| l.2).fold(0.0, f64::max);
    let sure = file.iter().all(|f| f.1.sure) && comptes().all(|(_, s)| s.estimer().sure);
    lignes.extend(file.iter().map(|(t, d, _)| (t.id.clone(), 0.0, d.s)));
    let reste = file.iter().map(|f| f.2).fold(en_cours, f64::max);
    Estimation { part: lot.suivre(&lignes), part_sure: sure, reste, sure }
}

fn json(suivis: &HashMap<String, Suivi>, file: &[(&Tache, Duree, f64)], tout: Estimation, en_jeu: bool) -> String {
    let mut ordre: Vec<(&String, &Suivi)> = suivis.iter().collect();
    ordre.sort_by_key(|(id, s)| (s.petit, s.depuis, id.as_str()));
    let calculs: Vec<String> = ordre
        .iter()
        .map(|(id, s)| {
            let x = s.estimer();
            let i = s.etapes.iter().position(|e| !e.finie()).unwrap_or(s.etapes.len().saturating_sub(1));
            let duree = |e: &Etape| s.medianes.get(&e.texte).copied().or(e.prevu);
            let etapes: Vec<String> = s
                .etapes
                .iter()
                .map(|e| {
                    let (t, d) = (chaine(s.legende.as_ref().unwrap_or(&e.texte)), nombre(duree(e), 0));
                    let (fait, total) = if s.legende.is_some() { (0, 0) } else { (e.fait, e.total) };
                    format!("{{\"texte\":{t},\"fait\":{fait},\"total\":{total},\"prevu\":{d}}}")
                })
                .collect();
            format!(
                "{{\"id\":{},\"titre\":{},\"petit\":{},\"pause\":{},\"depuis\":{},\"part\":{:.3},\"part_sure\":{},\"reste\":{:.0},\"sure\":{},\"etape\":{i},\"etapes\":[{}]}}",
                chaine(id),
                chaine(&s.titre),
                s.petit,
                s.pause.as_deref().map_or("null".into(), chaine),
                s.depuis,
                x.part,
                x.part_sure,
                x.reste,
                x.sure,
                etapes.join(",")
            )
        })
        .collect();
    let cle = cle(&ordre, file, &tout);
    let attente: Vec<String> = file
        .iter()
        .map(|(t, d, fin)| {
            let (id, titre) = (chaine(&t.id), chaine(&t.titre));
            format!("{{\"id\":{id},\"titre\":{titre},\"prevu\":{:.0},\"sure\":{},\"fin\":{fin:.0}}}", d.s, d.sure)
        })
        .collect();
    let tout = format!("{{\"part\":{:.3},\"part_sure\":{},\"reste\":{:.0},\"sure\":{}}}", tout.part, tout.part_sure, tout.reste, tout.sure);
    format!("{{\"cle\":\"{cle}\",\"jeu\":{en_jeu},\"tout\":{tout},\"calculs\":[{}],\"attente\":[{}]}}\n", calculs.join(","), attente.join(","))
}

/// Change seulement quand il y a du neuf à voir de loin : 1 %, une minute (cinq au-delà d'une heure), une étape, la file.
fn cle(ordre: &[(&String, &Suivi)], attente: &[(&Tache, Duree, f64)], tout: &Estimation) -> String {
    if ordre.is_empty() && attente.is_empty() {
        return "vide".into();
    }
    let mut h = DefaultHasher::new();
    let arrondi = |r: f64| if r > 3600.0 { (r / 300.0) as u32 * 5 } else { (r / 60.0) as u32 };
    ((tout.part * 100.0) as u32, arrondi(tout.reste)).hash(&mut h);
    for (t, d, _) in attente {
        (&t.id, arrondi(d.s)).hash(&mut h);
    }
    for (id, s) in ordre {
        let x = s.estimer();
        (id, (x.part * 100.0) as u32, arrondi(x.reste), x.sure, s.etapes.iter().filter(|e| e.finie()).count(), &s.pause).hash(&mut h);
    }
    format!("{:x}", h.finish())
}
