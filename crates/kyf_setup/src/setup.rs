//! L'installateur, sans fenêtre ni disque : où l'on en est, ce que chaque bouton demande, et ce que chaque réponse change.

use kyf_install::{
    Failure, Installed, Item, Order, Progress, Refusal, Removed, Situation, Step, Stop, Survey, Version,
};
use std::path::{Path, PathBuf};

/// La page montrée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// On regarde ce qu'il y a déjà.
    Looking,
    /// Une première installation.
    Home,
    /// Le dossier, les raccourcis et les fichiers.
    Custom,
    /// Une version plus ancienne est là.
    Update(Version),
    /// La même est là.
    Repair,
    /// Une installation ou un retrait s'est arrêté au milieu.
    Interrupted,
    /// Le moteur travaille.
    Working,
    /// kyfTopo est ouvert.
    Waiting,
    /// Le moteur retire l'installation d'avant. Cela va au bout.
    Removing,
    /// Elle n'est pas retirée, ou pas entièrement, et voici pourquoi.
    NotRemoved(Stop),
    /// C'est fait.
    Done(Installed),
    /// Rien n'est installé, et voici pourquoi.
    Stopped(Stop),
    /// Windows n'a pas donné de fil au moteur : rien n'a commencé.
    Stuck,
    /// L'installateur est abîmé, ou un autre programme y écrit.
    Broken,
    /// Il a été compilé sans kyfTopo.
    Empty,
    /// Il a été lancé en tant qu'administrateur.
    Raised,
    /// Le texte de la licence.
    Licence,
}

/// Une case à cocher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Le raccourci du menu Démarrer.
    StartMenu,
    /// Celui du Bureau.
    Desktop,
    /// Ouvrir les `.kyftopo`.
    OwnFiles,
    /// Se proposer pour les `.drawio` et les `.vsdx`.
    OtherFiles,
}

/// Ce que fait un bouton.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// « Personnaliser… ».
    Customize,
    /// « Retour ».
    Back,
    /// « Installer », « Mettre à jour », « Réparer », « Réessayer ».
    Install,
    /// « Changer… ».
    ChooseFolder,
    /// Une case.
    Toggle(Choice),
    /// « Annuler ».
    Cancel,
    /// « Fermer ».
    Close,
    /// « Ouvrir kyfTopo », « Aller à kyfTopo ».
    Open,
    /// « Copier le détail ».
    CopyDetail,
    /// « Lire la licence ».
    Licence,
    /// « Retirer cette installation ».
    Forget,
}

/// Ce que la page demande au dehors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    /// Regarder ce qu'il y a déjà.
    Survey(Order),
    /// Installer.
    Install(Order),
    /// Arrêter l'installation en cours.
    Cancel,
    /// Prévenir quand ce kyfTopo sera fermé.
    Watch(PathBuf),
    /// Ne plus le guetter.
    Unwatch,
    /// Faire choisir un dossier.
    ChooseFolder,
    /// Lancer ce programme. Ouvert, il vient devant.
    Run(PathBuf),
    /// Retirer l'installation de ce dossier, qui ne se lit plus.
    Forget(String),
    /// Copier ce texte.
    Copy(String),
}

/// Ce qui répond.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// Ce qu'il y a déjà, et le dossier que Windows note, s'il en note un.
    Surveyed(Result<Survey, Stop>, Option<String>),
    /// L'installation avance.
    Moved(Progress),
    /// Elle est finie.
    Installed(Result<Installed, Stop>),
    /// kyfTopo est lancé, et sa demande finie. Faux : il ne se lance pas.
    Ran(bool),
    /// kyfTopo est fermé.
    Closed,
    /// Un dossier est choisi, ou non.
    Chosen(Option<String>),
    /// Le retrait d'une installation illisible est fini.
    Forgotten(Result<Removed, Stop>),
    /// Le contenu de l'installateur ne s'ouvre pas.
    Broken,
    /// Windows n'a pas donné de fil au moteur : ce que l'on a demandé n'a pas commencé.
    Stuck,
}

/// Comment l'installateur a été lancé.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Start {
    /// Il contient kyfTopo.
    pub is_full: bool,
    /// En tant qu'administrateur.
    pub is_raised: bool,
}

const START: Progress = Progress {
    step: Step::Room,
    percent: 0,
    can_cancel: true,
};

