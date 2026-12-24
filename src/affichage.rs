use crate::{a_un_hote, afficher_a_distance, etat_courant};
use crate::guet::heure_dans;
use std::fmt::Write as _;
use std::io::{IsTerminal, Write as _};
use std::process::ExitCode;
use std::time::Duration;

pub fn afficher(une_fois: bool) -> ExitCode {
    let direct = !une_fois && std::io::stdout().is_terminal();
    if a_un_hote() {
        return afficher_a_distance(!direct).unwrap_or(ExitCode::FAILURE);
    }
    loop {
        let vue = dessiner(&etat_courant(), direct || std::io::stdout().is_terminal());
        if !direct {
            print!("{vue}");
            return ExitCode::SUCCESS;
        }
        let mut o = std::io::stdout().lock();
        if write!(o, "\x1b[H\x1b[J{vue}\n\x1b[2mCtrl+C pour fermer, les calculs continuent.\x1b[0m\n").and_then(|_| o.flush()).is_err() {
            return ExitCode::SUCCESS;
        }
        drop(o);
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn duree(s: f64) -> String {
    let m = (s / 60.0).round() as u64;
    match m {
        0 => "moins d'une minute".into(),
        1..60 => format!("{m} min"),
        _ => format!("{} h {:02}", m / 60, m % 60),
    }
}

fn environ(x: &Json, cle: &str) -> &'static str {
    if x.brut(cle).is_some() { "" } else { "≈ " }
}

fn dessiner(json: &str, couleurs: bool) -> String {
    let c = |code: &str, t: &str| if couleurs { format!("\x1b[{code}m{t}\x1b[0m") } else { t.to_string() };
    let v = Json::lire(json);
    let mut r = String::new();
    let calculs = v.liste("calculs");
    let attente = v.liste("attente");
    if calculs.is_empty() && attente.is_empty() {
        r += "Aucun calcul sur le PC fixe.\n";
    }
    if let Some(t) = v.brut("tout").filter(|_| calculs.len() + attente.len() > 0) {
        let (p, s) = (t.nombre("part").unwrap_or(0.0), t.nombre("reste").unwrap_or(0.0));
        let _ = writeln!(r, "{}", c("1", &format!("Tout : {}{} %, reste {}{}, fini vers {}\n", environ(t, "part_sure"), (p * 100.0).floor(), environ(t, "sure"), duree(s), heure_dans(s))));
    }
    for x in calculs {
        let etapes = x.liste("etapes");
        let i = x.nombre("etape").unwrap_or(0.0) as usize;
        let e = etapes.get(i);
        let (n, sur) = (i + 1, etapes.len());
        let entete = if sur > 1 { format!("étape {n} sur {sur}") } else { String::new() };
        let _ = writeln!(r, "{}  {}", c("1", &x.texte("titre")), c("2", &entete));

        let p = x.nombre("part").unwrap_or(0.0);
        let plein = ((p * 30.0).floor() as usize).min(30);
        let barre = format!("{}{}", "█".repeat(plein), c("2", &"░".repeat(30 - plein)));
        let pct = format!("{}{} %", environ(x, "part_sure"), (p * 100.0).floor());
        let s = x.nombre("reste").unwrap_or(0.0);
        let temps = match x.brut("pause") {
            Some(_) if x.texte("pause").is_empty() => format!("en pause, reste {}{}", environ(x, "sure"), duree(s)),
            Some(_) => format!("en pause : {}, reste {}{}", x.texte("pause"), environ(x, "sure"), duree(s)),
            None => format!("reste {}{}, fini vers {}", environ(x, "sure"), duree(s), heure_dans(s)),
        };
        let _ = writeln!(r, "  {barre}  {pct}, {temps}");
        if let Some(e) = e {
            let (fait, total) = (e.nombre("fait").unwrap_or(0.0), e.nombre("total").unwrap_or(0.0));
            let texte = if e.texte("texte").is_empty() { "en cours".into() } else { e.texte("texte") };
            let compte = if total > 1.0 { format!(" : {fait} sur {total}") } else { String::new() };
            let _ = writeln!(r, "  {texte}{compte}");
        }
        for e in etapes.iter().skip(i + 1).take(3) {
            let d = e.nombre("prevu").map_or(String::new(), |s| format!(" ({})", duree(s)));
            let _ = writeln!(r, "  {}", c("2", &format!("puis {}{d}", e.texte("texte"))));
        }
        if sur > n + 3 {
            let _ = writeln!(r, "  {}", c("2", &format!("puis {} autres étapes", sur - n - 3)));
        }
        r.push('\n');
    }
    if !attente.is_empty() {
        r += "En attente\n";
        for (i, x) in attente.iter().enumerate() {
            let (s, fin) = (x.nombre("prevu").unwrap_or(0.0), x.nombre("fin").unwrap_or(0.0));
            let d = format!("{}{}, fini vers {}", environ(x, "sure"), duree(s), heure_dans(fin));
            let _ = writeln!(r, "  {}. {}  {}", i + 1, x.texte("titre"), c("2", &d));
        }
        r.push('\n');
    }
    let finis = v.liste("finis");
    if !finis.is_empty() {
        r += "Derniers finis\n";
        for x in finis {
            let code = x.texte("code");
            let etat = if code == "0" { format!("fini en {}", duree(x.nombre("duree").unwrap_or(0.0))) } else { format!("PAS FINI ({code})") };
            let _ = writeln!(r, "  {}  {}", x.texte("titre"), c("2", &etat));
        }
    }
    r
}

/// Juste ce qu'il faut pour relire notre propre JSON.
enum Json {
    Rien,
    Nombre(f64),
    Texte(String),
    Liste(Vec<Json>),
    Objet(Vec<(String, Json)>),
}

impl Json {
    fn lire(t: &str) -> Json {
        valeur(&mut t.trim().chars().peekable())
    }
    fn brut(&self, cle: &str) -> Option<&Json> {
        let Json::Objet(o) = self else { return None };
        o.iter().find(|(k, _)| k == cle).map(|(_, v)| v).filter(|v| !matches!(v, Json::Rien))
    }
    fn liste(&self, cle: &str) -> &[Json] {
        if let Some(Json::Liste(l)) = self.brut(cle) { l } else { &[] }
    }
    fn nombre(&self, cle: &str) -> Option<f64> {
        if let Some(Json::Nombre(n)) = self.brut(cle) { Some(*n) } else { None }
    }
    fn texte(&self, cle: &str) -> String {
        if let Some(Json::Texte(t)) = self.brut(cle) { t.clone() } else { String::new() }
    }
}

type Lettres<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn valeur(l: &mut Lettres) -> Json {
    match l.peek() {
        Some('"') => Json::Texte(texte(l)),
        Some('[') => {
            l.next();
            let mut v = Vec::new();
            while l.peek().is_some_and(|c| *c != ']') {
                v.push(valeur(l));
                l.next_if_eq(&',');
            }
            l.next();
            Json::Liste(v)
        }
        Some('{') => {
            l.next();
            let mut v = Vec::new();
            while l.peek() == Some(&'"') {
                let cle = texte(l);
                l.next();
                v.push((cle, valeur(l)));
                l.next_if_eq(&',');
            }
            l.next();
            Json::Objet(v)
        }
        _ => {
            let mut mot = String::new();
            while let Some(c) = l.next_if(|c| !",]}".contains(*c)) {
                mot.push(c);
            }
            if mot.is_empty() {
                l.next();
            }
            match mot.trim() {
                "true" => Json::Nombre(1.0),
                m => m.parse().map_or(Json::Rien, Json::Nombre),
            }
        }
    }
}

fn texte(l: &mut Lettres) -> String {
    l.next();
    let mut r = String::new();
    while let Some(c) = l.next() {
        match c {
            '"' => break,
            '\\' => match l.next() {
                Some('u') => {
                    let code: String = l.by_ref().take(4).collect();
                    r.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                }
                Some(c) => r.push(c),
                None => break,
            },
            c => r.push(c),
        }
    }
    r
}

#[cfg(test)]
mod essais {
    use super::*;

    #[test]
    fn dessin() {
        let j = r#"{"cle":"x","jeu":false,"calculs":[{"id":"a","titre":"Chambre \"3D\"","petit":false,"pause":null,"depuis":1,"part":0.22,"part_sure":true,"reste":2100,"sure":false,"etape":1,"etapes":[{"texte":"scène","fait":1,"total":1,"prevu":4},{"texte":"images 4K","fait":4,"total":18,"prevu":null},{"texte":"partage","fait":0,"total":9,"prevu":null}]}],"attente":[{"id":"b","titre":"Helium","prevu":10800,"sure":true,"fin":12900}],"finis":[]}"#;
        let v = dessiner(j, false);
        assert!(v.contains("Chambre \"3D\"  étape 2 sur 3"), "{v}");
        assert!(v.contains("  22 %, reste ≈ 35 min, fini vers "), "{v}");
        assert!(v.contains("images 4K : 4 sur 18\n  puis partage\n"), "{v}");
        assert!(v.contains("1. Helium  3 h 00, fini vers "), "{v}");
        assert!(!v.contains("inconnu"), "{v}");
    }
}
