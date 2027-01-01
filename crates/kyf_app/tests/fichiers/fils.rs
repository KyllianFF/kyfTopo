//! Les deux vrais fils, sur le vrai disque, dans un dossier que l'essai crée et retire.

use crate::detour::{Act, Detour};
use crate::monde::{bytes, small};
use kyf_app::Command;
use kyf_app::files::{
    Demand, Disks, Errand, FileJob, FileReply, Folders, RecoveryJob, RecoveryReply, Reply, State, Work,
};
use kyf_app::model::Position;
use kyf_app::tabs::Tabs;
use kyf_storage::{Cause, Fault, Secrecy, SystemDisk};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PREFIX: &str = "kyftopo-fichiers-";
const LONG: Duration = Duration::from_secs(300);

/// Un dossier à cet essai. Comme celui des essais de `kyf_storage` : là où le dit `KYFTOPO_ESSAI_DISQUE`, sinon parmi les fichiers
/// temporaires, et jamais dans un dossier synchronisé.
pub struct Folder(PathBuf);

#[cfg(windows)]
fn is_synced(place: &Path) -> bool {
    let marks =
        |folder| std::os::windows::fs::MetadataExt::file_attributes(&std::fs::metadata(folder).unwrap());
    place.ancestors().any(|folder| marks(folder) & 0x18_0400 != 0)
}

#[cfg(not(windows))]
fn is_synced(_place: &Path) -> bool {
    false
}

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
        let place = std::fs::canonicalize(place).unwrap();
        assert!(!is_synced(&place), "dossier synchronisé : en choisir un autre");
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = place.join(format!("{PREFIX}{}-{number}", std::process::id()));
        assert!(folder.parent() == Some(&*place));
        std::fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    /// Un nom simple, sous ce dossier : vérifié avant toute écriture.
    pub fn at(&self, name: &str) -> PathBuf {
        assert!(!name.is_empty() && name.bytes().all(|one| one.is_ascii_alphanumeric() || one == b'.'));
        assert!(!name.starts_with('.') && !name.ends_with('.'));
        let path = self.0.join(name);
        assert!(path.parent() == Some(&*self.0));
        path
    }

    pub fn folders(&self) -> Folders {
        let folders = Folders::under(&self.at("local"));
        for folder in [
            &folders.recovery,
            &folders.versions,
            folders.calls.as_ref().unwrap(),
        ] {
            assert!(folder.starts_with(&self.0));
        }
        folders
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let name = self.0.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with(PREFIX));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Fait vivre les onglets jusqu'à ce que `done` soit vrai.
fn live(tabs: &mut Tabs, disks: &Disks, woken: &Receiver<()>, start: Instant, done: impl Fn(&Tabs) -> bool) {
    loop {
        while let Some(reply) = disks.receive() {
            tabs.receive(reply, start.elapsed());
        }
        for demand in tabs.tick(start.elapsed()) {
            disks.send(demand);
        }
        if done(tabs) {
            return;
        }
        let now = start.elapsed();
        assert!(now < LONG, "rien n'arrive");
        let wait = tabs.wake(now).map_or(LONG, |wake| wake.saturating_sub(now));
        let _ = woken.recv_timeout(wait.clamp(Duration::from_millis(1), Duration::from_secs(1)));
    }
}

#[test]
fn ouvrir_modifier_enregistrer_sur_le_vrai_disque() {
    let folder = Folder::new();
    let path = folder.at("a.kyftopo");
    std::fs::write(&path, bytes(small(1))).unwrap();
    let (wake, woken) = channel();
    let disks = Disks::start(folder.folders(), move || {
        let _ = wake.send(());
    })
    .unwrap();
    let (mut tabs, start) = (Tabs::new(), Instant::now());
    tabs.open([path.clone()]);
    live(&mut tabs, &disks, &woken, start, |tabs| tabs.shown().is_some());
    let session = tabs.session_mut().unwrap();
    let objects = vec![session.document().devices()[0].id.clone()];
    let by = Position { x: 20.0, y: 0.0 };
    session.play(&Command::Move { objects, by }).unwrap().unwrap();
    let work = tabs.shown().unwrap().work();
    let _ = tabs.save(work, start.elapsed());
    live(&mut tabs, &disks, &woken, start, |tabs| {
        tabs.shown().unwrap().state(start.elapsed()) == State::Saved
    });
    let found = kyf_app::files::open(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        found.session.document(),
        tabs.shown().unwrap().session().document()
    );
    tabs.quit(start.elapsed());
    live(&mut tabs, &disks, &woken, start, |tabs| {
        tabs.is_ready_to_quit(start.elapsed())
    });
    assert!(disks.finish(LONG, |_| Vec::new()));
    // Plus aucune copie de reprise, ni son dossier.
    let left = std::fs::read_dir(folder.folders().recovery).map_or(0, Iterator::count);
    assert_eq!(left, 0);
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 2);
}