/// L'installateur.
#[derive(Debug)]
pub struct Setup {
    /// La version qu'il contient.
    pub version: Version,
    /// La page montrée.
    pub page: Page,
    /// Ce que l'on demande.
    pub order: Order,
    /// Ce qu'il y a déjà. Vide : on n'a pas pu le savoir, et rien ne s'affirme.
    pub survey: Option<Survey>,
    /// L'installation d'avant vient d'être retirée d'ici, et voici ce qui en reste.
    pub removed: Option<Removed>,
    /// Le dossier que Windows note.
    pub location: Option<String>,
    /// Où en est l'installation.
    pub progress: Progress,
    /// Pourquoi le dossier choisi ne convient pas.
    pub refusal: Option<Refusal>,
    /// « Annuler », ou la croix, est demandé.
    pub is_cancelling: bool,
    /// Windows n'a pas lancé kyfTopo.
    pub cannot_run: bool,
    /// La fenêtre peut se fermer.
    pub is_over: bool,
    /// La page d'où un lancement est demandé : un seul à la fois.
    runs: Option<Page>,
    /// Elle se fermera dès que le moteur aura fini.
    leaves: bool,
    /// D'où l'on est venu lire la licence.
    before: Option<Page>,
    tasks: Vec<Task>,
}

impl Setup {
    /// Commence. Rien ne se regarde si rien ne peut s'installer.
    pub fn new(version: Version, start: Start) -> Self {
        let page = match start {
            Start { is_raised: true, .. } => Page::Raised,
            Start { is_full: false, .. } => Page::Empty,
            _ => Page::Looking,
        };
        let tasks = match page {
            Page::Looking => vec![Task::Survey(Order::default())],
            _ => Vec::new(),
        };
        Self {
            version,
            page,
            order: Order::default(),
            survey: None,
            removed: None,
            location: None,
            progress: START,
            refusal: None,
            is_cancelling: false,
            cannot_run: false,
            is_over: false,
            runs: None,
            leaves: false,
            before: None,
            tasks,
        }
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
            Act::Customize if self.page == Page::Home => self.page = Page::Custom,
            Act::Back if self.page == Page::Custom => self.page = Page::Home,
            Act::Back => {
                if let Some(before) = self.before.take() {
                    self.page = before;
                }
            }
            Act::Install if self.can_install() => self.install(),
            Act::ChooseFolder if self.can_move() => {
                self.page = Page::Custom;
                self.tasks.push(Task::ChooseFolder);
            }
            Act::Toggle(choice) if self.page == Page::Custom => {
                let choices = &mut self.order.choices;
                let own = match choice {
                    Choice::StartMenu => &mut choices.start_menu,
                    Choice::Desktop => &mut choices.desktop,
                    Choice::OwnFiles => &mut choices.own_files,
                    Choice::OtherFiles => &mut choices.other_files,
                };
                *own = !*own;
            }
            Act::Cancel if self.page == Page::Working => self.cancel(),
            // Rien ne l'arrête : aucun bouton ne le ferme non plus.
            Act::Cancel | Act::Close if self.page == Page::Removing => {}
            Act::Cancel | Act::Close => self.leave(),
            Act::Open => self.open(),
            Act::CopyDetail => {
                let (what, failure) = match &self.page {
                    Page::Stopped(Stop::Failed(failure)) => ("installation", failure),
                    Page::NotRemoved(Stop::Failed(failure)) => ("retrait", failure),
                    _ => return,
                };
                let detail = format!("kyfTopo {}, {what}. {failure}", self.version);
                self.tasks.push(Task::Copy(detail));
            }
            Act::Licence if self.page == Page::Home => {
                self.before = Some(std::mem::replace(&mut self.page, Page::Licence));
            }
            Act::Forget if self.can_forget() => {
                if let Some(location) = self.location.clone() {
                    self.page = Page::Removing;
                    self.leaves = false;
                    self.tasks.push(Task::Forget(location));
                }
            }
            _ => {}
        }
    }

    /// Vrai si cette page mène à une installation.
    fn can_install(&self) -> bool {
        match &self.page {
            Page::Custom => self.refusal.is_none(),
            Page::Home | Page::Update(_) | Page::Repair | Page::Interrupted | Page::Stuck => true,
            Page::Stopped(stop) => matches!(
                stop,
                Stop::Busy | Stop::NoRoom { .. } | Stop::Cancelled | Stop::Failed(_)
            ),
            _ => false,
        }
    }

    /// Vrai si le dossier peut encore se choisir. Une mise à jour garde le sien.
    pub fn can_move(&self) -> bool {
        let is_new = self.survey.as_ref().is_none_or(|survey| is_new(survey.situation));
        is_new && matches!(self.page, Page::Custom | Page::Stopped(Stop::NoRoom { .. }))
    }

    fn can_forget(&self) -> bool {
        match &self.page {
            Page::Stopped(stop) => matches!(stop, Stop::Damaged | Stop::Away | Stop::Unfit(_)),
            Page::NotRemoved(stop) => matches!(stop, Stop::Open | Stop::Busy | Stop::Failed(_)),
            _ => false,
        }
    }

    fn look(&mut self) {
        self.page = Page::Looking;
        self.tasks.push(Task::Survey(self.order.clone()));
    }

    fn install(&mut self) {
        self.cannot_run = false;
        match &self.survey {
            // Rien ne s'installe sans avoir vu, et montré, ce qu'il y a déjà.
            None => self.look(),
            Some(_) if self.page == Page::Stuck => self.look(),
            Some(survey) if survey.is_open => self.wait(),
            _ => {
                self.page = Page::Working;
                self.progress = START;
                (self.is_cancelling, self.leaves) = (false, false);
                self.tasks.push(Task::Install(self.order.clone()));
            }
        }
    }

    fn wait(&mut self) {
        match &mut self.survey {
            Some(survey) => {
                survey.is_open = true;
                self.page = Page::Waiting;
                self.tasks.push(Task::Watch(survey.folder.clone()));
            }
            None => self.page = Page::Stopped(Stop::Open),
        }
    }

    fn cancel(&mut self) {
        if self.progress.can_cancel && !self.is_cancelling {
            self.is_cancelling = true;
            self.tasks.push(Task::Cancel);
        }
    }

    fn open(&mut self) {
        let program = match (&self.page, &self.survey, &self.location) {
            (Page::Done(installed), ..) => installed.program.clone(),
            (Page::Waiting | Page::Repair, Some(survey), _) => survey.folder.join(Item::Program.name()),
            (Page::Stopped(Stop::Newer(_)), _, Some(folder)) => Path::new(folder).join(Item::Program.name()),
            _ => return,
        };
        if self.runs.is_some() {
            return;
        }
        (self.runs, self.cannot_run) = (Some(self.page.clone()), false);
        self.tasks.push(Task::Run(program));
    }

    /// Une réponse arrive. En retard sur la fermeture, elle ne lance plus rien.
    pub fn hear(&mut self, news: News) {
        if self.is_over {
            return;
        }
        match news {
            News::Surveyed(result, location) => {
                if matches!(self.page, Page::Looking | Page::Home | Page::Custom) {
                    self.location = location;
                    self.surveyed(result);
                }
            }
            News::Moved(progress) => self.progress = progress,
            News::Installed(result) => {
                let leaves = std::mem::take(&mut self.leaves);
                let was_cancelling = std::mem::take(&mut self.is_cancelling);
                match result {
                    Ok(installed) => {
                        self.page = Page::Done(installed);
                        // Annulée trop tard : kyfTopo est là quand même, et cela se dit.
                        self.is_over = leaves && !was_cancelling;
                    }
                    Err(Stop::Cancelled | Stop::Open) if leaves => self.is_over = true,
                    Err(stop) => self.stopped(stop),
                }
            }
            News::Closed if self.page == Page::Waiting => {
                if let Some(survey) = &mut self.survey {
                    survey.is_open = false;
                }
                self.install();
            }
            News::Closed => {}
            News::Ran(is_done) => {
                // Partie ailleurs entre-temps, la fenêtre garde sa nouvelle page.
                if self.runs.take().as_ref() == Some(&self.page) {
                    self.cannot_run = !is_done;
                    self.is_over = is_done && self.page != Page::Waiting;
                }
            }
            News::Chosen(folder) => {
                if let (Some(folder), Page::Custom) = (folder, &self.page) {
                    self.order.folder = Some(folder);
                    self.refusal = None;
                    self.tasks.push(Task::Survey(self.order.clone()));
                }
            }
            News::Forgotten(_) if self.page != Page::Removing => {}
            News::Forgotten(result) => {
                let leaves = std::mem::take(&mut self.leaves);
                match result {
                    Ok(_) | Err(Stop::Open | Stop::Busy) if leaves => self.is_over = true,
                    Ok(removed) => {
                        self.removed = Some(removed);
                        self.look();
                    }
                    // Quelqu'un l'a retirée entre-temps.
                    Err(Stop::NotInstalled) => self.look(),
                    Err(stop) => self.page = Page::NotRemoved(stop),
                }
            }
            News::Broken => self.page = Page::Broken,
            News::Stuck => {
                self.is_over = std::mem::take(&mut self.leaves);
                self.is_cancelling = false;
                self.page = Page::Stuck;
            }
        }
    }

    fn surveyed(&mut self, result: Result<Survey, Stop>) {
        match result {
            Ok(survey) => {
                let situation = survey.situation;
                (self.survey, self.refusal) = (Some(survey), None);
                self.page = match situation {
                    Situation::Fresh | Situation::Gone if self.page == Page::Custom => Page::Custom,
                    Situation::Fresh | Situation::Gone => Page::Home,
                    Situation::Update(version) => Page::Update(version),
                    Situation::Same => Page::Repair,
                    Situation::Interrupted => Page::Interrupted,
                };
            }
            Err(stop) => self.stopped(stop),
        }
    }

    fn stopped(&mut self, stop: Stop) {
        if let (
            Stop::Failed(Failure {
                is_restored: false, ..
            }),
            Some(survey),
        ) = (&stop, &mut self.survey)
        {
            // Ce que l'on avait vu ne vaut plus.
            (survey.situation, survey.has_program) = (Situation::Interrupted, false);
        }
        match stop {
            // Un autre dossier n'y changerait rien.
            Stop::Refused(Refusal::Programs | Refusal::Lost) => self.page = Page::Stopped(stop),
            Stop::Refused(refusal) => {
                self.refusal = Some(refusal);
                self.page = Page::Custom;
            }
            Stop::Open => self.wait(),
            stop => self.page = Page::Stopped(stop),
        }
    }

    /// La croix, Alt+F4 ou la fin de la séance. Une installation commencée s'annule d'abord : la fenêtre attend qu'elle ait tout remis.
    pub fn leave(&mut self) {
        match self.page {
            Page::Working => {
                self.leaves = true;
                self.cancel();
            }
            Page::Removing => self.leaves = true,
            Page::Waiting => {
                self.tasks.push(Task::Unwatch);
                self.page = Page::Stopped(Stop::Cancelled);
                self.is_over = true;
            }
            _ => self.is_over = true,
        }
    }

    /// La version installée, s'il y en a une qui marche : son programme a été vu, entier.
    pub fn installed(&self) -> Option<Version> {
        match &self.page {
            Page::Done(_) => Some(self.version),
            Page::Stopped(Stop::Newer(version)) => Some(*version),
            Page::Stopped(Stop::ForEveryone(version)) => *version,
            _ => {
                let survey = self.survey.as_ref().filter(|survey| survey.has_program)?;
                match survey.situation {
                    Situation::Update(version) => Some(version),
                    Situation::Same => Some(self.version),
                    // À moitié faite : on ne promet rien.
                    _ => None,
                }
            }
        }
    }
}

