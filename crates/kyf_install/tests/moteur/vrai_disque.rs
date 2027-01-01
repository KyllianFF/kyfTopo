//! Le vrai disque et les vrais droits, avec un registre en mémoire et des raccourcis qui sont de simples fichiers. Tout est dans un dossier
//! d'essai : rien ne s'installe sur le poste.

use crate::windows::{Folder, junction};
use crate::{NEW, OLD};
use kyf_install::{
    Data, Engine, Fate, Flow, Installed, Item, Kept, Machine, Object, Order, Others, Package, Places,
    Refusal, Removed, Scope, Situation, Stop, SystemMachine,
};
use kyf_storage::{Disk, Fault, Fingerprint, Identity, SystemDisk};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const NOT_OURS: &[u8] = b"a quelqu'un";

struct Desk {
    folder: Folder,
    /// Le courant se coupe à la prochaine écriture dans le registre.
    is_cut: Cell<bool>,
    values: RefCell<BTreeMap<(String, String), Data>>,
}

impl Desk {
    fn new(name: &str) -> Self {
        let folder = Folder::new(name);
        for inside in [
            "local/Programs",
            "local/kyfTopo",
            "profil",
            "docs",
            "win",
            "menu",
            "bureau",
        ] {
            fs::create_dir_all(folder.0.join(inside)).unwrap();
        }
        Self {
            folder,
            is_cut: Cell::new(false),
            values: RefCell::default(),
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.folder.0.join(path).components().collect()
    }

    fn usual(&self) -> PathBuf {
        self.at("local/Programs/kyfTopo")
    }

    /// Un dossier choisi.
    fn order(&self, path: &str) -> Order {
        Order {
            folder: Some(self.at(path).to_string_lossy().into_owned()),
            ..Order::default()
        }
    }

    fn engine(&self) -> Engine<'_, SystemDisk, Self> {
        Engine::new(&SystemDisk, self)
    }

    fn install(&self, package: &Package<'_>) -> Result<Installed, Stop> {
        self.engine()
            .install(package, &Order::default(), &mut |_| Flow::Go)
    }

    fn remove(&self, fate: Fate) -> Result<Removed, Stop> {
        self.engine()
            .remove(&self.usual().to_string_lossy(), fate, &mut |_| {})
    }

    /// Ce que l'utilisateur accepte d'effacer : ce qu'on lui montre.
    fn seen(&self) -> Fate {
        let seen = self.engine().survey_removal(&self.usual().to_string_lossy());
        Fate::Erase {
            drafts: seen.unwrap().data.drafts,
        }
    }

    /// Le dossier d'une fenêtre, dans les copies de reprise, et une copie.
    fn draft(&self, number: u32) -> (PathBuf, PathBuf) {
        let folder = self.at("local/kyfTopo/reprise/0123456789abc");
        fs::create_dir_all(&folder).unwrap();
        let draft = folder.join(format!("schema-{number}.kyftopo"));
        fs::write(&draft, b"un travail").unwrap();
        (folder, draft)
    }
}

impl Machine for Desk {
    type Hold = fs::File;
    type Anchor = fs::File;
    type Turn = ();

    fn places(&self) -> Option<Places> {
        Some(Places {
            local_data: self.at("local"),
            profile: self.at("profil"),
            documents: Some(self.at("docs")),
            windows: self.at("win"),
            start_menu: self.at("menu"),
            desktop: self.at("bureau"),
        })
    }

    fn free_space(&self, _: &Path) -> Result<u64, Fault> {
        Ok(u64::MAX)
    }

    fn others(&self, folder: &Path) -> Result<Others, Fault> {
        SystemMachine.others(folder)
    }

    fn make_private_folder(&self, folder: &Path) -> Result<(), Fault> {
        SystemMachine.make_private_folder(folder)
    }

    fn keep_folder(&self, folder: &Path) -> Result<fs::File, Fault> {
        SystemMachine.keep_folder(folder)
    }

