//! Le désinstallateur, sans fenêtre ni disque : où l'on en est, ce que chaque bouton demande, et ce que chaque réponse change.

use crate::recents::Schemas;
use kyf_install::{Farewell, Fate, Progress, Removed, Step, Stop};
use std::path::PathBuf;

/// La page montrée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// On regarde ce qu'il y a à retirer.
    Looking,
    /// Ce qui reste, ce qui part, et la case.
    Ask,
    /// La liste des schémas récents.
    List,
    /// Le moteur travaille.
    Working,
    /// kyfTopo est ouvert.
    Waiting,
    /// C'est fait.
    Done(Removed),
    /// Rien n'est retiré, ou pas tout, et voici pourquoi.
    Stopped(Stop),
    /// Windows n'a pas donné de fil au moteur : rien n'a commencé.
    Stuck,
    /// Il a été lancé en tant qu'administrateur.
    Raised,
}

/// Ce que fait un bouton.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// La case « Garder mes réglages… ».
    ToggleKeep,
    /// « Voir la liste ».
    List,
    /// « Retour ».
    Back,
    /// « Désinstaller », « Réessayer ».
    Remove,
    /// « Annuler », « Fermer ».
    Close,
    /// « Aller à kyfTopo », « Les reprendre d'abord ».
    Open,
    /// « Ouvrir mes schémas ».
    Folder,
    /// « Copier le détail ».
    CopyDetail,
}

/// Ce que la page demande au dehors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    /// Regarder ce qu'il y a à retirer.
    Survey,
    /// Retirer.
    Remove(Fate),
    /// Prévenir quand kyfTopo sera fermé. Vrai : aussi un kyfTopo lancé d'ailleurs, qui se sert des données à effacer.
    Watch(bool),
    /// Ne plus le guetter.
    Unwatch,
    /// Lancer kyfTopo. Ouvert, il vient devant.
    Run,
    /// Ouvrir le dossier de ce fichier.
    Show(PathBuf),
    /// Copier ce texte.
    Copy(String),
}

/// Ce qui répond.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// Ce qu'il y a à retirer, et les schémas récents.
    Surveyed(Result<Farewell, Stop>, Schemas),
    /// Le retrait avance.
    Moved(Progress),
    /// Il est fini.
    Removed(Result<Removed, Stop>),
    /// Le dossier est ouvert. Faux : il ne s'ouvre pas.
    Shown(bool),
    /// kyfTopo est lancé, et sa demande finie. Faux : il ne se lance pas.
    Ran(bool),
    /// kyfTopo est fermé.
    Closed,
    /// Windows n'a pas donné de fil au moteur : ce que l'on a demandé n'a pas commencé.
    Stuck,
}

const START: Progress = Progress {
    step: Step::Shortcuts,
    percent: 0,
    can_cancel: false,
};

/// Le désinstallateur.
#[derive(Debug)]
pub struct Leaving {
    /// La page montrée.
    pub page: Page,
    /// Les réglages, les versions et les brouillons restent. Toujours vrai au départ.
    pub keeps: bool,
    /// Ce qu'il y a à retirer.
    pub farewell: Option<Farewell>,
    /// Les schémas récents, lus avant que leur liste ne puisse partir.
    pub schemas: Schemas,
    /// Où en est le retrait.
    pub progress: Progress,
    /// Les brouillons ne sont plus ceux que l'on a montrés : la page le redit.
    pub has_changed: bool,
    /// Windows n'a pas lancé kyfTopo.
    pub cannot_run: bool,
    /// Windows n'a pas ouvert le dossier des schémas.
    pub cannot_show: bool,
    /// La fenêtre peut se fermer.
    pub is_over: bool,
    /// Un lancement, ou un dossier, est déjà demandé : un seul à la fois.
    runs: bool,
    shows: bool,
    leaves: bool,
    /// kyfTopo vient de se fermer : le retrait demandé reprend dès que tout est relu.
    resumes: bool,
    tasks: Vec<Task>,
}

impl Leaving {
    /// Commence.
    pub fn new(is_raised: bool) -> Self {
        let (page, tasks) = if is_raised {
            (Page::Raised, Vec::new())
        } else {
            (Page::Looking, vec![Task::Survey])
        };
        Self {
            page,
            keeps: true,
            farewell: None,
            schemas: Schemas::default(),
            progress: START,
            has_changed: false,
            cannot_run: false,
            cannot_show: false,
            is_over: false,
            runs: false,
            shows: false,
            leaves: false,
            resumes: false,
            tasks,
        }
    }

