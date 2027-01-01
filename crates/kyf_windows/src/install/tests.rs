use super::*;
use crate::owner::{Others, is_private, others};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Un dossier neuf, à cet essai. Il part avec lui, même s'il échoue.
pub(crate) struct Folder(PathBuf);

impl std::ops::Deref for Folder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Un programme qui vient de s'arrêter se tient encore un instant.
        comes(|| !self.0.exists() || std::fs::remove_dir_all(&self.0).is_ok());
    }
}

pub(crate) fn folder(name: &str) -> Folder {
    let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
    let folder = place.join(format!("kyftopo-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    Folder(folder)
}

/// Attend que ceci soit vrai, vingt secondes au plus : l'effacement vient quelques secondes après l'arrêt, et le poste peut être chargé.
fn comes(mut is_true: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !is_true() {
        if start.elapsed() > Duration::from_secs(20) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

#[test]
fn un_dossier_nait_prive() {
    let folder = folder("prive");
    let private = folder.join("à moi");
    make_private_folder(&private).unwrap();
    assert!(is_private(&private).unwrap());
    assert_eq!(others(&private).unwrap(), Others::default());
    // Ce qui s'y crée l'est aussi, et l'on y écrit.
    std::fs::create_dir(private.join("dedans")).unwrap();
    assert!(is_private(&private.join("dedans")).unwrap());
    assert_eq!(
        make_private_folder(&private).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
}

#[test]
fn la_place_libre_se_lit() {
    assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
    assert!(free_space(Path::new(r"C:\kyfTopo absent\dedans")).is_err());
}

/// Un nom à cet essai : le vrai pourrait servir en ce moment.
#[test]
fn un_seul_a_son_tour() {
    let name = format!("kyfTopo-essai-{}", std::process::id());
    let first = take_turn(&name).unwrap();
    assert!(first.is_some() && take_turn(&name).unwrap().is_none());
    drop(first);
    assert!(take_turn(&name).unwrap().is_some());
}

/// L'essai relancé sur lui-même, sans fenêtre : il fait ce que dit cette variable.
const ROLE: &str = "KYFTOPO_ESSAI_ROLE";

/// Une copie de cet essai, prête à ne lancer que `le_programme_relance`.
fn copy(path: &Path, role: &str) -> Command {
    std::fs::copy(std::env::current_exe().unwrap(), path).unwrap();
    again(path, role)
}

fn again(path: &Path, role: &str) -> Command {
    let mut command = Command::new(path);
    command
        .args(["--exact", "install::tests::le_programme_relance"])
        .env(ROLE, role)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

/// Lancé comme la copie du désinstallateur.
fn vanishing(program: &Path, role: &str) -> std::process::Child {
    let mut command = copy(program, role);
    let _open = open_to_vanish(program).unwrap();
    command.spawn().unwrap()
}

/// Ne fait rien, sauf relancé par un des essais qui suivent.
#[test]
fn le_programme_relance() {
    let Ok(role) = std::env::var(ROLE) else { return };
    if role == "tient" {
        // Tenu, notre propre fichier ne se change, ne se renomme ni ne se retire.
        let (own, _held) = (std::env::current_exe().unwrap(), hold_own_program().unwrap());
        let shared = |error: io::Error| error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32);
        assert!(OpenOptions::new().append(true).open(&own).is_err_and(shared));
        assert!(std::fs::rename(&own, own.with_extension("autre")).is_err_and(shared));
        // Il se lit et se lance encore.
        assert!(std::fs::read(&own).is_ok());
        assert!(
            again(&own, "attend")
                .stdin(Stdio::null())
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    if role != "attend" {
        vanish_after_exit(&crate::folders::windows().unwrap()).unwrap();
    }
    // Jusqu'à ce que l'essai ferme le tuyau.
    let _ = io::stdin().read_line(&mut String::new());
    match &*role {
        "meurt" => std::process::abort(),
        "finit" => outlast_exit(&crate::folders::windows().unwrap()).unwrap(),
        _ => {}
    }
}

#[test]
fn un_programme_ouvert_ne_se_retient_pas_et_un_retenu_ne_se_lance_pas() {
    let folder = folder("retenu");
    let (program, other) = (folder.join("programme.exe"), folder.join("autre.exe"));
    let mut running = copy(&program, "attend").spawn().unwrap();
    assert!(hold_program(&program).unwrap().is_none());
    drop(running.stdin.take());
    running.wait().unwrap();
    // Un antivirus peut encore le lire.
    assert!(comes(|| hold_program(&program).unwrap().is_some()));
    let held = hold_program(&program).unwrap().unwrap();
    let refused = again(&program, "attend").spawn().unwrap_err();
    assert_eq!(refused.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
    // Il se remplace sans être lâché, et le nouveau se lance.
    std::fs::copy(&program, &other).unwrap();
    crate::files::replace_file(&other, &program).unwrap();
    let mut new = again(&program, "attend").spawn().unwrap();
    drop((held, new.stdin.take()));
    assert!(new.wait().unwrap().success());
    assert!(hold_program(&folder.join("absent.exe")).is_err());
}

/// Tenu, un dossier garde son nom et sa place, et ceux qui le contiennent aussi. On y travaille comme avant.
#[test]
fn un_dossier_tenu_ne_bouge_pas() {
    let above = folder("tenu");
    let held = above.join("dedans");
    std::fs::create_dir(&held).unwrap();
    let anchor = hold_folder(&held).unwrap();
    let other = above.with_extension("autre");
    assert!(std::fs::rename(&held, above.join("ailleurs")).is_err());
    assert!(std::fs::rename(&*above, &other).is_err());
    assert!(std::fs::remove_dir(&held).is_err());
    std::fs::write(held.join("a"), b"a").unwrap();
    std::fs::rename(held.join("a"), held.join("b")).unwrap();
    std::fs::remove_file(held.join("b")).unwrap();
    drop(anchor);
    std::fs::remove_dir(&held).unwrap();
    assert!(hold_folder(&held).is_err());
}

/// Un antivirus le lit encore à sa mort : il part quand cette lecture finit.
#[test]
fn un_lecteur_ne_fait_que_retarder_l_effacement() {
    let folder = folder("lecteur");
    let program = folder.join("programme.exe");
    let mut running = vanishing(&program, "finit");
    let reader = File::open(&program).unwrap();
    drop(running.stdin.take());
    running.wait().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    drop(reader);
    assert!(comes(|| !program.exists()));
}

/// Un autre tient encore son image à sa mort, plus longtemps que `net.exe` : il peut rester pour de bon. Il est alors entier, et libre : le
/// passage suivant l'efface (`kyf_install`, `une_copie_restee_part_au_passage_suivant`).
#[test]
fn une_image_tenue_laisse_au_pire_un_programme_libre() {
    let folder = folder("image");
    let program = folder.join("programme.exe");
    let mut running = vanishing(&program, "finit");
    let mut other = again(&program, "attend").spawn().unwrap();
    drop(running.stdin.take());
    running.wait().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(program.exists());
    drop(other.stdin.take());
    other.wait().unwrap();
    assert!(comes(
        || !program.exists() || std::fs::remove_file(&program).is_ok()
    ));
}

/// Arrêté net, il n'a pas pu se faire suivre : il part presque toujours. Sinon il reste seul, libre, et le passage suivant l'efface.
#[test]
fn un_programme_arrete_net_part_ou_reste_libre() {
    let folder = folder("net");
    let mut gone = 0;
    for rank in 0..5 {
        let program = folder.join(format!("{rank}.exe"));
        let mut running = vanishing(&program, "meurt");
        drop(running.stdin.take());
        running.wait().unwrap();
        if comes(|| !program.exists()) {
            gone += 1;
        } else {
            eprintln!("{rank} : Windows l'a laissé");
            std::fs::remove_file(&program).unwrap();
        }
    }
    // Sans les témoins, aucun ne partirait.
    assert!(gone >= 2, "{gone}");
}

#[test]
fn l_installateur_tient_son_propre_fichier() {
    let folder = folder("tient");
    let program = folder.join("installateur.exe");
    assert!(copy(&program, "tient").status().unwrap().success());
}

/// Le désinstallateur : il s'efface en s'arrêtant.
#[test]
fn un_programme_s_efface_en_s_arretant() {
    let folder = folder("efface");
    let program = folder.join("finit.exe");
    let mut running = vanishing(&program, "finit");
    std::thread::sleep(Duration::from_millis(300));
    // Il tourne toujours, et il est encore là.
    assert!(running.try_wait().unwrap().is_none() && program.exists());
    drop(running.stdin.take());
    running.wait().unwrap();
    assert!(comes(|| !program.exists()));
    // S'il ne se lance pas, il s'efface quand même.
    let program = folder.join("jamais.exe");
    std::fs::write(&program, b"rien").unwrap();
    drop(open_to_vanish(&program).unwrap());
    assert!(!program.exists());
}