    fn unlock(&self, path: &Path, known: Identity) -> Result<(), Fault> {
        SystemMachine.unlock(path, known)
    }

    fn hold(&self, program: &Path) -> Result<Option<fs::File>, Fault> {
        SystemMachine.hold(program)
    }

    fn take_turn(&self) -> Result<Option<()>, Fault> {
        Ok(Some(()))
    }

    fn value(&self, scope: Scope, key: &str, name: &str) -> Result<Option<Data>, Fault> {
        let name = (key.to_owned(), name.to_owned());
        Ok(self
            .values
            .borrow()
            .get(&name)
            .filter(|_| scope == Scope::Me)
            .cloned())
    }

    fn set_value(&self, key: &str, name: &str, data: &Data) -> Result<(), Fault> {
        if self.is_cut.get() {
            std::panic::resume_unwind(Box::new(()));
        }
        let name = (key.to_owned(), name.to_owned());
        self.values.borrow_mut().insert(name, data.clone());
        Ok(())
    }

    fn remove_value(&self, key: &str, name: &str) -> Result<(), Fault> {
        self.values
            .borrow_mut()
            .remove(&(key.to_owned(), name.to_owned()));
        Ok(())
    }

    fn has_key(&self, key: &str) -> Result<bool, Fault> {
        Ok(self
            .values
            .borrow()
            .keys()
            .any(|(known, _)| known.starts_with(key)))
    }

    fn remove_empty_key(&self, key: &str) -> Result<bool, Fault> {
        Ok(!self.has_key(key)?)
    }

    fn shortcut_target(&self, shortcut: &Path) -> Option<PathBuf> {
        fs::read_to_string(shortcut).ok().map(PathBuf::from)
    }

    fn write_shortcut(&self, shortcut: &Path, program: &Path) -> Result<(), Fault> {
        Ok(fs::write(shortcut, program.to_str().unwrap())?)
    }

    fn announce(&self) {}
}

/// kyfTopo lancé d'ailleurs, d'une clé USB par exemple, n'est pas le programme que l'on retire. Son travail est pourtant là.
#[test]
fn une_fenetre_ouverte_garde_sa_copie_de_reprise() {
    let desk = Desk::new("vivante");
    desk.install(&OLD).unwrap();
    let (folder, draft) = desk.draft(1);
    let lock = SystemDisk.lock(&folder.join("lock"), true).unwrap().unwrap();
    assert_eq!(desk.remove(desk.seen()), Err(Stop::Open));
    assert!(draft.exists() && desk.usual().join("kyftopo.exe").exists());
    // Garder ses données n'attend personne.
    assert!(desk.remove(Fate::Keep).is_ok());
    assert!(draft.exists());
    desk.install(&OLD).unwrap();
    drop(lock);
    assert_eq!(desk.remove(desk.seen()).unwrap().kept, []);
    assert!(!desk.at("local/kyfTopo").exists());
}

/// Le même nombre de travaux, mais l'un d'eux n'a jamais été montré.
#[test]
fn un_travail_jamais_montre_ne_s_efface_pas() {
    for number in [2, 1] {
        let desk = Desk::new(&format!("autre-{number}"));
        desk.install(&OLD).unwrap();
        let (_, shown) = desk.draft(1);
        let seen = desk.seen();
        fs::remove_file(shown).unwrap();
        let (_, unseen) = desk.draft(number);
        assert_eq!(desk.remove(seen), Err(Stop::Drafts(1)));
        assert!(unseen.exists() && desk.usual().join("kyftopo.exe").exists());
    }
}

