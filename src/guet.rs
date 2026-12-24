use crate::tache::maintenant;
use std::ffi::{CString, c_char, c_int, c_long, c_short, c_ulong};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;

unsafe extern "C" {
    fn inotify_init1(options: c_int) -> c_int;
    fn inotify_add_watch(fd: c_int, chemin: *const c_char, masque: u32) -> c_int;
    fn poll(fds: *mut Attente, n: c_ulong, ms: c_int) -> c_int;
    fn localtime_r(quand: *const c_long, tm: *mut Tm) -> *mut Tm;
}

#[repr(C)]
struct Tm {
    sec: c_int,
    min: c_int,
    heure: c_int,
    reste: [c_int; 6],
    decalage: c_long,
    zone: *const c_char,
}

fn locale(quand: c_long) -> Tm {
    let mut tm = Tm { sec: 0, min: 0, heure: 0, reste: [0; 6], decalage: 0, zone: std::ptr::null() };
    // SAFETY : Tm a la disposition de struct tm (glibc), et les deux pointeurs vivent pendant l'appel.
    unsafe { localtime_r(&quand, &mut tm) };
    tm
}

/// L'heure qu'il sera dans « s » secondes : « 18 h 58 ».
pub fn heure_dans(s: f64) -> String {
    let tm = locale((maintenant() as f64 + s) as c_long);
    format!("{} h {:02}", tm.heure, tm.min)
}

pub fn seconde_du_jour() -> u64 {
    let tm = locale(maintenant() as c_long);
    (tm.heure * 3600 + tm.min * 60 + tm.sec) as u64
}

#[repr(C)]
struct Attente {
    fd: c_int,
    voulu: c_short,
    recu: c_short,
}

const IN_MOVED_TO: u32 = 0x80;
const IN_CLOEXEC: c_int = 0o2000000;
const POLLIN: c_short = 1;

/// Dort jusqu'à ce qu'un fichier soit remplacé dans le dossier, sans se réveiller entre-temps.
pub struct Guet(File);

impl Guet {
    pub fn nouveau(dossier: &Path) -> Option<Guet> {
        let chemin = CString::new(dossier.as_os_str().as_bytes()).ok()?;
        // SAFETY : le descripteur est neuf et n'appartient qu'à ce File ; le chemin vit pendant l'appel.
        unsafe {
            let fd = inotify_init1(IN_CLOEXEC);
            if fd < 0 {
                return None;
            }
            let f = File::from_raw_fd(fd);
            (inotify_add_watch(fd, chemin.as_ptr(), IN_MOVED_TO) >= 0).then_some(Guet(f))
        }
    }

    /// Rend faux si « lien » (l'entrée standard) s'est fermé : plus personne n'attend la réponse.
    pub fn attendre(&mut self, au_plus: Duration, lien: bool) -> bool {
        let mut fds = [Attente { fd: self.0.as_raw_fd(), voulu: POLLIN, recu: 0 }, Attente { fd: 0, voulu: POLLIN, recu: 0 }];
        let n = if lien { 2 } else { 1 };
        // SAFETY : le tableau contient au moins n entrées valides.
        unsafe { poll(fds.as_mut_ptr(), n, au_plus.as_millis() as c_int) };
        if fds[0].recu != 0 {
            let _ = self.0.read(&mut [0; 4096]);
        }
        fds[1].recu == 0
    }
}
