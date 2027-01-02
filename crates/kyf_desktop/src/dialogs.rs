//! Les fenêtres de Windows : choisir des fichiers à ouvrir, dire où enregistrer, montrer un dossier.

use eframe::Frame;
use eframe::egui::Context;
use kyf_app::exporting::Format;
use std::path::{Path, PathBuf};

/// Ce qu'on demande de choisir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// Des fichiers à ouvrir.
    Files,
    /// Des dessins de draw.io ou de Visio à importer.
    Drawings,
    /// Un seul fichier, celui d'un schéma qui a perdu le sien : son dossier d'avant.
    One(Option<PathBuf>),
    /// Où enregistrer : le dossier d'avant, et le nom à proposer.
    Place(Option<PathBuf>, String),
    /// Où exporter, dans ce format : le dossier d'avant, et le nom à proposer.
    Export(Option<PathBuf>, String, Format),
    /// Un dossier, en partant de celui-ci.
    Folder(Option<PathBuf>),
}

/// Reçoit ce que l'utilisateur a choisi, depuis n'importe quel fil. Rien : il a renoncé.
pub type Answer = Box<dyn FnOnce(Vec<PathBuf>) + Send>;

/// Ce que Windows fait pour la fenêtre. Les essais ont le leur : aucun n'ouvre une vraie fenêtre.
pub trait Dialogs {
    /// Fait choisir. Rend la main tout de suite.
    fn choose(&mut self, wanted: Wanted, answer: Answer);
    /// Ouvre le dossier d'un fichier, où il est marqué. Le fichier n'est pas ouvert.
    fn reveal(&mut self, path: &Path);
    /// Met ce texte dans le presse-papiers. Faux s'il n'y est pas. Ailleurs que sous Windows, rien ne dirait qu'il n'y est pas.
    fn copy(&mut self, ctx: &Context, text: &str) -> bool {
        ctx.copy_text(text.to_owned());
        true
    }
    /// Le dossier où commencer quand rien n'en dit un autre. `None` : celui de toujours.
    fn set_usual(&mut self, _: Option<PathBuf>) {}
    /// La fenêtre qui attend la réponse, à chaque image.
    fn stand_over(&mut self, _: &Frame) {}
    /// Met la fenêtre devant les autres. Faux si Windows refuse.
    fn come_front(&mut self, _: &Frame) -> bool {
        false
    }
}

/// Pour un système dont on n'a pas les fenêtres, et pour les essais qui n'en parlent pas : on renonce toujours.
#[derive(Default)]
pub struct Without;

impl Dialogs for Without {
    fn choose(&mut self, _: Wanted, answer: Answer) {
        answer(Vec::new());
    }

    fn reveal(&mut self, _: &Path) {}
}

#[cfg(windows)]
pub use system::System;

#[cfg(windows)]
mod system {
    use super::{Answer, Context, Dialogs, Frame, Path, PathBuf, Wanted};
    use kyf_app::exporting::Format;
    use kyf_app::files::EXTENSION;
    use rfd::FileDialog;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    /// Le dossier proposé la première fois, dans « Documents », s'il existe.
    const FOLDER: &str = "Schémas";

    /// Les vraies fenêtres de Windows. Chacune vit sur son fil : la nôtre continue de se dessiner et d'enregistrer.
    #[derive(Default)]
    pub struct System {
        blank: FileDialog,
        is_owned: bool,
        /// Le dossier par défaut des réglages.
        usual: Option<PathBuf>,
    }

    impl Dialogs for System {
        fn choose(&mut self, wanted: Wanted, answer: Answer) {
            let (dialog, usual) = (self.blank.clone(), self.usual.clone());
            // Sans fil, la demande et sa réponse sont abandonnées ensemble : c'est comme renoncer.
            let _ = std::thread::Builder::new()
                .name("choisir".to_owned())
                .spawn(move || answer(ask(dialog, wanted, usual)));
        }

        fn set_usual(&mut self, folder: Option<PathBuf>) {
            self.usual = folder;
        }

        fn reveal(&mut self, path: &Path) {
            // Par son chemin entier : un « explorer.exe » posé à côté du programme ne doit pas prendre sa place.
            let Some(system) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
                return;
            };
            if !system.is_absolute() {
                return;
            }
            // Un nom de Windows ne contient jamais de guillemet : il ne peut pas sortir des siens.
            let name = path.as_os_str();
            if name.to_string_lossy().contains('"') {
                return;
            }
            let mut mark = std::ffi::OsString::from("/select,\"");
            mark.push(name);
            mark.push("\"");
            let _ = Command::new(system.join("explorer.exe")).raw_arg(mark).spawn();
        }