/// Pendant toute l'installation, et pendant le retour en arrière, le dossier ne peut pas devenir celui d'un autre.
#[test]
fn le_dossier_ne_se_remplace_pas_en_cours_de_route() {
    for package in [None, Some(&OLD)] {
        for cancel in [false, true] {
            let desk = Desk::new("remplace");
            if let Some(package) = package {
                desk.install(package).unwrap();
            }
            let victim = desk.at("victime");
            fs::create_dir(&victim).unwrap();
            let names = [
                "kyftopo.exe",
                "desinstaller.exe",
                "installation.txt",
                "AVIS-DE-LICENCE.txt",
            ];
            for name in names {
                fs::write(victim.join(name), NOT_OURS).unwrap();
            }
            let mut tries = 0;
            let done = desk.engine().install(&NEW, &Order::default(), &mut |progress| {
                // Il n'existe pas encore avant la deuxième étape.
                if progress.percent >= 5 {
                    tries += 1;
                    for folder in [desk.usual(), desk.at("local/Programs"), desk.at("local")] {
                        if fs::rename(&folder, desk.at("ote")).is_ok() {
                            junction(&folder, &victim);
                        }
                    }
                }
                if cancel && progress.percent == 70 {
                    Flow::Cancel
                } else {
                    Flow::Go
                }
            });
            assert!(tries > 3);
            for name in names {
                assert_eq!(fs::read(victim.join(name)).unwrap(), NOT_OURS, "{name}");
            }
            assert!(!desk.at("ote").exists());
            let program = fs::read(desk.usual().join("kyftopo.exe")).ok();
            if cancel {
                assert_eq!(done, Err(Stop::Cancelled));
                assert_eq!(program.as_deref(), package.map(|package| package.program));
                assert_eq!(desk.usual().exists(), package.is_some());
            } else {
                assert!(done.is_ok(), "{done:?}");
                assert_eq!(program.as_deref(), Some(NEW.program));
            }
        }
    }
}

/// Un fichier posé à l'un de nos noms pendant la copie reste à son auteur.
#[test]
fn un_fichier_pose_en_cours_de_route_reste() {
    for name in ["AVIS-DE-LICENCE.txt", "desinstaller.exe", "kyftopo.exe"] {
        for cancel in [false, true] {
            let desk = Desk::new("pose");
            let path = desk.usual().join(name);
            let done = desk.engine().install(&OLD, &Order::default(), &mut |progress| {
                if progress.percent == 25 {
                    fs::write(&path, NOT_OURS).unwrap();
                }
                if cancel && progress.percent == 60 {
                    Flow::Cancel
                } else {
                    Flow::Go
                }
            });
            assert!(done.is_err(), "{name} {done:?}");
            assert_eq!(fs::read(&path).unwrap(), NOT_OURS, "{name}");
            // Lui seul reste.
            assert_eq!(fs::read_dir(desk.usual()).unwrap().count(), 1, "{name}");
            assert!(desk.values.borrow().is_empty());
        }
    }
}

/// À une mise à jour aussi : ni l'ancien fichier que l'on vient de changer, ni celui qui a pris la place du nôtre.
#[test]
fn un_fichier_change_pendant_une_mise_a_jour_reste() {
    let desk = Desk::new("change");
    desk.install(&OLD).unwrap();
    let path = desk.usual().join("AVIS-DE-LICENCE.txt");
    let done = desk.engine().install(&NEW, &Order::default(), &mut |progress| {
        if progress.percent == 60 {
            fs::remove_file(&path).unwrap();
            fs::write(&path, NOT_OURS).unwrap();
        }
        Flow::Go
    });
    assert!(matches!(done, Err(Stop::Failed(_))), "{done:?}");
    assert_eq!(fs::read(&path).unwrap(), NOT_OURS);
    assert_eq!(fs::read(desk.usual().join("kyftopo.exe")).unwrap(), OLD.program);
}