    /// Rien n'est possible, dès le début.
    pub fn stopped(stop: Stop) -> Self {
        let mut leaving = Self::new(true);
        leaving.page = Page::Stopped(stop);
        leaving
    }

    /// Ce qui reste à demander au dehors.
    pub fn take_tasks(&mut self) -> Vec<Task> {
        std::mem::take(&mut self.tasks)
    }

    /// Un bouton est pressé. Fermée, la fenêtre n'a plus rien à demander.
    pub fn press(&mut self, act: Act) {
        if self.is_over {
            return;
        }
        match act {
            Act::ToggleKeep if self.page == Page::Ask => self.keeps = !self.keeps,
            Act::List if self.page == Page::Ask => self.page = Page::List,
            Act::Back if self.page == Page::List => self.page = Page::Ask,
            Act::Remove => match &self.page {
                Page::Ask => self.remove(),
                // Un échec laisse le reste à faire : tout se relit d'abord.
                Page::Stopped(Stop::Failed(_) | Stop::Busy) | Page::Stuck => self.look(),
                _ => {}
            },
            Act::Close => self.leave(),
            Act::Open if matches!(self.page, Page::Ask | Page::Waiting) && !self.runs => {
                (self.runs, self.cannot_run) = (true, false);
                self.tasks.push(Task::Run);
            }
            Act::Folder if !self.shows => {
                if let Some(path) = self.schemas.paths.first().cloned() {
                    (self.shows, self.cannot_show) = (true, false);
                    self.tasks.push(Task::Show(path));
                }
            }
            Act::CopyDetail => {
                if let Page::Stopped(Stop::Failed(failure)) = &self.page {
                    let detail = format!("kyfTopo {}, retrait. {failure}", env!("CARGO_PKG_VERSION"));
                    self.tasks.push(Task::Copy(detail));
                }
            }
            _ => {}
        }
    }

    fn look(&mut self) {
        self.page = Page::Looking;
        self.tasks.push(Task::Survey);
    }

    fn remove(&mut self) {
        let Some(farewell) = &self.farewell else { return };
        self.has_changed = false;
        if farewell.is_open || (!self.keeps && farewell.data.is_used) {
            self.wait();
            return;
        }
        let fate = if self.keeps {
            Fate::Keep
        } else {
            Fate::Erase {
                drafts: farewell.data.drafts.clone(),
            }
        };
        self.page = Page::Working;
        self.progress = START;
        self.tasks.push(Task::Remove(fate));
    }

    fn wait(&mut self) {
        self.page = Page::Waiting;
        self.tasks.push(Task::Watch(!self.keeps));
    }

    /// Une réponse arrive. En retard sur la fermeture, elle ne lance plus rien : « Annuler » pendant la relecture ne retire rien.
    pub fn hear(&mut self, news: News) {
        if self.is_over {
            return;
        }
        match news {
            News::Surveyed(result, schemas) if self.page == Page::Looking => {
                self.schemas = schemas;
                let resumes = std::mem::take(&mut self.resumes);
                match result {
                    Ok(farewell) => {
                        // Ceux que l'on allait effacer ont été montrés un par un : d'autres se montrent aussi.
                        let is_same = self
                            .farewell
                            .as_ref()
                            .is_some_and(|before| self.keeps || before.data.drafts == farewell.data.drafts);
                        self.farewell = Some(farewell);
                        self.page = Page::Ask;
                        if resumes && is_same {
                            self.remove();
                        } else if resumes {
                            self.has_changed = true;
                        }
                    }
                    Err(stop) => self.page = Page::Stopped(stop),
                }
            }
            News::Surveyed(..) => {}
            News::Moved(progress) => self.progress = progress,
            News::Removed(result) => match result {
                Ok(removed) => {
                    self.page = Page::Done(removed);
                    self.is_over = self.leaves;
                }
                // Rien n'a changé.
                Err(Stop::Open | Stop::Drafts(_)) if self.leaves => self.is_over = true,
                Err(Stop::Open) => self.wait(),
                Err(Stop::Drafts(_)) => {
                    self.has_changed = true;
                    self.look();
                }
                Err(stop) => {
                    self.leaves = false;
                    self.page = Page::Stopped(stop);
                }
            },
            News::Closed if self.page == Page::Waiting => {
                self.resumes = true;
                self.look();
            }
            News::Closed => {}
            News::Ran(is_done) => (self.runs, self.cannot_run) = (false, !is_done),
            News::Shown(is_done) => (self.shows, self.cannot_show) = (false, !is_done),
            News::Stuck => {
                self.is_over = self.leaves;
                self.resumes = false;
                self.page = Page::Stuck;
            }
        }
    }

