//! Le vrai disque et les vrais droits, dans un dossier d'essai. Ni le registre, ni le menu Démarrer, ni le Bureau ne sont écrits : ces essais
//! tournent aussi sur le poste de quelqu'un.

use kyf_install::{Engine, Machine, Refusal, Stop, SystemMachine};
use kyf_storage::SystemDisk;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

fn engine() -> Engine<'static, SystemDisk, SystemMachine> {
    Engine::new(&SystemDisk, &SystemMachine)
}

/// Un dossier neuf et privé, retiré à la fin.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
        // Avec les barres de Windows : `mklink` prend les autres pour des options.
        let place: PathBuf = place.components().collect();
        std::fs::create_dir_all(&place).unwrap();
        // Son nom entier : chez GitHub, il arrive en court (« RUNNER~1 »), et deux chemins d'un même dossier ne se comparent plus.
        let whole = place.canonicalize().unwrap();
        let whole = whole.to_string_lossy();
        let place = PathBuf::from(whole.strip_prefix(r"\\?\").unwrap_or(&whole));
        // Un nom par dossier : le précédent n'est peut-être pas encore parti.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = place.join(format!("kyftopo-{name}-{}-{next}", std::process::id()));
        SystemMachine.make_private_folder(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        comes(|| !self.0.exists() || std::fs::remove_dir_all(&self.0).is_ok());
    }
}

/// Attend que ceci soit vrai, vingt secondes au plus : un antivirus lit ce qui vient d'être écrit, et un programme mort se tient encore.
pub fn comes(mut is_true: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !is_true() {
        if start.elapsed() > Duration::from_secs(20) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

fn system32(program: &str) -> std::process::Command {
    std::process::Command::new(
        SystemMachine
            .places()
            .unwrap()
            .windows
            .join("System32")
            .join(program),
    )
}

pub fn junction(link: &Path, to: &Path) {
    let made = system32("cmd.exe")
        .args(["/d", "/c", "mklink", "/j"])
        .args([link, to])
        .output()
        .unwrap();
    assert!(made.status.success());
}

/// Les utilisateurs du poste peuvent y écrire. Par leur numéro : leur nom change avec la langue.
pub fn open_to_others(folder: &Path) {
    let granted = system32("icacls.exe")
        .arg(folder)
        .args(["/grant", "*S-1-5-32-545:(M)"])
        .output();
    assert!(granted.unwrap().status.success());
}

/// Le dossier prévu convient sur un vrai compte : rien de ce qui le contient n'est à d'autres.
#[test]
fn le_dossier_prevu_convient() {
    let usual = SystemMachine
        .places()
        .unwrap()
        .local_data
        .join("Programs")
        .join("kyfTopo");
    let found = engine().check_folder(&usual.to_string_lossy());
    // Occupé si quelqu'un y a mis autre chose.
    assert!(
        matches!(&found, Ok(folder) if *folder == usual) || found == Err(Stop::Refused(Refusal::Occupied)),
        "{found:?}"
    );
}

#[test]
fn une_jonction_mene_a_son_vrai_dossier() {
    let folder = Folder::new("jonction");
    let (link, windows) = (folder.0.join("lien"), SystemMachine.places().unwrap().windows);
    junction(&link, &windows);
    let found = engine().check_folder(&link.join("kyfTopo").to_string_lossy());
    std::fs::remove_dir(&link).unwrap();
    assert_eq!(found, Err(Stop::Refused(Refusal::Windows)));
}

#[test]
fn les_dossiers_de_windows_se_refusent() {
    let places = SystemMachine.places().unwrap();
    for (folder, refusal) in [
        (places.windows.join("kyfTopo"), Refusal::Windows),
        (places.profile.clone(), Refusal::Personal),
        (places.local_data.join("kyfTopo"), Refusal::Data),
        (r"\\localhost\c$\kyfTopo".into(), Refusal::Share),
    ] {
        let found = engine().check_folder(&folder.to_string_lossy());
        assert_eq!(found, Err(Stop::Refused(refusal)));
    }
}

/// Un dossier que les autres comptes peuvent changer, ou dont ils peuvent renommer celui qui le contient.
#[test]
fn un_dossier_ouvert_aux_autres_se_refuse() {
    let folder = Folder::new("ouvert");
    let inside = folder.0.join("outils");
    std::fs::create_dir(&inside).unwrap();
    let check = || engine().check_folder(&inside.join("kyfTopo").to_string_lossy());
    assert!(check().is_ok());
    open_to_others(&folder.0);
    assert_eq!(check(), Err(Stop::Refused(Refusal::Exposed)));
}