/// Le désinstallateur se copie dans le dossier des programmes : s'il ne le peut pas, rien ne s'installe, même ailleurs.
#[test]
fn rien_ne_s_installe_qui_ne_se_retirerait_pas() {
    let desk = Desk::new("programmes");
    let (programs, real) = (desk.at("local/Programs"), desk.at("ailleurs"));
    fs::create_dir(&real).unwrap();
    fs::remove_dir(&programs).unwrap();
    junction(&programs, &real);
    // Derrière un lien, à nous seuls : il convient, et le retrait y marche.
    desk.install(&OLD).unwrap();
    assert!(real.join("kyfTopo").join("kyftopo.exe").exists());
    assert_eq!(desk.remove(Fate::Keep).unwrap().kept, []);
    crate::windows::open_to_others(&real);
    let order = desk.order("choisi/kyfTopo");
    for order in [Order::default(), order] {
        let done = desk.engine().install(&OLD, &order, &mut |_| Flow::Go);
        assert!(done == Err(Stop::Refused(Refusal::Programs)), "{done:?}");
    }
    assert!(!desk.at("choisi").exists() && !real.join("kyfTopo").exists());
}

/// Ce que l'on ne peut pas effacer derrière un lien se dit.
#[test]
fn des_donnees_derriere_un_lien_se_disent() {
    let desk = Desk::new("lien");
    desk.install(&OLD).unwrap();
    let (data, real) = (desk.at("local/kyfTopo"), desk.at("ailleurs"));
    desk.draft(1);
    fs::rename(&data, &real).unwrap();
    junction(&data, &real);
    assert_eq!(desk.remove(desk.seen()).unwrap().kept, [Kept::PersonalData]);
    assert!(real.join(r"reprise\0123456789abc\schema-1.kyftopo").exists());
}

/// Windows a refusé d'effacer la copie du désinstallateur : un autre tenait son image à sa mort. Elle reste jusqu'au passage suivant, qui
/// l'emporte, et elle seule. `sort.exe`, copié ici, tient son rôle : il attend la fin d'un tuyau.
#[test]
fn une_copie_restee_part_au_passage_suivant() {
    let desk = Desk::new("copie");
    let bytes = fs::read(SystemMachine.places().unwrap().windows.join(r"System32\sort.exe")).unwrap();
    let print = Fingerprint::of(&bytes).to_string();
    let programs = desk.at("local/Programs");
    let copy = programs.join(format!("kyfTopo-retrait-{}-a1b2c3.exe", &print[..16]));
    let other = programs.join("kyfTopo-retrait-0123456789abcdef-a1b2c3.exe");
    fs::write(&copy, &bytes).unwrap();
    fs::write(&other, &bytes).unwrap();
    let start = || {
        let mut command = std::process::Command::new(&copy);
        command.stdin(Stdio::piped()).stdout(Stdio::null());
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command.spawn().unwrap()
    };
    let open = kyf_windows::open_to_vanish(&copy).unwrap();
    let mut running = start();
    drop(open);
    let mut holder = start();
    drop(running.stdin.take());
    running.wait().unwrap();
    // Tant que l'image est tenue, elle reste, et rien n'échoue.
    desk.install(&OLD).unwrap();
    assert!(copy.exists());
    drop(holder.stdin.take());
    holder.wait().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    desk.install(&OLD).unwrap();
    assert!(!copy.exists());
    assert_eq!(fs::read(&other).unwrap(), bytes);
}

/// Un autre programme tient ce fichier : il se lit, mais ne se remplace pas et ne s'efface pas.
fn clutch(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    let share_read = 1;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(share_read)
        .open(path)
        .unwrap()
}

fn lock_up(path: &Path) {
    let mut rights = fs::metadata(path).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(path, rights).unwrap();
}

/// Ce que contient chaque fichier de ce dossier.
fn contents(folder: &Path) -> Vec<Vec<u8>> {
    let files = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    files
        .filter(|path| path.is_file())
        .map(|path| fs::read(path).unwrap())
        .collect()
}