/// Un partage muet retient le fil des fichiers. Celui des reprises continue, et la fermeture n'attend pas.
#[test]
fn un_partage_muet_ne_bloque_pas_la_reprise() {
    let folder = Folder::new();
    let path = folder.at("a.kyftopo");
    std::fs::write(&path, bytes(small(1))).unwrap();
    let (gate, mute) = channel::<()>();
    let (mute, far) = (Arc::new(Mutex::new(mute)), path.clone());
    let disk = Detour {
        disk: SystemDisk,
        before: move |path: &Path, _: Act| -> Result<(), Fault> {
            if path == far {
                let _ = mute.lock().unwrap().recv();
            }
            Ok(())
        },
    };
    let (wake, woken) = channel();
    let disks = Disks::with(disk.clone(), disk, folder.folders(), move || {
        let _ = wake.send(());
    })
    .unwrap();
    let (far, near) = (Work::start(), Work::start());
    disks.send(Demand::File(Errand::new(far, &path), FileJob::Open(path)));
    let saving = kyf_app::session::Session::new(small(2)).saving();
    let write = RecoveryJob::Write(saving, kyf_app::files::Note::default(), Secrecy::Ordinary);
    disks.send(Demand::Recovery(near, write));
    woken.recv_timeout(LONG).unwrap();
    let reply = disks.receive().unwrap();
    assert!(matches!(reply, Reply::Recovery(work, RecoveryReply::Written(_, Ok(()))) if work == near));
    assert!(disks.receive().is_none());
    let start = Instant::now();
    assert!(!disks.finish(Duration::from_millis(200), |_| Vec::new()));
    assert!(start.elapsed() < Duration::from_secs(10));
    drop(gate);
    // Le fil se finit seul une fois le partage revenu ; le dossier peut alors partir.
    std::thread::sleep(Duration::from_millis(200));
}

/// Une faute du programme dans une demande : une réponse, et le fil continue.
#[test]
fn une_faute_ne_tue_pas_le_fil() {
    let folder = Folder::new();
    let path = folder.at("a.kyftopo");
    std::fs::write(&path, bytes(small(1))).unwrap();
    let bad = folder.at("piege.kyftopo");
    let trap = bad.clone();
    let disk = Detour {
        disk: SystemDisk,
        before: move |path: &Path, _: Act| -> Result<(), Fault> {
            assert!(path != trap, "faute voulue par l'essai");
            Ok(())
        },
    };
    let (wake, woken) = channel();
    let disks = Disks::with(disk.clone(), disk, folder.folders(), move || {
        let _ = wake.send(());
    })
    .unwrap();
    disks.send(Demand::File(Errand::new(Work::start(), &bad), FileJob::Open(bad)));
    disks.send(Demand::File(
        Errand::new(Work::start(), &path),
        FileJob::Open(path),
    ));
    let mut replies = Vec::new();
    while replies.len() < 2 {
        woken.recv_timeout(LONG).unwrap();
        replies.extend(std::iter::from_fn(|| disks.receive()));
    }
    assert!(matches!(replies[0], Reply::File(_, FileReply::NotOpened(_))));
    assert!(matches!(replies[1], Reply::File(_, FileReply::Opened(_))));
    assert!(disks.finish(LONG, |_| Vec::new()));
}

