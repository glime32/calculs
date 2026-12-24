mod affichage;
mod avancement;
mod chef;
mod guet;
mod historique;
mod lot;
mod nuit;
mod tache;

use std::fs;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};
use tache::{Tache, etat, maison, maintenant, nom_valable, proteger};

const AIDE: &str = "\
calcul NOM --estime DURÉE [--titre TEXTE] [--petit] [--images N] [--octets TAILLE] -- COMMANDE…
    --estime est obligatoire (45m, 2h, 3h30) : elle sert tant qu'il n'y a ni vitesse mesurée ni passage d'avant.
    --octets 35G : un téléchargement, suivi par ce qu'il écrit sur le disque.
    met un long calcul dans la file du PC fixe, dans le dossier où tu es (il doit exister là-bas).
    Un gros à la fois, dans l'ordre d'arrivée ; --petit passe à côté. Gelé pendant un jeu.
    Coupé par une extinction, il repart avec la même commande : elle doit savoir reprendre.
    Avancement lu tout seul : ninja, cmake, siso, cargo « [n/total] » ; Blender avec --images N.
    Sinon la commande l'écrit dans le fichier $CALCUL_AVANCEMENT, une ligne par étape :
        FAIT TOTAL PRÉVU TEXTE      ex. « 4 18 4200 images 4K » (PRÉVU en secondes, ~N si estimé, ? si inconnu ; TOTAL 0 = inconnu)
calcul --arreter NOM    l'enlève de la file, ou l'arrête s'il tourne
calcul --vas-y [2h|non]   « vas-y » : cette nuit sans limite, ou jusqu'à 2 h ; « non » l'annule.
    Sans ça, rien de long après 0 h 45 : ce qui n'aurait pas fini est refusé, ou attend 9 h dans la file.
calcul --etat           l'état en JSON
calcul --attendre CLE [vif]   dort, puis rend l'état dès que sa clé n'est plus CLE (pour le widget)
calculs [-1]            la même chose dans le terminal, en direct (-1 : une seule fois)
";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().collect();
    let affiche = args.remove(0).rsplit('/').next() == Some("calculs");
    let premier = args.first().map(String::as_str);
    let r = match premier {
        Some("tourner") => {
            chef::tourner();
            Ok(())
        }
        Some("--deposer") => deposer_entree(args.get(1)),
        Some("--etat") if hotes().is_empty() => {
            println!("{}", etat_ici().trim_end());
            Ok(())
        }
        Some("--etat") => a_distance(&["--etat"], None).map(|t| print!("{t}")),
        Some("--attendre") => {
            let connue = args.get(1).filter(|c| nom_valable(c)).map_or("rien", String::as_str);
            let vif = args.iter().any(|a| a == "vif");
            let r = if hotes().is_empty() {
                attendre(connue, vif, args.iter().any(|a| a == "lien"))
            } else {
                a_distance(&["--attendre", connue, if vif { "vif" } else { "calme" }, "lien"], None)
            };
            r.map(|t| println!("{}", t.trim_end()))
        }
        Some("--arreter") => match args.get(1).filter(|n| nom_valable(n)) {
            Some(n) if hotes().is_empty() => arreter(n),
            Some(n) => a_distance(&["--arreter", n], None).map(|t| print!("{t}")),
            None => Err("quel calcul ?".into()),
        },
        Some("--vas-y") => nuit::vas_y(args.get(1).map(String::as_str)).map(|t| println!("calculs longs permis : {t}")),
        Some("--suivre") => demarrer_chef(),
        Some("--suivre-pid") => suivre_pid(&args[1..]),
        Some("-h" | "--help") => {
            print!("{AIDE}");
            Ok(())
        }
        _ if affiche => return affichage::afficher(premier == Some("-1")),
        Some(_) => demander(&args),
        None => Err(AIDE.into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("calcul : {}", e.trim_end());
            ExitCode::FAILURE
        }
    }
}

