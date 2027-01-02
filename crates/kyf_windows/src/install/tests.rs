use super::*;
use crate::owner::{Others, is_private, others};
use std::io::Read;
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
    // Son nom entier : chez GitHub, il arrive en court (« RUNNER~1 »), et un chemin relu ailleurs ne serait plus le même texte.
    let whole = place.canonicalize().unwrap();
    let whole = whole.to_string_lossy();
    let place = Path::new(whole.strip_prefix(r"\\?\").unwrap_or(&whole));
    let folder = place.join(format!("kyftopo-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    Folder(folder)
}

/// Attend que ceci soit vrai, vingt secondes au plus : l'effacement vient quelques secondes après l'arrêt, et le poste peut être chargé.
fn comes(is_true: impl FnMut() -> bool) -> bool {
    comes_within(Duration::from_secs(20), is_true)
}

fn comes_within(most: Duration, mut is_true: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !is_true() {
        if start.elapsed() > most {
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
const AGAIN: [&str; 2] = ["--exact", "install::tests::le_programme_relance"];

/// Une copie de cet essai, prête à ne lancer que `le_programme_relance`.
fn copy(path: &Path, role: &str) -> Command {
    std::fs::copy(std::env::current_exe().unwrap(), path).unwrap();
    again(path, role)
}

fn again(path: &Path, role: &str) -> Command {
    let mut command = Command::new(path);
    command
        .args(AGAIN)
        .env(ROLE, role)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

/// Ce que fait le programme lancé par [`alone`], et sur quel fichier.
const NEXT: &str = "KYFTOPO_ESSAI_SUITE";
const PROGRAM: &str = "KYFTOPO_ESSAI_PROGRAMME";

/// Un programme à part, comme `desinstaller.exe`, pour ouvrir « à supprimer à la fermeture ». Jamais dans celui des essais : ils tournent
/// ensemble, et tout ce que lance un voisin au même moment hériterait de cette ouverture (`un_voisin_lance_au_meme_moment_retient_la_copie`).
fn alone(program: &Path, role: &str, next: &str) -> Command {
    let mut command = again(&std::env::current_exe().unwrap(), role);
    command.env(NEXT, next).env(PROGRAM, program);
    command
}

/// Lancé comme la copie du désinstallateur. Ce qui est rendu finit avec elle, comme elle, et lui donne son entrée.
fn vanishing(program: &Path, role: &str) -> std::process::Child {
    std::fs::copy(std::env::current_exe().unwrap(), program).unwrap();
    alone(program, "lance", role).spawn().unwrap()
}

/// kyfTopo, ou tout autre programme qui dure : il dit qu'il est là, puis attend que l'essai le ferme.
fn lasting(program: &Path) -> Command {
    let mut command = alone(program, "dure", "");
    command.stdin(Stdio::null());
    command
}

fn here(program: &Path) -> PathBuf {
    program.with_extension("la")
}

fn end(program: &Path) -> PathBuf {
    program.with_extension("fin")
}

fn folder_of(program: &Path) -> &Path {
    program.parent().unwrap()
}

/// Ferme celui qui dure, et attend qu'il l'ait vu.
fn close(program: &Path) {
    std::fs::write(end(program), "").unwrap();
    assert!(comes(|| !here(program).exists()));
}

/// Les rôles d'un programme lancé à part. Faux : ce n'en est pas un.
fn plays_alone(role: &str) -> bool {
    let Some(program) = std::env::var_os(PROGRAM).map(PathBuf::from) else {
        return false;
    };
    let next = std::env::var(NEXT).unwrap();
    let begin = |command: &mut Command| {
        let started = command.spawn().unwrap();
        assert!(comes(|| here(&program).exists()));
        started
    };
    match role {
        "lance" => {
            let open = open_to_vanish(&program).unwrap();
            let mut running = again(&program, &next).stdin(Stdio::inherit()).spawn().unwrap();
            drop(open);
            assert!(running.wait().unwrap().success());
        }
        "ouvre" => drop(open_to_vanish(&program).unwrap()),
        // Un voisin se lance pendant que l'ouverture peut se transmettre : avec elle, ou sans.
        "voisin" => {
            let open = open_to_vanish(&program).unwrap();
            drop(begin(lasting(&program).inherit_handles(next == "herite")));
            let mut running = again(&program, "attend").stdin(Stdio::null()).spawn().unwrap();
            drop(open);
            running.wait().unwrap();
        }
        "dure" => {
            std::fs::write(here(&program), "").unwrap();
            // Le dossier parti, l'essai est fini : rien ne doit lui survivre.
            let is_over = || end(&program).exists() || !folder_of(&program).exists();
            assert!(comes_within(Duration::from_secs(90), is_over));
            let _ = std::fs::remove_file(here(&program));
        }
        // La copie, puis celui qui a la fenêtre, puis kyfTopo lancé par lui.
        "garde" => {
            let windows = crate::folders::windows().unwrap();
            vanish_after_exit(&windows).unwrap();
            let mut window = Command::new(&program);
            window
                .args(AGAIN)
                .env(ROLE, "fenetre")
                .creation_flags(CREATE_NO_WINDOW);
            assert_eq!(run_next(&mut window).unwrap(), Some(0));
            outlast_exit(&windows).unwrap();
        }
        "fenetre" => {
            // Un autre fichier que la copie, comme kyfTopo : sinon, c'est son image qui la retiendrait.
            let mut other = Command::new(program.with_file_name("autre.exe"));
            other
                .args(AGAIN)
                .env(ROLE, "dure")
                .creation_flags(CREATE_NO_WINDOW);
            drop(begin(&mut other));
        }
        _ => return false,
    }
    true
}

/// La cause des échecs groupés de ces essais : un programme lancé par un autre fil pendant que l'ouverture peut se transmettre la garde
/// jusqu'à sa propre fin, même s'il n'a rien à voir avec la copie.
#[test]
fn un_voisin_lance_au_meme_moment_retient_la_copie() {
    let folder = folder("voisin");
    let begin = |name: &str| {
        let program = folder.join(format!("{name}.exe"));
        std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        assert!(alone(&program, "voisin", name).status().unwrap().success());
        program
    };
    let program = begin("herite");
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(50));
        assert!(hold_program(&program).unwrap().is_none());
    }
    close(&program);
    settle(&program);
    // Le même voisin, sans l'ouverture : la copie part, ou elle est libre, alors qu'il dure encore.
    let program = begin("seul");
    settle(&program);
    close(&program);
}

/// « Les reprendre d'abord » lance kyfTopo depuis la fenêtre du désinstallateur. La copie part dès que celle-ci se ferme, et non avec lui.
#[test]
fn ce_que_lance_la_fenetre_ne_retient_pas_la_copie() {
    let folder = folder("fenetre");
    let program = folder.join("copie.exe");
    std::fs::copy(std::env::current_exe().unwrap(), folder.join("autre.exe")).unwrap();
    assert!(vanishing(&program, "garde").wait().unwrap().success());
    // Retenue par kyfTopo, elle ne serait ni partie ni libre.
    settle(&program);
    assert!(here(&program).exists(), "kyfTopo ne s'est pas lancé");
    close(&program);
}

/// Ne fait rien, sauf relancé par un des essais qui suivent.
#[test]
fn le_programme_relance() {
    let Ok(role) = std::env::var(ROLE) else { return };
    if plays_alone(&role) {
        return;
    }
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
    if role == "temoins" {
        // Ils attendent la fin de notre entrée, que tient l'essai.
        witnesses(&crate::folders::windows().unwrap(), Stdio::inherit()).unwrap();
        std::process::abort();
    }
    if role != "attend" && role != "seul" {
        vanish_after_exit(&crate::folders::windows().unwrap()).unwrap();
    }
    // Jusqu'à ce que l'essai ferme le tuyau.
    let _ = io::stdin().read_line(&mut String::new());
    match &*role {
        "meurt" | "seul" => std::process::abort(),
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
    let mut held = None;
    assert!(comes(|| {
        held = hold_program(&program).unwrap();
        held.is_some()
    }));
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

/// Un antivirus le lit encore quand l'ouverture se ferme : il part quand cette lecture finit. Il n'a pas tourné : aucune image ne peut le
/// retenir, et la réponse est toujours la même.
#[test]
fn un_lecteur_ne_fait_que_retarder_l_effacement() {
    let folder = folder("lecteur");
    let program = folder.join("programme.exe");
    std::fs::write(&program, b"rien").unwrap();
    let reader = File::open(&program).unwrap();
    assert!(alone(&program, "ouvre", "").status().unwrap().success());
    drop(reader);
    assert!(comes(|| !program.exists()));
    // S'il a tourné, son image compte aussi.
    let mut running = vanishing(&program, "finit");
    let reader = File::open(&program).unwrap();
    drop(running.stdin.take());
    running.wait().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    drop(reader);
    settle(&program);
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
    // `net.exe` a le plus souvent fini avant lui.
    std::thread::sleep(Duration::from_secs(1));
    drop(other.stdin.take());
    other.wait().unwrap();
    settle(&program);
}

/// Vrai s'il est parti seul. Sinon, il est resté : entier, arrêté, et ouvert par personne. Le passage suivant l'efface, et il ne revient pas.
/// Tant que l'un de ceux qui peuvent encore l'effacer vit, Windows refuse l'ouverture demandée ici : libre, il l'est donc pour de bon.
///
/// Une minute au plus : `net.exe` a vécu jusqu'à 7,4 s sur un poste chargé (`docs/adr/0024-moteur-d-installation.md`), et un antivirus peut
/// lire le programme après lui. L'essai finit dès que c'est bon. Sinon, il dit ce que Windows a répondu en dernier.
#[track_caller]
fn settle(program: &Path) -> bool {
    let whole = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    let (mut last, mut has_stayed) = (None, false);
    let is_settled = || {
        // Rien n'est partagé, et l'on demande d'écrire : Windows refuse tant qu'il tourne, ou qu'un autre l'a ouvert.
        let alone = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(program);
        match alone {
            Ok(mut file) => {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).unwrap();
                assert!(bytes == whole, "{} est abîmé", program.display());
                drop(file);
                has_stayed = true;
                last = std::fs::remove_file(program).err();
                last.is_none() && !program.exists()
            }
            Err(error) => {
                let is_gone = error.kind() == io::ErrorKind::NotFound;
                last = Some(error);
                is_gone
            }
        }
    };
    let is_settled = comes_within(Duration::from_secs(60), is_settled);
    assert!(is_settled, "{} est encore tenu : {last:?}", program.display());
    !has_stayed
}

/// Arrêté net, il n'a pas pu se faire suivre. Il part si ses témoins durent plus que son image : rien ne l'assure, et chez GitHub la plupart
/// restent. Ce qui est sûr, pour chacun : il part, ou il reste entier et libre. Le dernier n'a aucun témoin.
#[test]
fn un_programme_arrete_net_part_ou_reste_libre() {
    let folder = folder("net");
    let roles = ["meurt", "meurt", "meurt", "meurt", "meurt", "seul"];
    let all = roles.iter().enumerate().map(|(rank, role)| {
        let program = folder.join(format!("{rank}.exe"));
        let running = vanishing(&program, role);
        (program, running)
    });
    let mut all: Vec<_> = all.collect();
    for (_, running) in &mut all {
        drop(running.stdin.take());
    }
    for (program, mut running) in all {
        assert!(!running.wait().unwrap().success());
        settle(&program);
    }
}

/// Lui mort, ses témoins tiennent toujours l'ouverture. Ici ils attendent l'essai, et non sa fin : la vitesse du poste n'y change rien.
#[test]
fn les_temoins_tiennent_l_ouverture_apres_lui() {
    let folder = folder("temoins");
    let program = folder.join("programme.exe");
    let mut running = vanishing(&program, "temoins");
    let pipe = running.stdin.take();
    assert!(!running.wait().unwrap().success());
    // Assez pour que Windows lâche son image : seuls les témoins le retiennent encore.
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(50));
        assert!(hold_program(&program).unwrap().is_none());
    }
    drop(pipe);
    settle(&program);
}

#[test]
fn l_installateur_tient_son_propre_fichier() {
    let folder = folder("tient");
    let program = folder.join("installateur.exe");
    assert!(copy(&program, "tient").status().unwrap().success());
}

/// Le désinstallateur : il s'efface en s'arrêtant. Un autre programme, un antivirus par exemple, peut tenir son image à cet instant, et il
/// reste alors, libre. Ce n'est pas la règle : en trois fois, il part au moins une fois.
#[test]
fn un_programme_s_efface_en_s_arretant() {
    let folder = folder("efface");
    let program = folder.join("finit.exe");
    let goes = (0..3).any(|_| {
        let mut running = vanishing(&program, "finit");
        std::thread::sleep(Duration::from_millis(300));
        // Il tourne toujours, et il est encore là.
        assert!(running.try_wait().unwrap().is_none() && program.exists());
        drop(running.stdin.take());
        running.wait().unwrap();
        settle(&program)
    });
    assert!(goes, "resté trois fois sur trois");
    // S'il ne se lance pas, il s'efface quand même.
    let program = folder.join("jamais.exe");
    std::fs::write(&program, b"rien").unwrap();
    assert!(alone(&program, "ouvre", "").status().unwrap().success());
    assert!(comes(|| !program.exists()));
}