/// Le courant coupé à la première écriture dans le registre : il ne reste que l'inventaire.
fn cut_after_the_inventory(desk: &Desk, package: &Package<'_>, order: &Order) {
    desk.is_cut.set(true);
    let run = || desk.engine().install(package, order, &mut |_| Flow::Go);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_err());
    desk.is_cut.set(false);
}

/// Le nouveau programme est là, une valeur du registre disparaît, et un antivirus retient le programme : tout ne peut pas être remis.
#[test]
fn un_retour_incomplet_se_finit() {
    for is_update in [false, true] {
        for repairs in [false, true] {
            let desk = Desk::new("incomplet");
            let folder = desk.at("choisi/kyfTopo");
            let order = desk.order("choisi/kyfTopo");
            if is_update {
                desk.engine().install(&OLD, &order, &mut |_| Flow::Go).unwrap();
            }
            let mut held = None;
            let done = desk.engine().install(&NEW, &order, &mut |progress| {
                if progress.percent == 75 {
                    held = Some(clutch(&folder.join("kyftopo.exe")));
                    desk.values
                        .borrow_mut()
                        .retain(|(_, name), _| name != "DisplayName");
                }
                Flow::Go
            });
            let Err(Stop::Failed(failure)) = done else {
                panic!("{done:?}")
            };
            assert!(!failure.is_restored);
            drop(held);
            if repairs {
                // Relancé sans rien choisir, il finit au même endroit.
                let done = desk.install(&NEW).unwrap();
                assert_eq!(done.program, folder.join("kyftopo.exe"));
                assert_eq!(fs::read(done.program).unwrap(), NEW.program);
                assert_eq!(fs::read_dir(&folder).unwrap().count(), 4);
            } else {
                let removed = desk
                    .engine()
                    .remove(&folder.to_string_lossy(), Fate::Keep, &mut |_| {});
                assert_eq!(removed.unwrap().kept, []);
                assert!(!folder.exists() && desk.values.borrow().is_empty());
            }
        }
    }
}

/// Il ne reste d'une installation coupée que son inventaire : rien n'est installé, et rien de ce qui est venu depuis n'est à nous.
#[test]
fn un_inventaire_seul_n_est_pas_une_installation() {
    let desk = Desk::new("reste");
    cut_after_the_inventory(&desk, &NEW, &Order::default());
    assert_eq!(
        desk.install(&OLD).unwrap().program,
        desk.usual().join("kyftopo.exe")
    );
    for others in [
        &["AVIS-DE-LICENCE.txt", "notes.txt"][..],
        &["AVIS-DE-LICENCE.txt"],
    ] {
        let desk = Desk::new("rempli");
        let order = desk.order("projets");
        cut_after_the_inventory(&desk, &OLD, &order);
        for name in others {
            fs::write(desk.at("projets").join(name), NOT_OURS).unwrap();
        }
        let done = desk.engine().install(&OLD, &order, &mut |_| Flow::Go).unwrap();
        assert_eq!(done.program, desk.at("projets/kyfTopo/kyftopo.exe"));
        for name in others {
            assert_eq!(
                fs::read(desk.at("projets").join(name)).unwrap(),
                NOT_OURS,
                "{name}"
            );
        }
    }
}

/// Quelqu'un a mis ses fichiers à nos noms avant la mise à jour : elle se fait, et ils sont encore là.
#[test]
fn une_mise_a_jour_garde_ce_qui_n_est_pas_a_nous() {
    for cancel in [false, true] {
        let desk = Desk::new("garde");
        desk.install(&OLD).unwrap();
        let names = ["kyftopo.exe", "desinstaller.exe", "AVIS-DE-LICENCE.txt"];
        for name in names {
            fs::write(desk.usual().join(name), name).unwrap();
        }
        let done = desk.engine().install(&NEW, &Order::default(), &mut |progress| {
            if cancel && progress.percent == 70 {
                Flow::Cancel
            } else {
                Flow::Go
            }
        });
        let left = contents(&desk.usual());
        for name in names {
            assert!(left.contains(&name.as_bytes().to_vec()), "{cancel} {name}");
        }
        if cancel {
            assert_eq!(done, Err(Stop::Cancelled));
            assert_eq!(left.len(), 4);
        } else {
            let kept =
                [Item::Uninstaller, Item::Notices, Item::Program].map(|item| Kept::Aside(Object::File(item)));
            assert_eq!(done.unwrap().kept, kept);
            assert_eq!(fs::read(desk.usual().join("kyftopo.exe")).unwrap(), NEW.program);
        }
    }
}

