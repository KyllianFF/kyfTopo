//! Le vrai disque et les vrais droits, avec un registre en mémoire et des raccourcis qui sont de simples fichiers. Tout est dans un dossier
//! d'essai : rien ne s'installe sur le poste.

use crate::windows::{Folder, junction};
use crate::{NEW, OLD};
use kyf_install::{
    Data, Engine, Fate, Flow, Installed, Kept, Machine, Order, Others, Package, Places, Refusal, Removed,
    Scope, Stop, SystemMachine,
};
use kyf_storage::{Disk, Fault, SystemDisk};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const NOT_OURS: &[u8] = b"a quelqu'un";

struct Desk {
    folder: Folder,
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
            values: RefCell::default(),
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.folder.0.join(path).components().collect()
    }

    fn usual(&self) -> PathBuf {
        self.at("local/Programs/kyfTopo")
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
    let order = Order {
        folder: Some(desk.at("choisi/kyfTopo").to_string_lossy().into_owned()),
        ..Order::default()
    };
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
