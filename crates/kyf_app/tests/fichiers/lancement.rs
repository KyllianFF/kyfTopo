//! Une seule fenêtre par séance, sur de vrais fils et le vrai disque, dans un dossier que l'essai crée et retire.

use crate::detour::{Act, Detour, Gate};
use crate::faux_disque::FakeDisk;
use crate::fils::Folder;
use kyf_app::files::Folders;
use kyf_app::launch::{Call, Door, Launch, MAX_PATHS};
use kyf_storage::{Disk, Fault, SystemDisk};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(300);

/// Le vrai disque, dont le dossier d'essai passe pour être à nous seuls : ses droits dépendent du poste. Le vrai contrôle s'essaie dans
/// `kyf_windows`.
#[derive(Clone)]
struct Ours;

impl Gate for Ours {
    fn ask(&self, _: &Path, _: Act) -> Result<(), Fault> {
        Ok(())
    }

    fn owns(&self) -> Option<bool> {
        Some(true)
    }
}

fn launch(folders: &Folders, paths: &[PathBuf], limit: Duration) -> Launch<Detour<SystemDisk, Ours>> {
    let disk = Detour {
        disk: SystemDisk,
        before: Ours,
    };
    Launch::with(disk, folders, paths, limit)
}

fn first(folders: &Folders, wake: impl Fn() + Send + 'static) -> Door {
    match launch(folders, &[], LONG) {
        Launch::First(place) => place.listen(wake).unwrap(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn un_second_lancement_donne_ses_fichiers_a_la_fenetre_ouverte() {
    let folder = Folder::new();
    let folders = folder.folders();
    let (wake, woken) = channel();
    let door = first(&folders, move || {
        let _ = wake.send(());
    });
    assert_eq!(door.receive(), None);
    let paths = vec![folder.at("a.kyftopo"), folder.at("b.kyftopo")];
    assert!(matches!(launch(&folders, &paths, LONG), Launch::Handed));
    woken.recv_timeout(LONG).unwrap();
    assert_eq!(door.receive(), Some(Call { paths }));
    // Relancé sans fichier : la fenêtre passe devant.
    assert!(matches!(launch(&folders, &[], LONG), Launch::Handed));
    woken.recv_timeout(LONG).unwrap();
    assert_eq!(door.receive(), Some(Call { paths: Vec::new() }));
    assert!(door.close().is_empty());
    // La place est libre.
    drop(first(&folders, || {}));
}

/// Bien des lancements pendant que la fenêtre est occupée : elle n'en prend que 256 fichiers, et le reste attend qu'elle les ait reçus.
#[test]
fn une_fenetre_occupee_ne_prend_qu_un_releve() {
    let folder = Folder::new();
    let folders = folder.folders();
    let door = first(&folders, || {});
    let senders: Vec<_> = (0..5)
        .map(|run| {
            let paths: Vec<_> = (0..100)
                .map(|one| folder.at(&format!("{run}x{one}.kyftopo")))
                .collect();
            let folders = folders.clone();
            thread::spawn(move || matches!(launch(&folders, &paths, LONG), Launch::Handed))
        })
        .collect();
    let handed = || senders.iter().filter(|sender| sender.is_finished()).count();
    let start = Instant::now();
    while handed() < 2 && start.elapsed() < LONG {
        thread::sleep(Duration::from_millis(20));
    }
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(handed(), 2);
    let mut found = Vec::new();
    while found.len() < 500 && start.elapsed() < LONG {
        found.extend(door.receive().into_iter().flat_map(|call| call.paths));
        thread::sleep(Duration::from_millis(5));
    }
    found.sort();
    found.dedup();
    assert_eq!(found.len(), 500);
    assert!(senders.into_iter().all(|sender| sender.join().unwrap()));
}

#[test]
fn une_fenetre_qui_n_ecoute_pas_ne_retient_que_le_temps_dit() {
    let folder = Folder::new();
    let folders = folder.folders();
    let place = launch(&folders, &[], LONG);
    assert!(matches!(place, Launch::First(_)));
    let start = Instant::now();
    let limit = Duration::from_millis(200);
    let path = folder.at("a.kyftopo");
    assert!(matches!(launch(&folders, &[path], limit), Launch::Alone));
    assert!(start.elapsed() >= limit && start.elapsed() < LONG);
    // Elle se met enfin à écouter : ce fichier est déjà ouvert ailleurs.
    let Launch::First(place) = place else {
        unreachable!()
    };
    let door = place.listen(|| {}).unwrap();
    thread::sleep(Duration::from_millis(700));
    assert!(door.close().is_empty());
}

/// Une faute du programme sur le fil qui écoute rend la place : les suivants ne l'attendent pas.
#[test]
fn une_faute_rend_la_place() {
    let folder = Folder::new();
    let folders = folder.folders();
    let door = first(&folders, || panic!("faute voulue par l'essai"));
    assert!(matches!(launch(&folders, &[], LONG), Launch::Handed));
    assert_eq!(door.close().len(), 1);
    drop(first(&folders, || {}));
}

/// La fenêtre se ferme juste après avoir pris un message, et le disque est lent : le lancement s'est déjà arrêté, donc ce fichier ne doit
/// pas se perdre.
#[test]
fn un_appel_pris_a_la_fermeture_est_rendu() {
    #[derive(Clone)]
    struct Slow(Arc<AtomicBool>, Sender<()>);
    impl Gate for Slow {
        fn ask(&self, path: &Path, _: Act) -> Result<(), Fault> {
            // L'opération qui suit la marque.
            if self.0.swap(false, Ordering::SeqCst) {
                let _ = self.1.send(());
                thread::sleep(Duration::from_millis(1500));
            }
            if path.extension().is_some_and(|end| end == "pris") {
                self.0.store(true, Ordering::SeqCst);
            }
            Ok(())
        }
        fn owns(&self) -> Option<bool> {
            Some(true)
        }
    }
    let folder = Folder::new();
    let folders = folder.folders();
    let (taken, takes) = channel();
    let disk = Detour {
        disk: SystemDisk,
        before: Slow(Arc::default(), taken),
    };
    let Launch::First(place) = Launch::with(disk, &folders, &[], LONG) else {
        panic!("la place est libre")
    };
    let door = place.listen(|| {}).unwrap();
    let paths = vec![folder.at("a.kyftopo")];
    let (from, own) = (folders.clone(), paths.clone());
    let other = thread::spawn(move || matches!(launch(&from, &own, LONG), Launch::Handed));
    // La marque est cherchée, puis posée : la seconde fois, le message est pris.
    takes.recv_timeout(LONG).unwrap();
    takes.recv_timeout(LONG).unwrap();
    let left = door.close();
    assert!(other.join().unwrap());
    assert_eq!(left, [Call { paths }]);
}

/// Tant qu'une fenêtre écoute, aucun lancement n'ouvre la sienne, même sur un poste chargé : l'attente permise ne compte pas ici.
#[test]
fn les_lancements_confient_leurs_fichiers_a_la_fenetre_ouverte() {
    const RUNS: usize = 6;
    let folder = Folder::new();
    let folders = folder.folders();
    let door = first(&folders, || {});
    let paths: Vec<_> = (0..RUNS)
        .map(|run| folder.at(&format!("s{run}.kyftopo")))
        .collect();
    let runs: Vec<_> = paths
        .iter()
        .map(|path| {
            let (folders, own) = (folders.clone(), vec![path.clone()]);
            thread::spawn(move || matches!(launch(&folders, &own, Duration::MAX), Launch::Handed))
        })
        .collect();
    assert!(runs.into_iter().all(|run| run.join().unwrap()));
    let mut found: Vec<_> = door.close().into_iter().flat_map(|call| call.paths).collect();
    found.sort();
    assert_eq!(found, paths);
}

/// Des lancements en même temps, des fenêtres qui s'ouvrent et se ferment : chaque fichier s'ouvre une fois, jamais deux, jamais zéro.
/// Combien se confient dépend du poste.
#[test]
fn chaque_fichier_s_ouvre_une_seule_fois() {
    const RUNS: usize = 24;
    let folder = Folder::new();
    let folders = folder.folders();
    let (opened, found) = channel::<PathBuf>();
    let runs: Vec<_> = (0..RUNS)
        .map(|run| {
            let (folders, opened) = (folders.clone(), opened.clone());
            let path = folder.at(&format!("s{run}.kyftopo"));
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(run as u64 * 53 % 900));
                let own = std::slice::from_ref(&path);
                let place = match launch(&folders, own, Duration::from_millis(900)) {
                    Launch::Handed => return,
                    Launch::First(place) => Some(place),
                    Launch::Alone => None,
                };
                opened.send(path).unwrap();
                if let Some(place) = place {
                    let door = place.listen(|| {}).unwrap();
                    thread::sleep(Duration::from_millis(650));
                    for call in door.close() {
                        call.paths.into_iter().for_each(|path| opened.send(path).unwrap());
                    }
                }
            })
        })
        .collect();
    drop(opened);
    runs.into_iter().for_each(|run| run.join().unwrap());
    let paths: Vec<_> = found.iter().collect();
    let all = (0..RUNS).map(|run| format!("s{run}.kyftopo"));
    let count = |name: &String| paths.iter().filter(|path| path.ends_with(name)).count();
    let (missing, found): (Vec<_>, Vec<_>) = all.partition(|name| count(name) == 0);
    let twice: Vec<_> = found.iter().filter(|name| count(name) > 1).collect();
    assert!(
        missing.is_empty() && twice.is_empty(),
        "jamais ouverts : {missing:?} ; ouverts plusieurs fois : {twice:?}"
    );
}

/// Sans dossier d'appels, ou avec trop de fichiers : sa propre fenêtre, et rien d'écrit.
#[test]
fn ce_qui_ne_peut_pas_se_dire_ouvre_sa_fenetre() {
    let disk = FakeDisk::default();
    let mut folders = Folders::under(Path::new("/local"));
    let many = vec![PathBuf::from("/schemas/a.kyftopo"); MAX_PATHS + 1];
    let launched = Launch::with(disk.clone(), &folders, &many, LONG);
    assert!(matches!(launched, Launch::Alone));
    folders.calls = None;
    let launched = Launch::with(disk.clone(), &folders, &[], LONG);
    assert!(matches!(launched, Launch::Alone));
    assert!(disk.list(Path::new("/local")).is_err() && disk.names().is_empty());
}