/// Mis de côté puis rendu, ou gardé : c'est toujours le même fichier. Windows y a noté qu'il vient d'Internet, et sa date ne change pas.
#[test]
fn un_fichier_mis_de_cote_garde_sa_marque() {
    const MARK: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";
    let mark = |path: &Path| fs::read_to_string(format!("{}:Zone.Identifier", path.display())).unwrap();
    for cancel in [false, true] {
        let desk = Desk::new("marque");
        desk.install(&OLD).unwrap();
        let path = desk.usual().join("desinstaller.exe");
        fs::write(&path, NOT_OURS).unwrap();
        fs::write(format!("{}:Zone.Identifier", path.display()), MARK).unwrap();
        lock_up(&path);
        let was = SystemDisk.identity(&path).unwrap();
        let date = fs::metadata(&path).unwrap().modified().unwrap();
        let done = desk.engine().install(&NEW, &Order::default(), &mut |progress| {
            if cancel && progress.percent == 70 {
                Flow::Cancel
            } else {
                Flow::Go
            }
        });
        assert_eq!(done.is_err(), cancel, "{done:?}");
        let files = fs::read_dir(desk.usual())
            .unwrap()
            .map(|entry| entry.unwrap().path());
        let kept: Vec<_> = files.filter(|file| fs::read(file).unwrap() == NOT_OURS).collect();
        let [kept] = &kept[..] else { panic!("{kept:?}") };
        assert_eq!(*kept == path, cancel);
        assert_eq!(
            (mark(kept), SystemDisk.identity(kept)),
            (MARK.to_owned(), Ok(was))
        );
        let found = fs::metadata(kept).unwrap();
        assert!(found.permissions().readonly() && found.modified().unwrap() == date);
        let mut rights = found.permissions();
        #[allow(
            clippy::permissions_set_readonly_false,
            reason = "sous Windows, c'est un attribut"
        )]
        rights.set_readonly(false);
        fs::set_permissions(kept, rights).unwrap();
    }
}

/// Sondé à l'audit : un fichier d'autrui mis de côté, dont la place est prise ou tenue quand on annule.
#[test]
fn un_fichier_mis_de_cote_reste_s_il_ne_peut_pas_revenir() {
    for is_held in [false, true] {
        let desk = Desk::new("revient");
        desk.install(&OLD).unwrap();
        let path = desk.usual().join("AVIS-DE-LICENCE.txt");
        fs::write(&path, NOT_OURS).unwrap();
        let mut held = None;
        // À 70, les avis neufs sont déjà à leur place.
        let done = desk.engine().install(&NEW, &Order::default(), &mut |progress| {
            if progress.percent != 70 {
                return Flow::Go;
            }
            assert_eq!(fs::read(&path).unwrap(), NEW.notices);
            if is_held {
                held = Some(clutch(&path));
            } else {
                fs::remove_file(&path).unwrap();
                fs::write(&path, b"nouveau venu").unwrap();
            }
            Flow::Cancel
        });
        let Err(Stop::Failed(failure)) = done else {
            panic!("{done:?}")
        };
        assert!(!failure.is_restored);
        assert_eq!(failure.aside, [Object::File(Item::Notices)]);
        assert!(contents(&desk.usual()).contains(&NOT_OURS.to_vec()));
        assert!(is_held || fs::read(&path).unwrap() == b"nouveau venu");
        // Relancé, tout se finit, et il est toujours là.
        drop(held);
        let done = desk.install(&NEW).unwrap();
        assert!(done.kept.contains(&Kept::Aside(Object::File(Item::Notices))));
        assert!(contents(&desk.usual()).contains(&NOT_OURS.to_vec()));
    }
}