/// Une adresse par ligne dans ~/.config/calculs/hotes : on est sur le portable. Pas de fichier : sur le PC fixe.
fn hotes() -> Vec<String> {
    let t = fs::read_to_string(maison().join(".config/calculs/hotes")).unwrap_or_default();
    t.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

fn ssh(hote: &str) -> Command {
    let mut c = Command::new("ssh");
    c.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=3"]);
    // sa propre connexion : elle reste ouverte longtemps, avec un seul signe de vie par minute
    let prise = maison().join(".ssh/sockets/calculs-%C");
    c.args(["-o", "ServerAliveInterval=60", "-o", "ServerAliveCountMax=2"]);
    c.args(["-o", "ControlMaster=auto", "-o", "ControlPersist=120", "-o"]).arg(format!("ControlPath={}", prise.display()));
    c.arg(hote);
    c
}

fn a_distance(args: &[&str], entree: Option<&str>) -> Result<String, String> {
    for h in hotes() {
        let lancee = ssh(&h).arg(".local/bin/calcul").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        let Ok(mut p) = lancee else { continue };
        // sans rien à envoyer, l'entrée reste ouverte : là-bas, « --attendre » voit ainsi quand on raccroche
        let mut tuyau = p.stdin.take();
        if let Some(t) = entree
            && let Some(mut i) = tuyau.take()
        {
            let _ = i.write_all(t.as_bytes());
        }
        let sortie = p.wait_with_output();
        drop(tuyau);
        let Ok(o) = sortie else { continue };
        match o.status.code() {
            Some(0) => return Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
            Some(255) => continue,
            _ => return Err(String::from_utf8_lossy(&o.stderr).trim_start_matches("calcul : ").to_string()),
        }
    }
    Err(ETEINT.into())
}

/// Pause : tant que ce fichier existe, rien n'est envoyé au PC fixe.
fn en_pause() -> bool {
    !hotes().is_empty() && maison().join(".local/state/fixe/rien-envoyer").exists()
}

const ETEINT: &str = "PC fixe éteint ou injoignable";

fn etat_ici() -> String {
    let vivant = Command::new("systemctl").args(["--user", "-q", "is-active", "calculs"]).status().is_ok_and(|s| s.success());
    let vide = || "{\"cle\":\"vide\",\"jeu\":false,\"calculs\":[],\"attente\":[]}".to_string();
    let t = if vivant { fs::read_to_string(chef::fichier_etat()).unwrap_or_else(|_| vide()) } else { vide() };
    format!("{},\"finis\":[{}]}}", t.trim_end().trim_end_matches('}'), finis(&t).join(","))
}

fn cle(json: &str) -> &str {
    json.split_once("\"cle\":\"").and_then(|(_, r)| r.split('"').next()).unwrap_or("")
}

/// Rend l'état dès qu'il n'est plus celui que l'appelant connaît ; « vif » : à chaque mouvement, carte ouverte.
fn attendre(connue: &str, vif: bool, lien: bool) -> Result<String, String> {
    let fichier = chef::fichier_etat();
    let dossier = fichier.parent().ok_or("pas de dossier d'état")?;
    fs::create_dir_all(dossier).map_err(|e| e.to_string())?;
    let mut guet = guet::Guet::nouveau(dossier).ok_or("inotify refusé")?;
    let lire = || fs::read_to_string(&fichier).unwrap_or_default();
    let depart = lire();
    let mut complet = true;
    loop {
        let brut = lire();
        if complet || cle(&brut) != connue || (vif && brut != depart) {
            let e = etat_ici();
            if cle(&e) != connue || (vif && brut != depart) {
                return Ok(e);
            }
        }
        // toutes les dix minutes, un vrai contrôle : le chef a pu mourir sans rien écrire
        let avant = Instant::now();
        if !guet.attendre(CONTROLE, lien) {
            return Err("plus personne au bout".into());
        }
        complet = avant.elapsed() >= CONTROLE;
    }
}

const CONTROLE: Duration = Duration::from_secs(600);

/// Les cinq derniers, une fois chacun, sans ceux qui ont été relancés et tournent ou attendent.
fn finis(en_cours: &str) -> Vec<String> {
    let t = fs::read_to_string(etat().join("finis.tsv")).unwrap_or_default();
    let mut vus = Vec::new();
    let ligne = |l: &str| {
        let c: Vec<&str> = l.splitn(5, '\t').collect();
        let [quand, _, code, duree, titre] = c[..] else { return None };
        let (quand, duree): (u64, u64) = (quand.parse().ok()?, duree.parse().ok()?);
        let titre = format!("\"titre\":{}", chef::chaine(titre));
        if en_cours.contains(&titre) || vus.contains(&titre) {
            return None;
        }
        vus.push(titre.clone());
        Some(format!("{{{titre},\"code\":{},\"duree\":{duree},\"quand\":{quand}}}", chef::chaine(code)))
    };
    t.lines().rev().filter_map(ligne).take(5).collect()
}

fn demander(args: &[String]) -> Result<(), String> {
    let mut t = Tache { nom: args[0].clone(), ..Default::default() };
    if !nom_valable(&t.nom) || t.nom.len() > 40 {
        return Err("le nom : lettres sans accent, chiffres et tirets, 40 au plus".into());
    }
    t.titre = t.nom.clone();
    let mut i = 1;
    loop {
        let v = args.get(i + 1);
        match args.get(i).map(String::as_str) {
            Some("--") => break,
            Some("--petit") => t.petit = true,
            Some("--titre") => {
                t.titre = v.ok_or("--titre TEXTE")?.replace(['\n', '\t'], " ");
                i += 1;
            }
            Some("--estime") => {
                t.estime = v.and_then(|d| tache::lire_duree(d)).ok_or("--estime attend une durée : 45m, 2h, 3h30")?;
                i += 1;
            }
            Some("--octets") => {
                t.octets = v.and_then(|d| tache::lire_taille(d)).ok_or("--octets attend une taille : 700M, 35G")?;
                i += 1;
            }
            Some("--images") => {
                t.images = v.and_then(|n| n.parse().ok()).ok_or("--images N")?;
                i += 1;
            }
            _ => return Err(format!("il manque « -- COMMANDE »\n{AIDE}")),
        }
        i += 1;
    }
    if t.estime == 0 {
        return Err(format!("il manque la durée prévue, même à peu près : ajoute --estime 45m (ou 2h, 3h30) avant « -- ». Il la voit dans la carte des calculs. Rien n'a été lancé pour « {} ».", t.titre));
    }
    let commande = &args[i + 1..];
    t.commande = match commande {
        [] => return Err("il manque la commande après « -- »".into()),
        [seule] => seule.clone(),
        _ => commande.iter().map(|a| proteger(a)).collect::<Vec<_>>().join(" "),
    };
    if en_pause() {
        return Err(format!("envois en pause : « {} » n'est pas lancé.", t.titre));
    }
    if !nuit::Nuit::maintenant().laisse_partir(t.estime as f64) {
        return Err(format!("« {} » finirait après la limite de 0 h 45 : pas lancé. Relance-le après 9 h, ou avec « calcul --vas-y ».", t.titre));
    }
    t.dossier = std::env::current_dir().map_err(|e| e.to_string())?.display().to_string();
    t.id = format!("{}-{}", maintenant(), t.nom);
    if hotes().is_empty() {
        return deposer(&t);
    }
    match a_distance(&["--deposer", &t.id], Some(&t.texte())) {
        Ok(m) => print!("{m}"),
        Err(e) if e == ETEINT => {
            // à recopier sur le fixe (Syncthing, par exemple)
            tache::ecrire(&arrivees().join(format!("{}.calcul", t.id)), &t.texte()).map_err(|e| e.to_string())?;
            println!("{ETEINT} : « {} » partira tout seul à son retour", t.titre);
        }
        Err(e) => return Err(e),
    }
    Ok(())
}

fn arrivees() -> PathBuf {
    maison().join(".local/state/calculs/a-venir")
}

/// Celles qui attendaient sur le portable : confiées au fixe, puis effacées ici. Il ignore celles qu'il a déjà prises.
fn vider_arrivees() {
    if en_pause() {
        return;
    }
    for e in fs::read_dir(arrivees()).into_iter().flatten().flatten() {
        let nom = e.file_name().to_string_lossy().into_owned();
        let (Some(id), Ok(texte)) = (nom.strip_suffix(".calcul"), fs::read_to_string(e.path())) else { continue };
        match a_distance(&["--deposer", id], Some(&texte)) {
            Ok(_) => _ = fs::remove_file(e.path()),
            Err(m) => eprintln!("calcul : {id} : {m}"),
        }
    }
}

fn marque(id: &str) -> PathBuf {
    etat().join("importes").join(id)
}

fn deposer_entree(id: Option<&String>) -> Result<(), String> {
    let mut texte = String::new();
    std::io::stdin().take(1 << 16).read_to_string(&mut texte).map_err(|e| e.to_string())?;
    let t = Tache::lire(id.ok_or("identifiant manquant")?, &texte).ok_or("demande illisible")?;
    if marque(&t.id).exists() {
        return Ok(());
    }
    let r = deposer(&t);
    // refusée, elle doit pouvoir revenir ; notée dans la file, elle est prise même si rien n'a démarré
    if t.fichier().exists() {
        let _ = tache::ecrire(&marque(&t.id), "");
    }
    r
}

fn deposer(t: &Tache) -> Result<(), String> {
    if t.pid == 0 && !PathBuf::from(&t.dossier).is_dir() {
        return Err(format!("dossier absent sur le PC fixe : {}", t.dossier));
    }
    let avant = tache::file().iter().filter(|x| x.pid == 0 && !x.petit).count();
    tache::ecrire(&t.fichier(), &t.texte()).map_err(|e| e.to_string())?;
    demarrer_chef()?;
    match avant {
        _ if t.pid > 0 => {}
        0 => println!("« {} » est dans la file du PC fixe. Suivre : calculs", t.titre),
        n => println!("« {} » attend son tour, {n} devant. Suivre : calculs", t.titre),
    }
    Ok(())
}

fn demarrer_chef() -> Result<(), String> {
    let ok = |c: &mut Command| c.stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    // sans installer-calculs.sh il n'y a pas de fichier d'unité : une unité temporaire fait pareil
    let moi = maison().join(".local/bin/calcul");
    let pret = ok(Command::new("systemctl").args(["--user", "start", "calculs"]))
        || ok(Command::new("systemd-run").args(["--user", "--quiet", "--collect", "--unit=calculs"]).arg(moi).arg("tourner"));
    pret.then_some(()).ok_or("noté dans la file, mais rien ne démarre pour la suivre".into())
}

/// Demandes écrites pendant que le PC fixe était éteint. Chacune n'est prise qu'une fois.
pub fn importer() {
    for e in fs::read_dir(arrivees()).into_iter().flatten().flatten() {
        let nom = e.file_name().to_string_lossy().into_owned();
        let Some(id) = nom.strip_suffix(".calcul") else { continue };
        if !hotes().is_empty() {
            continue;
        }
        let Some(t) = fs::read_to_string(e.path()).ok().and_then(|x| Tache::lire(id, &x)) else { continue };
        if !marque(id).exists() && tache::ecrire(&t.fichier(), &t.texte()).is_ok() {
            let _ = tache::ecrire(&marque(id), "");
        }
    }
}

fn suivre_pid(args: &[String]) -> Result<(), String> {
    let [pid, nom, titre, journal] = args else { return Err("--suivre-pid PID NOM TITRE JOURNAL".into()) };
    let pid = pid.parse().map_err(|_| "PID illisible")?;
    let id = format!("{}-{nom}", maintenant());
    let t = Tache { id, nom: nom.clone(), titre: titre.clone(), petit: true, pid, journal: journal.clone(), ..Default::default() };
    if nom_valable(nom) { deposer(&t) } else { Err("nom refusé".into()) }
}

fn arreter(nom: &str) -> Result<(), String> {
    let t = tache::file().into_iter().find(|t| t.pid == 0 && (t.nom == nom || t.id == nom)).ok_or("pas dans la file")?;
    fs::remove_file(t.fichier()).map_err(|e| e.to_string())?;
    let _ = Command::new("systemctl").args(["--user", "stop", &t.unite()]).stderr(Stdio::null()).status();
    println!("« {} » arrêté et sorti de la file", t.titre);
    Ok(())
}

/// Sur le portable, l'affichage tourne sur le PC fixe, dans le même terminal.
pub fn afficher_a_distance(une_fois: bool) -> Option<ExitCode> {
    let h = hotes().into_iter().find(|h| ssh(h).arg("true").stdin(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()));
    let Some(h) = h else {
        println!("{ETEINT}.");
        let n = fs::read_dir(arrivees()).into_iter().flatten().count();
        if n > 0 {
            println!("Demandes notées pour son retour : {n}, dans {}", arrivees().display());
        }
        return Some(ExitCode::SUCCESS);
    };
    vider_arrivees();
    let mut c = ssh(&h);
    if une_fois {
        c.args([".local/bin/calculs", "-1"]);
    } else {
        c.args(["-t", "-q", ".local/bin/calculs"]);
    }
    eprintln!("calculs : {}", c.exec());
    Some(ExitCode::FAILURE)
}

pub fn a_un_hote() -> bool {
    !hotes().is_empty()
}

pub fn etat_courant() -> String {
    etat_ici()
}