/// Vrai si rien n'est en place.
fn is_new(situation: Situation) -> bool {
    matches!(situation, Situation::Fresh | Situation::Gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_install::{Choices, Kept, Object};
    use kyf_storage::{Cause, Fault, Step as At};

    const THIS: Version = Version(0, 2, 0);
    const OLD: Version = Version(0, 1, 0);

    fn survey(situation: Situation) -> Survey {
        Survey {
            situation,
            folder: PathBuf::from(r"C:\Essai\kyfTopo"),
            choices: Choices::default(),
            needed: 30 << 20,
            free: 90 << 30,
            is_open: false,
            has_program: true,
        }
    }

    fn start() -> Setup {
        Setup::new(
            THIS,
            Start {
                is_full: true,
                is_raised: false,
            },
        )
    }

    /// Après la première réponse du moteur.
    fn found(survey: Survey) -> Setup {
        let mut setup = start();
        setup.take_tasks();
        setup.hear(News::Surveyed(Ok(survey), None));
        setup
    }

    fn working() -> Setup {
        let mut setup = found(survey(Situation::Fresh));
        setup.press(Act::Install);
        setup.take_tasks();
        setup
    }

    fn done() -> Installed {
        Installed {
            program: PathBuf::from(r"C:\Essai\kyfTopo\kyftopo.exe"),
            before: Situation::Fresh,
            kept: vec![Kept::Desktop],
            is_in_start_menu: true,
        }
    }

    fn failure(is_restored: bool) -> Stop {
        Stop::Failed(Failure {
            step: Step::Files,
            object: Object::File(Item::Program),
            error: Fault::new(Cause::Refused).at(At::Replace),
            is_restored,
            aside: Vec::new(),
        })
    }

    #[test]
    fn il_regarde_d_abord_ce_qu_il_y_a() {
        let mut setup = start();
        assert_eq!(setup.take_tasks(), [Task::Survey(Order::default())]);
        for (situation, page) in [
            (Situation::Fresh, Page::Home),
            (Situation::Gone, Page::Home),
            (Situation::Update(OLD), Page::Update(OLD)),
            (Situation::Same, Page::Repair),
            (Situation::Interrupted, Page::Interrupted),
        ] {
            assert_eq!(found(survey(situation)).page, page);
        }
    }

    #[test]
    fn sans_paquet_ou_en_administrateur_il_ne_regarde_rien() {
        for (is_full, is_raised, page) in [
            (false, false, Page::Empty),
            (true, true, Page::Raised),
            (false, true, Page::Raised),
        ] {
            let mut setup = Setup::new(THIS, Start { is_full, is_raised });
            assert_eq!(setup.page, page);
            setup.press(Act::Install);
            assert_eq!(setup.take_tasks(), []);
            setup.press(Act::Close);
            assert!(setup.is_over);
        }
    }

    #[test]
    fn un_clic_installe() {
        let mut setup = found(survey(Situation::Fresh));
        setup.press(Act::Install);
        assert_eq!(setup.page, Page::Working);
        assert_eq!(setup.take_tasks(), [Task::Install(Order::default())]);
        let progress = Progress {
            step: Step::Files,
            percent: 62,
            can_cancel: true,
        };
        setup.hear(News::Moved(progress));
        assert_eq!(setup.progress, progress);
        setup.hear(News::Installed(Ok(done())));
        assert_eq!(setup.page, Page::Done(done()));
        assert_eq!(setup.installed(), Some(THIS));
        setup.press(Act::Open);
        assert_eq!(setup.take_tasks(), [Task::Run(done().program)]);
        setup.hear(News::Ran(true));
        assert!(setup.is_over);
    }

    #[test]
    fn les_choix_partent_avec_la_demande() {
        let mut setup = found(survey(Situation::Fresh));
        setup.press(Act::Customize);
        assert_eq!(setup.page, Page::Custom);
        setup.press(Act::Toggle(Choice::Desktop));
        setup.press(Act::Toggle(Choice::OtherFiles));
        setup.press(Act::Back);
        assert_eq!(setup.page, Page::Home);
        setup.press(Act::Install);
        let choices = Choices {
            desktop: true,
            other_files: false,
            ..Choices::default()
        };
        assert_eq!(
            setup.take_tasks(),
            [Task::Install(Order {
                choices,
                ..Order::default()
            })]
        );
    }

    #[test]
    fn un_dossier_choisi_se_verifie_tout_de_suite() {
        let mut setup = found(survey(Situation::Fresh));
        setup.press(Act::Customize);
        setup.press(Act::ChooseFolder);
        assert_eq!(setup.take_tasks(), [Task::ChooseFolder]);
        setup.hear(News::Chosen(None));
        assert_eq!(setup.take_tasks(), []);
        setup.hear(News::Chosen(Some(r"D:\Outils".to_owned())));
        let order = Order {
            folder: Some(r"D:\Outils".to_owned()),
            ..Order::default()
        };
        assert_eq!(setup.take_tasks(), [Task::Survey(order)]);
        assert_eq!(setup.page, Page::Custom);

        setup.hear(News::Surveyed(Err(Stop::Refused(Refusal::Occupied)), None));
        assert_eq!(
            (&setup.page, setup.refusal),
            (&Page::Custom, Some(Refusal::Occupied))
        );
        // Tant qu'il ne convient pas, « Installer » ne demande rien.
        setup.press(Act::Install);
        assert_eq!(setup.take_tasks(), []);
        assert_eq!(setup.page, Page::Custom);

        setup.hear(News::Chosen(Some(r"D:\Outils 2".to_owned())));
        let mut settled = survey(Situation::Fresh);
        settled.folder = PathBuf::from(r"D:\Outils 2\kyfTopo");
        setup.hear(News::Surveyed(Ok(settled.clone()), None));
        assert_eq!((&setup.page, setup.refusal), (&Page::Custom, None));
        assert_eq!(setup.survey, Some(settled));
    }

    #[test]
    fn un_dossier_refuse_au_depart_mene_a_la_page_ou_le_changer() {
        let mut setup = start();
        setup.hear(News::Surveyed(Err(Stop::Refused(Refusal::Exposed)), None));
        assert_eq!(
            (&setup.page, setup.refusal),
            (&Page::Custom, Some(Refusal::Exposed))
        );
        // Refusé au moment d'installer : de même.
        let mut setup = working();
        setup.hear(News::Installed(Err(Stop::Refused(Refusal::Share))));
        assert_eq!(
            (&setup.page, setup.refusal),
            (&Page::Custom, Some(Refusal::Share))
        );
    }

    #[test]
    fn annuler_attend_que_tout_soit_remis() {
        let mut setup = working();
        setup.press(Act::Cancel);
        setup.press(Act::Cancel);
        assert_eq!(setup.take_tasks(), [Task::Cancel]);
        assert!(setup.is_cancelling && !setup.is_over);
        assert_eq!(setup.page, Page::Working);
        setup.hear(News::Installed(Err(Stop::Cancelled)));
        assert_eq!(setup.page, Page::Stopped(Stop::Cancelled));
        assert!(!setup.is_over);
        // On peut recommencer.
        setup.press(Act::Install);
        assert_eq!((&setup.page, setup.is_cancelling), (&Page::Working, false));
        assert_eq!(setup.progress.percent, 0);
    }

    #[test]
    fn la_croix_annule_puis_ferme() {
        let mut setup = working();
        setup.leave();
        assert_eq!(setup.take_tasks(), [Task::Cancel]);
        assert!(!setup.is_over);
        setup.hear(News::Installed(Err(Stop::Cancelled)));
        assert!(setup.is_over);

        // Trop tard pour annuler : elle finit, puis se ferme.
        let mut setup = working();
        setup.hear(News::Moved(Progress {
            step: Step::Check,
            percent: 96,
            can_cancel: false,
        }));
        setup.press(Act::Cancel);
        setup.leave();
        assert_eq!(setup.take_tasks(), []);
        setup.hear(News::Installed(Ok(done())));
        assert!(setup.is_over);

        // Un échec se lit avant de fermer.
        let mut setup = working();
        setup.leave();
        setup.hear(News::Installed(Err(failure(false))));
        assert!(!setup.is_over);

        // Ailleurs, rien ne retient.
        let mut setup = found(survey(Situation::Fresh));
        setup.leave();
        assert!(setup.is_over);
    }

    #[test]
    fn ouvert_on_attend_et_cela_reprend_tout_seul() {
        let mut open = survey(Situation::Update(OLD));
        open.is_open = true;
        let mut setup = found(open.clone());
        // La page dit d'abord ce qui va se faire.
        assert_eq!(setup.page, Page::Update(OLD));
        setup.press(Act::Install);
        assert_eq!(setup.page, Page::Waiting);
        assert_eq!(setup.take_tasks(), [Task::Watch(open.folder.clone())]);
        setup.press(Act::Open);
        assert_eq!(setup.take_tasks(), [Task::Run(open.folder.join("kyftopo.exe"))]);
        assert!(!setup.is_over);
        setup.hear(News::Closed);
        assert_eq!(setup.page, Page::Working);
        assert_eq!(setup.take_tasks(), [Task::Install(Order::default())]);
        // Rouvert entre-temps.
        setup.hear(News::Installed(Err(Stop::Open)));
        assert_eq!(setup.page, Page::Waiting);
        assert_eq!(setup.take_tasks(), [Task::Watch(open.folder)]);
        setup.press(Act::Cancel);
        assert_eq!(setup.take_tasks(), [Task::Unwatch]);
        assert!(setup.is_over);
        // Une réponse en retard n'installe rien.
        setup.hear(News::Closed);
        assert_eq!(setup.take_tasks(), []);
    }

    #[test]
    fn une_version_plus_recente_s_ouvre_mais_ne_se_remplace_pas() {
        let mut setup = start();
        setup.take_tasks();
        let newer = Stop::Newer(Version(1, 0, 0));
        setup.hear(News::Surveyed(
            Err(newer.clone()),
            Some(r"C:\Essai\kyfTopo".to_owned()),
        ));
        assert_eq!(setup.page, Page::Stopped(newer));
        assert_eq!(setup.installed(), Some(Version(1, 0, 0)));
        setup.press(Act::Install);
        assert_eq!(setup.take_tasks(), []);
        setup.press(Act::Open);
        let program = Path::new(r"C:\Essai\kyfTopo").join("kyftopo.exe");
        assert_eq!(setup.take_tasks(), [Task::Run(program)]);
        setup.hear(News::Ran(true));
        assert!(setup.is_over);
    }

    #[test]
    fn sans_place_on_reessaie_ou_on_change_de_dossier() {
        let stop = Stop::NoRoom { needed: 24, free: 6 };
        let mut setup = working();
        setup.hear(News::Installed(Err(stop.clone())));
        assert_eq!(setup.page, Page::Stopped(stop.clone()));
        setup.press(Act::Install);
        assert_eq!(setup.take_tasks(), [Task::Install(Order::default())]);
        setup.hear(News::Installed(Err(stop)));
        setup.press(Act::ChooseFolder);
        assert_eq!(setup.page, Page::Custom);
        assert_eq!(setup.take_tasks(), [Task::ChooseFolder]);
    }

    #[test]
    fn un_echec_se_copie_et_se_reessaie() {
        let mut setup = working();
        setup.hear(News::Installed(Err(failure(true))));
        setup.press(Act::CopyDetail);
        let tasks = setup.take_tasks();
        let [Task::Copy(detail)] = &tasks[..] else {
            panic!("{tasks:?}")
        };
        assert!(
            detail.contains("kyfTopo 0.2.0") && detail.contains("STO-003") && detail.contains("kyftopo.exe"),
            "{detail}"
        );
        setup.press(Act::Install);
        assert_eq!(setup.take_tasks(), [Task::Install(Order::default())]);
    }

    /// Le désinstallateur d'un dossier injoignable est sur le disque absent : seul l'installateur peut en sortir.
    #[test]
    fn une_installation_illisible_se_retire_puis_tout_se_revoit() {
        for stop in [Stop::Damaged, Stop::Away] {
            let mut setup = start();
            setup.take_tasks();
            setup.hear(News::Surveyed(Err(stop.clone()), Some(r"E:\kyfTopo".to_owned())));
            assert_eq!(setup.page, Page::Stopped(stop));
            setup.press(Act::Forget);
            assert_eq!(setup.page, Page::Removing);
            assert_eq!(setup.take_tasks(), [Task::Forget(r"E:\kyfTopo".to_owned())]);
            setup.hear(News::Forgotten(Err(Stop::Open)));
            assert_eq!(setup.page, Page::NotRemoved(Stop::Open));
            setup.press(Act::Forget);
            assert_eq!(setup.take_tasks(), [Task::Forget(r"E:\kyfTopo".to_owned())]);
            setup.hear(News::Forgotten(Ok(Removed { kept: vec![] })));
            assert_eq!(setup.take_tasks(), [Task::Survey(Order::default())]);
        }
    }

    #[test]
    fn la_licence_se_lit_et_rend_la_page() {
        let mut setup = found(survey(Situation::Fresh));
        setup.press(Act::Licence);
        assert_eq!(setup.page, Page::Licence);
        setup.press(Act::Back);
        assert_eq!(setup.page, Page::Home);
    }

    #[test]
    fn un_installateur_abime_le_dit() {
        let mut setup = start();
        setup.hear(News::Broken);
        assert_eq!(setup.page, Page::Broken);
        setup.take_tasks();
        setup.press(Act::Install);
        assert_eq!(setup.take_tasks(), []);
    }

    /// Windows n'a pas de fil à donner : l'installateur n'est pas abîmé, et rien n'a commencé. Réessayer regarde d'abord.
    #[test]
    fn sans_fil_rien_ne_commence_et_l_on_reessaie() {
        let mut setup = working();
        setup.hear(News::Stuck);
        assert_eq!(setup.page, Page::Stuck);
        setup.press(Act::Install);
        assert_eq!(setup.page, Page::Looking);
        assert_eq!(setup.take_tasks(), [Task::Survey(Order::default())]);
        let mut setup = working();
        setup.leave();
        setup.hear(News::Stuck);
        assert!(setup.is_over);
    }
}