/// Un raccourci mort que Windows ne laisse pas retirer se dit, même si l'on n'en voulait plus.
#[test]
fn un_raccourci_mort_et_tenu_se_dit() {
    let desk = Desk::new("mort");
    let mut order = desk.order("choisi/kyfTopo");
    order.choices.desktop = true;
    desk.engine().install(&OLD, &order, &mut |_| Flow::Go).unwrap();
    fs::remove_dir_all(desk.at("choisi")).unwrap();
    let held = clutch(&desk.at("bureau/kyfTopo.lnk"));
    let done = desk.install(&NEW).unwrap();
    assert_eq!((done.before, done.kept), (Situation::Gone, vec![Kept::Desktop]));
    drop(held);
    let program = fs::read_to_string(desk.at("menu/kyfTopo.lnk")).unwrap();
    assert_eq!(Path::new(&program), done.program);
}

/// Effacé par quelqu'un pendant l'installation, il n'est plus gardé : ni l'échec ni la réussite ne le disent.
#[test]
fn un_fichier_mis_de_cote_puis_efface_ne_se_dit_plus_garde() {
    for cancel in [false, true] {
        let desk = Desk::new("parti");
        desk.install(&OLD).unwrap();
        fs::write(desk.usual().join("AVIS-DE-LICENCE.txt"), NOT_OURS).unwrap();
        let done = desk.engine().install(&NEW, &Order::default(), &mut |progress| {
            if progress.percent != 70 {
                return Flow::Go;
            }
            let files = fs::read_dir(desk.usual())
                .unwrap()
                .map(|entry| entry.unwrap().path());
            let aside: Vec<_> = files.filter(|file| fs::read(file).unwrap() == NOT_OURS).collect();
            assert_eq!(aside.len(), 1);
            fs::remove_file(&aside[0]).unwrap();
            if cancel { Flow::Cancel } else { Flow::Go }
        });
        match done {
            Ok(done) => assert_eq!(done.kept, []),
            Err(Stop::Failed(failure)) => assert!(!failure.is_restored && failure.aside.is_empty()),
            Err(stop) => panic!("{stop:?}"),
        }
    }
}

/// L'inventaire remplacé par quelqu'un, avant le retrait ou pendant.
#[test]
fn le_retrait_laisse_l_inventaire_d_un_autre() {
    for at in [5, 45] {
        let desk = Desk::new("inventaire");
        desk.install(&OLD).unwrap();
        let path = desk.usual().join("installation.txt");
        let done = desk
            .engine()
            .remove(&desk.usual().to_string_lossy(), Fate::Keep, &mut |progress| {
                if progress.percent == at {
                    fs::remove_file(&path).unwrap();
                    fs::write(&path, NOT_OURS).unwrap();
                }
            });
        assert_eq!(done.unwrap().kept, [Kept::Folder]);
        assert_eq!(contents(&desk.usual()), [NOT_OURS]);
    }
}