/// Une faute sur le fil des reprises se rattrape et se dit : pour une copie à écrire, à retirer, et pour la recherche du lancement.
#[test]
fn une_faute_ne_tue_pas_le_fil_des_reprises() {
    let folder = Folder::new();
    let is_broken = Arc::new(AtomicBool::new(true));
    let broken = Arc::clone(&is_broken);
    let disk = Detour {
        disk: SystemDisk,
        before: move |_: &Path, _: Act| -> Result<(), Fault> {
            assert!(!broken.load(Ordering::SeqCst), "faute voulue par l'essai");
            Ok(())
        },
    };
    let (wake, woken) = channel();
    let disks = Disks::with(disk.clone(), disk, folder.folders(), move || {
        let _ = wake.send(());
    })
    .unwrap();
    let work = Work::start();
    let write = |number| {
        let saving = kyf_app::session::Session::new(small(number)).saving();
        let note = kyf_app::files::Note::default();
        Demand::Recovery(work, RecoveryJob::Write(saving, note, Secrecy::Ordinary))
    };
    let next = || {
        woken.recv_timeout(LONG).unwrap();
        disks.receive().unwrap()
    };
    disks.send(write(1));
    assert!(matches!(
        next(),
        Reply::Recovery(_, RecoveryReply::Written(_, Err(_)))
    ));
    disks.send(Demand::Recovery(work, RecoveryJob::Discard));
    next();
    disks.send(Demand::Recovery(work, RecoveryJob::Leftovers));
    next();
    is_broken.store(false, Ordering::SeqCst);
    disks.send(write(2));
    assert!(matches!(
        next(),
        Reply::Recovery(_, RecoveryReply::Written(_, Ok(())))
    ));
    assert!(disks.finish(LONG, |_| Vec::new()));
}

/// Deux emplacements, dont un muet : l'autre enregistre pendant ce temps, et la fermeture n'attend que le temps dit.
#[test]
fn un_partage_muet_ne_retarde_pas_un_disque_sain() {
    let folder = Folder::new();
    let near = folder.at("a.kyftopo");
    std::fs::write(&near, bytes(small(1))).unwrap();
    // Un partage qui n'existe pas : le détour le retient avant que le vrai disque n'en sache rien.
    let far = PathBuf::from(if cfg!(windows) {
        r"\\partage.invalid\plans\a.kyftopo"
    } else {
        "//partage.invalid/plans/a.kyftopo"
    });
    let (gate, mute) = channel::<()>();
    let (mute, held) = (Arc::new(Mutex::new(mute)), far.clone());
    let disk = Detour {
        disk: SystemDisk,
        before: move |path: &Path, _: Act| -> Result<(), Fault> {
            if path.starts_with(held.parent().unwrap()) {
                let _ = mute.lock().unwrap().recv();
                return Err(Fault::new(Cause::Unreachable));
            }
            Ok(())
        },
    };
    let (wake, woken) = channel();
    let disks = Disks::with(disk.clone(), disk, folder.folders(), move || {
        let _ = wake.send(());
    })
    .unwrap();
    disks.send(Demand::File(Errand::new(Work::start(), &far), FileJob::Open(far)));
    let work = Work::start();
    disks.send(Demand::File(Errand::new(work, &near), FileJob::Open(near)));
    woken.recv_timeout(LONG).unwrap();
    let Some(Reply::File(errand, FileReply::Opened(_))) = disks.receive() else {
        panic!("le disque sain a attendu")
    };
    assert_eq!(errand.work(), work);
    let start = Instant::now();
    assert!(!disks.finish(Duration::from_millis(200), |_| Vec::new()));
    assert!(start.elapsed() < Duration::from_secs(10));
    drop(gate);
    std::thread::sleep(Duration::from_millis(200));
}

/// Lâchés sans `finish`, les fils font ce qui est demandé, puis s'arrêtent : le réveil qu'ils tenaient est lâché avec eux.
#[test]
fn des_fils_laches_s_arretent() {
    let folder = Folder::new();
    let path = folder.at("a.kyftopo");
    std::fs::write(&path, bytes(small(1))).unwrap();
    let (wake, woken) = channel();
    let disks = Disks::start(folder.folders(), move || {
        let _ = wake.send(());
    })
    .unwrap();
    disks.send(Demand::File(
        Errand::new(Work::start(), &path),
        FileJob::Open(path),
    ));
    drop(disks);
    woken.recv_timeout(LONG).unwrap();
    assert_eq!(woken.recv_timeout(LONG), Err(RecvTimeoutError::Disconnected));
}