    /// La croix, Alt+F4 ou la fin de la séance. Un retrait commencé va au bout : la fenêtre se ferme ensuite.
    pub fn leave(&mut self) {
        match self.page {
            Page::Working => self.leaves = true,
            Page::Waiting => {
                self.tasks.push(Task::Unwatch);
                self.page = Page::Ask;
                self.is_over = true;
            }
            _ => self.is_over = true,
        }
    }

    /// Combien de brouillons attendent encore.
    pub fn drafts(&self) -> usize {
        self.farewell
            .as_ref()
            .map_or(0, |farewell| farewell.data.drafts.count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_install::{Drafts, Kept, PersonalData, Version};

    fn farewell() -> Farewell {
        Farewell {
            folder: PathBuf::from(r"C:\Essai\kyfTopo"),
            version: Some(Version(0, 1, 0)),
            data: PersonalData {
                size: 38 << 20,
                ..PersonalData::default()
            },
            is_open: false,
        }
    }

    fn found(farewell: Farewell) -> Leaving {
        let mut leaving = Leaving::new(false);
        assert_eq!(leaving.take_tasks(), [Task::Survey]);
        leaving.hear(News::Surveyed(Ok(farewell), Schemas::default()));
        leaving
    }

    #[test]
    fn les_donnees_restent_tant_que_l_on_ne_decoche_pas() {
        let mut leaving = found(farewell());
        assert_eq!((&leaving.page, leaving.keeps), (&Page::Ask, true));
        leaving.press(Act::Remove);
        assert_eq!(leaving.page, Page::Working);
        assert_eq!(leaving.take_tasks(), [Task::Remove(Fate::Keep)]);

        let mut leaving = found(farewell());
        leaving.press(Act::ToggleKeep);
        leaving.press(Act::ToggleKeep);
        assert!(leaving.keeps);
        leaving.press(Act::ToggleKeep);
        leaving.press(Act::Remove);
        let fate = Fate::Erase {
            drafts: Drafts::default(),
        };
        assert_eq!(leaving.take_tasks(), [Task::Remove(fate)]);
    }

    #[test]
    fn un_retrait_commence_va_au_bout() {
        let mut leaving = found(farewell());
        leaving.press(Act::Remove);
        leaving.take_tasks();
        leaving.leave();
        leaving.press(Act::Close);
        assert!(!leaving.is_over);
        assert_eq!(leaving.take_tasks(), []);
        leaving.hear(News::Removed(Ok(Removed { kept: vec![] })));
        assert!(leaving.is_over);
    }

    #[test]
    fn la_fin_montre_ce_qui_reste() {
        let mut leaving = found(farewell());
        leaving.press(Act::Remove);
        let progress = Progress {
            step: Step::Erase,
            percent: 40,
            can_cancel: false,
        };
        leaving.hear(News::Moved(progress));
        assert_eq!(leaving.progress, progress);
        let removed = Removed {
            kept: vec![Kept::Folder],
        };
        leaving.hear(News::Removed(Ok(removed.clone())));
        assert_eq!(leaving.page, Page::Done(removed));
        assert!(!leaving.is_over);
        leaving.leave();
        assert!(leaving.is_over);
    }

    #[test]
    fn ouvert_on_attend_et_cela_reprend_tout_seul() {
        let open = Farewell {
            is_open: true,
            ..farewell()
        };
        let mut leaving = found(open);
        assert_eq!(leaving.page, Page::Ask);
        leaving.press(Act::Remove);
        assert_eq!(leaving.page, Page::Waiting);
        assert_eq!(leaving.take_tasks(), [Task::Watch(false)]);
        leaving.press(Act::Open);
        assert_eq!(leaving.take_tasks(), [Task::Run]);
        leaving.hear(News::Closed);
        // Il a pu laisser ou reprendre un brouillon : on relit d'abord.
        assert_eq!(leaving.take_tasks(), [Task::Survey]);
        leaving.hear(News::Surveyed(Ok(farewell()), Schemas::default()));
        assert_eq!(leaving.page, Page::Working);
        assert_eq!(leaving.take_tasks(), [Task::Remove(Fate::Keep)]);
        leaving.hear(News::Removed(Err(Stop::Open)));
        assert_eq!(leaving.page, Page::Waiting);
        leaving.take_tasks();
        leaving.press(Act::Close);
        assert_eq!(leaving.take_tasks(), [Task::Unwatch]);
        assert!(leaving.is_over);
        leaving.hear(News::Closed);
        assert_eq!(leaving.take_tasks(), []);
    }

    /// Une autre fenêtre de kyfTopo, lancée d'ailleurs, ne gêne que si l'on efface ce dont elle se sert.
    #[test]
    fn des_donnees_utilisees_ne_s_effacent_pas() {
        let mut used = farewell();
        used.data.is_used = true;
        let mut leaving = found(used.clone());
        leaving.press(Act::Remove);
        assert_eq!(leaving.take_tasks(), [Task::Remove(Fate::Keep)]);
        let mut leaving = found(used);
        leaving.press(Act::ToggleKeep);
        leaving.press(Act::Remove);
        assert_eq!(leaving.take_tasks(), [Task::Watch(true)]);
    }

    #[test]
    fn des_brouillons_nouveaux_se_montrent_avant_de_partir() {
        let mut leaving = found(farewell());
        leaving.press(Act::ToggleKeep);
        leaving.press(Act::Remove);
        leaving.take_tasks();
        leaving.hear(News::Removed(Err(Stop::Drafts(2))));
        assert_eq!(leaving.take_tasks(), [Task::Survey]);
        assert_eq!(leaving.page, Page::Looking);
        leaving.hear(News::Surveyed(Ok(farewell()), Schemas::default()));
        // Rien ne part sans un nouveau clic.
        assert_eq!((&leaving.page, leaving.keeps), (&Page::Ask, false));
        assert!(leaving.has_changed);
        assert_eq!(leaving.take_tasks(), []);
    }

    /// Windows n'a pas de fil à donner : aucun autre programme n'installe, et rien n'a commencé.
    #[test]
    fn sans_fil_rien_ne_commence_et_l_on_reessaie() {
        let mut leaving = found(farewell());
        leaving.press(Act::Remove);
        leaving.take_tasks();
        leaving.hear(News::Stuck);
        assert_eq!(leaving.page, Page::Stuck);
        leaving.press(Act::Remove);
        assert_eq!(leaving.take_tasks(), [Task::Survey]);
        leaving.hear(News::Surveyed(Ok(farewell()), Schemas::default()));
        assert_eq!(leaving.take_tasks(), []);
        assert_eq!(leaving.page, Page::Ask);
    }

    #[test]
    fn rien_a_retirer_ou_en_administrateur_il_le_dit() {
        let mut leaving = Leaving::new(true);
        assert_eq!(leaving.take_tasks(), []);
        assert_eq!(leaving.page, Page::Raised);
        leaving.press(Act::Remove);
        assert_eq!(leaving.take_tasks(), []);
        let mut leaving = Leaving::new(false);
        leaving.take_tasks();
        leaving.hear(News::Surveyed(Err(Stop::NotInstalled), Schemas::default()));
        assert_eq!(leaving.page, Page::Stopped(Stop::NotInstalled));
        leaving.press(Act::Close);
        assert!(leaving.is_over);
    }

    #[test]
    fn la_liste_se_lit_et_mene_a_un_dossier() {
        let mut leaving = Leaving::new(false);
        leaving.take_tasks();
        let first = PathBuf::from(r"C:\Essai\Siège.kyftopo");
        let schemas = Schemas {
            paths: vec![first.clone()],
        };
        leaving.hear(News::Surveyed(Ok(farewell()), schemas));
        leaving.press(Act::List);
        assert_eq!(leaving.page, Page::List);
        leaving.press(Act::Back);
        assert_eq!(leaving.page, Page::Ask);
        leaving.press(Act::Folder);
        assert_eq!(leaving.take_tasks(), [Task::Show(first)]);
    }
}