/// Un inventaire abîmé, puis le retrait : on réinstalle au même endroit, et ce que le retrait n'a pas reconnu y est encore.
#[test]
fn apres_un_inventaire_abime_on_reinstalle_au_meme_endroit() {
    let desk = Desk::new("abime");
    desk.install(&OLD).unwrap();
    fs::write(desk.usual().join("installation.txt"), NOT_OURS).unwrap();
    assert_eq!(desk.install(&NEW), Err(Stop::Damaged));
    assert!(desk.remove(Fate::Keep).unwrap().kept.contains(&Kept::Folder));
    let done = desk.install(&NEW).unwrap();
    assert_eq!(done.program, desk.usual().join("kyftopo.exe"));
    let left = contents(&desk.usual());
    for bytes in [OLD.program, OLD.uninstaller, OLD.notices, NOT_OURS, NEW.program] {
        assert!(left.contains(&bytes.to_vec()));
    }
    // Ce qui est gardé à côté n'empêche ni de retirer, ni de recommencer.
    assert_eq!(desk.remove(Fate::Keep).unwrap().kept, [Kept::Folder]);
    assert!(desk.install(&NEW).is_ok());
}

/// Installé sur un disque débranché : pas de seconde installation sans le dire, et une sortie si le disque ne revient pas.
#[test]
fn un_disque_absent_se_dit() {
    let desk = Desk::new("absent");
    desk.install(&OLD).unwrap();
    fs::remove_dir_all(desk.usual()).unwrap();
    let letter = ('D'..='Z')
        .rev()
        .find(|one| !Path::new(&format!("{one}:\\")).exists());
    let away = format!(r"{}:\Outils\kyfTopo", letter.unwrap());
    for ((_, name), data) in desk.values.borrow_mut().iter_mut() {
        if name == "InstallLocation" {
            *data = Data::text(&away);
        }
    }
    fs::write(desk.at("menu/kyfTopo.lnk"), format!(r"{away}\kyftopo.exe")).unwrap();
    let before = desk.values.borrow().clone();
    assert_eq!(desk.install(&NEW), Err(Stop::Away));
    assert_eq!(desk.engine().location().as_deref(), Some(&*away));
    assert!(!desk.usual().exists() && *desk.values.borrow() == before);
    let removed = desk.engine().remove(&away, Fate::Keep, &mut |_| {}).unwrap();
    assert_eq!(removed.kept, [Kept::Folder]);
    assert!(desk.values.borrow().is_empty() && !desk.at("menu/kyfTopo.lnk").exists());
    assert!(desk.install(&NEW).is_ok());
}

/// Un verrou en lecture seule, ou un dossier à son nom, n'est celui d'aucune fenêtre. Tenu, il compte toujours.
#[test]
fn un_verrou_en_lecture_seule_ne_bloque_pas() {
    for kind in ["lecture", "tenu", "dossier"] {
        let desk = Desk::new("verrou");
        desk.install(&OLD).unwrap();
        let (folder, draft) = desk.draft(1);
        let path = folder.join("lock");
        let held = if kind == "dossier" {
            fs::create_dir(&path).unwrap();
            None
        } else {
            let held = SystemDisk.lock(&path, true).unwrap().unwrap();
            lock_up(&path);
            lock_up(&draft);
            (kind == "tenu").then_some(held)
        };
        let done = desk.remove(desk.seen());
        assert_eq!(draft.exists(), kind == "tenu", "{kind}");
        match kind {
            "tenu" => assert_eq!(done, Err(Stop::Open)),
            // Ce dossier-là n'est pas à nous.
            "dossier" => assert_eq!(done.unwrap().kept, [Kept::PersonalData]),
            _ => {
                assert_eq!(done.unwrap().kept, []);
                assert!(!desk.at("local/kyfTopo").exists());
            }
        }
        drop(held);
    }
}

/// Le retrait commencé va au bout, même si nos fichiers sont en lecture seule.
#[test]
fn le_retrait_finit_malgre_la_lecture_seule() {
    for name in ["AVIS-DE-LICENCE.txt", "desinstaller.exe", "installation.txt"] {
        let desk = Desk::new("lecture");
        desk.install(&OLD).unwrap();
        lock_up(&desk.usual().join(name));
        let done = desk.remove(Fate::Keep);
        assert_eq!(done.unwrap().kept, [], "{name}");
        assert!(!desk.usual().exists() && desk.values.borrow().is_empty());
    }
}