        fn copy(&mut self, _: &Context, text: &str) -> bool {
            // Un autre programme peut le tenir un instant : `arboard` réessaie, puis dit son échec.
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_text(text))
                .is_ok()
        }

        fn come_front(&mut self, frame: &Frame) -> bool {
            kyf_windows::come_front(frame)
        }

        fn stand_over(&mut self, frame: &Frame) {
            if !std::mem::replace(&mut self.is_owned, true) {
                self.blank = FileDialog::new().set_parent(frame);
            }
        }
    }

    /// Les dessins des autres programmes. Un fichier Visio à macros ou trop ancien ne se lit pas, mais il se choisit : l'import dit quoi en
    /// faire.
    const DRAWINGS: [&str; 6] = ["json", "drawio", "xml", "vsdx", "vsdm", "vsd"];

    /// Ouvre la fenêtre, et attend. Le disque se regarde ici, jamais sur le fil de la fenêtre.
    fn ask(dialog: FileDialog, wanted: Wanted, usual: Option<PathBuf>) -> Vec<PathBuf> {
        let dialog = match wanted {
            // Un schéma de kyfRev, de draw.io ou de Visio mène au compte rendu de son import.
            Wanted::Files => dialog.add_filter(
                "Schémas kyfTopo, kyfRev, draw.io et Visio",
                &[&[EXTENSION], &DRAWINGS[..]].concat(),
            ),
            Wanted::Drawings => dialog.add_filter("Schémas kyfRev, draw.io et Visio", &DRAWINGS),
            Wanted::One(_) | Wanted::Place(..) => dialog.add_filter("Schémas kyfTopo", &[EXTENSION]),
            Wanted::Export(_, _, format) => {
                let name = match format {
                    Format::Kyftopo => "Schéma kyfTopo",
                    Format::KyfRev => "Schéma kyfRev",
                    Format::DrawIo => "Dessin draw.io",
                    Format::Visio => "Dessin Visio",
                    Format::Svg => "Image SVG",
                    Format::Png => "Image PNG",
                    Format::Pdf => "PDF",
                    Format::Csv => "Tableau",
                };
                dialog.add_filter(name, &[format.extension()])
            }
            Wanted::Folder(_) => dialog,
        };
        let start = |dialog: FileDialog, folder: Option<PathBuf>| {
            let old = kyf_windows::documents().map(|documents| documents.join(FOLDER));
            match first([folder, usual, old]) {
                Some(folder) => dialog.set_directory(folder),
                None => dialog,
            }
        };
        match wanted {
            Wanted::Files | Wanted::Drawings => start(dialog, None).pick_files().unwrap_or_default(),
            Wanted::One(folder) => start(dialog, folder).pick_file().into_iter().collect(),
            Wanted::Folder(folder) => start(dialog, folder).pick_folder().into_iter().collect(),
            Wanted::Place(folder, name) | Wanted::Export(folder, name, _) => {
                let dialog = start(dialog, folder).set_file_name(name);
                dialog.save_file().into_iter().collect()
            }
        }
    }

    /// Le premier de ces dossiers qui est encore là : une clé retirée ou un partage éteint laisse la place au suivant.
    fn first(folders: [Option<PathBuf>; 3]) -> Option<PathBuf> {
        folders.into_iter().flatten().find(|folder| folder.is_dir())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn un_dossier_absent_laisse_la_place_au_suivant() {
            let here = std::env::temp_dir();
            let gone = here.join("kyftopo-dossier-qui-n-existe-pas");
            let all = [Some(gone.clone()), None, Some(here.clone())];
            assert_eq!(first(all), Some(here.clone()));
            assert_eq!(first([Some(here.clone()), Some(gone.clone()), None]), Some(here));
            assert_eq!(first([Some(gone), None, None]), None);
        }

        #[test]
        fn un_fichier_visio_qui_ne_se_lit_pas_se_choisit() {
            for end in ["json", "drawio", "xml", "vsdx", "vsdm", "vsd"] {
                assert!(DRAWINGS.contains(&end), "{end}");
            }
        }

        #[test]
        fn sans_fenetre_rien_ne_passe_devant() {
            assert!(!System::default().come_front(&Frame::_new_kittest()));
        }
    }
}
