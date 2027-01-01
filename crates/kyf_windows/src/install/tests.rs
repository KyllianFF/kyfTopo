use super::*;
use crate::owner::{Others, is_private, others};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Un dossier neuf, à cet essai.
pub(crate) fn folder(name: &str) -> PathBuf {
    let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
    let folder = place.join(format!("kyftopo-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Attend que ceci soit vrai, dix secondes au plus.
fn comes(mut is_true: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !is_true() {
        if start.elapsed() > Duration::from_secs(10) {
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
    std::fs::remove_dir_all(folder).unwrap();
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
    if role == "meurt" {
        std::process::abort();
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
    assert!(comes(|| std::fs::remove_dir_all(&folder).is_ok()));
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
    assert!(std::fs::rename(&above, &other).is_err());
    assert!(std::fs::remove_dir(&held).is_err());
    std::fs::write(held.join("a"), b"a").unwrap();
    std::fs::rename(held.join("a"), held.join("b")).unwrap();
    std::fs::remove_file(held.join("b")).unwrap();
    drop(anchor);
    std::fs::remove_dir(&held).unwrap();
    assert!(hold_folder(&held).is_err());
    std::fs::remove_dir(&above).unwrap();
}

#[test]
fn l_installateur_tient_son_propre_fichier() {
    let folder = folder("tient");
    let program = folder.join("installateur.exe");
    assert!(copy(&program, "tient").status().unwrap().success());
    assert!(comes(|| std::fs::remove_dir_all(&folder).is_ok()));
}

/// Le désinstallateur : il s'efface en s'arrêtant, même brutalement.
#[test]
fn un_programme_s_efface_en_s_arretant() {
    let folder = folder("efface");
    for role in ["finit", "meurt"] {
        let program = folder.join(format!("{role}.exe"));
        let mut command = copy(&program, role);
        let open = open_to_vanish(&program).unwrap();
        let mut running = command.spawn().unwrap();
        drop(open);
        std::thread::sleep(Duration::from_millis(300));
        // Il tourne toujours, et il est encore là.
        assert!(
            running.try_wait().unwrap().is_none() && program.exists(),
            "{role}"
        );
        drop(running.stdin.take());
        running.wait().unwrap();
        assert!(comes(|| !program.exists()), "{role}");
    }
    // S'il ne se lance pas, il s'efface quand même.
    let program = folder.join("jamais.exe");
    std::fs::write(&program, b"rien").unwrap();
    drop(open_to_vanish(&program).unwrap());
    assert!(!program.exists());
    std::fs::remove_dir(folder).unwrap();
}
