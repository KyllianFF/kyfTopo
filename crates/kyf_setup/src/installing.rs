//! Ce que dit chaque page de l'installateur.

use crate::setup::{Act, Choice, Page, Setup};
use crate::sheet::{Block, Check, Plan, Press, Sheet, State, Tone, Word, plain, shown, size};
use kyf_install::{Failure, Installed, Kept, Object, Refusal, Situation, Step, Stop};
use kyf_storage::Cause;
use kyf_ui::widgets::Glyph;
use std::path::{Path, PathBuf};

pub(crate) const NOT_RUN: &str = "Windows n'a pas pu lancer kyfTopo.";
/// Il est déjà ouvert, et n'a pas pu venir devant.
pub(crate) const LOOK_FOR_IT: &str = "Cherchez sa fenêtre dans la barre des tâches.";

/// Si kyfTopo ne s'est pas lancé, le dit avec ce qu'il reste à faire.
pub(crate) fn missed<A>(cannot_run: bool, next: &str, sheet: Sheet<A>) -> Sheet<A> {
    if cannot_run {
        sheet.trouble(NOT_RUN, Word::Plain(next.into()))
    } else {
        sheet
    }
}

/// Les dossiers de ce compte, pour les écrire sans son nom.
#[derive(Clone, Debug, Default)]
pub struct Home {
    /// `%LOCALAPPDATA%`.
    pub local: Option<PathBuf>,
    /// `%USERPROFILE%`.
    pub profile: Option<PathBuf>,
}

impl Home {
    /// Ce dossier, sans le nom du compte.
    pub fn shown(&self, folder: &Path) -> String {
        shown(folder, self.local.as_deref(), self.profile.as_deref())
    }
}

const NOTHING_CHANGED: &str = "Rien n'a été modifié.";
const REMOVED: &str = "L'installation d'avant est retirée.";
/// Ce qui n'a pas pu revenir à sa place, ou n'y était pas à nous.
const ASIDE: &str =
    "Des fichiers inconnus portaient nos noms. Ils sont gardés dans le même dossier, sous « mis-de-cote- ».";
pub(crate) const UNBOUND: &str =
    "Ce PC manque sans doute de mémoire. Fermez d'autres programmes, puis réessayez. Rien n'a commencé.";
const LICENCE: &str = include_str!("../../../LICENSE");
const NEARLY: &str = "Trop tard pour annuler : c'est bientôt fini";
const TO_THE_END: &str = "Un retrait commencé va au bout";
const STOPPING: &str = "Tout se remet comme avant";

/// La page de l'installateur, telle qu'elle est maintenant.
pub fn sheet(setup: &Setup, home: &Home) -> Sheet<Act> {
    let installed = setup.installed();
    let version = installed.unwrap_or(setup.version);
    let plan = match installed {
        Some(_) => Plan::InPlace,
        None => Plan::Wired(0.0),
    };
    let page = |title: &str| Sheet::new(title, plan.clone(), version);
    let close = Press::new("Fermer", Act::Close);
    let only_close = Press::main("Fermer", Act::Close);
    match &setup.page {
        Page::Looking => page("Un instant")
            .signed()
            .text("kyfTopo regarde ce qui est déjà installé.")
            .press(Press::new("Annuler", Act::Close)),
        Page::Home => first(setup, page("Installer kyfTopo").signed()),
        Page::Custom => custom(setup, home, page("Personnaliser")),
        Page::Update(old) => page("Mettre à jour kyfTopo")
            .block(versions("Installée", old, "Nouvelle", &setup.version, false))
            .text("Vos schémas, vos réglages et vos versions gardées ne changent pas.")
            .press(Press::new("Annuler", Act::Close))
            .press(Press::main("Mettre à jour", Act::Install)),
        Page::Repair if installed.is_none() => page("Il manque le programme de kyfTopo")
            .with(Glyph::Reset, Tone::Warning)
            .text("Il est installé, mais son programme a disparu, ou n'est plus le même. Réparer le remet en place.")
            .text("Vos schémas et vos réglages ne changent pas.")
            .press(close)
            .press(Press::main("Réparer", Act::Install)),
        Page::Repair => missed(
            setup.cannot_run,
            "Réessayez, ou réparez l'installation.",
            page("kyfTopo est déjà là")
            .block(Block::Rows(vec![(
                "Installée".into(),
                vec![Word::Strong(setup.version.to_string())],
            )]))
            .text(
                "C'est la même version. La réparer remet tout ce que l'installation avait posé. Vos schémas et vos réglages ne \
                 changent pas.",
            ),
        )
            .press(close)
            .press(Press::new("Réparer", Act::Install))
            .press(Press::main("Ouvrir kyfTopo", Act::Open)),
        Page::Interrupted => page("kyfTopo n'est installé qu'en partie")
            .with(Glyph::Reset, Tone::Warning)
            .text("Une installation ou un retrait s'est arrêté au milieu. Reprendre remet tout en place.")
            .text("Vos schémas et vos réglages ne changent pas.")
            .press(Press::new("Annuler", Act::Close))
            .press(Press::main("Reprendre", Act::Install)),
        Page::Working => working(setup),
        Page::Waiting => missed(
            setup.cannot_run,
            LOOK_FOR_IT,
            page("kyfTopo est ouvert")
            .with(Glyph::Screen, Tone::Warning)
            .text("Fermez-le quand vous voulez : il vous proposera d'enregistrer ce qui ne l'est pas.")
            .text(format!("{} reprendra toute seule.", setup.deed().whole))
            .block(Block::Strip(
                Glyph::Clock,
                Tone::Plain,
                plain("En attente de la fermeture"),
            )),
        )
            .press(Press::new("Annuler", Act::Cancel))
            .press(Press::main("Aller à kyfTopo", Act::Open)),
        Page::Removing => page("Retrait en cours")
            .text("kyfTopo retire l'installation d'avant. Vos schémas et vos réglages ne changent pas.")
            .press(Press::new("Annuler", Act::Cancel).because(Some(TO_THE_END))),
        Page::NotRemoved(stop) => not_removed(stop, page),
        Page::Done(installed) => done(setup, installed),
        Page::Stopped(stop) => stopped(setup, home, stop, page),
        Page::Stuck => page("Windows n'a pas pu continuer")
            .with(Glyph::Alert, Tone::Alert)
            .text(UNBOUND)
            .press(close)
            .press(Press::main("Réessayer", Act::Install)),
        Page::Broken => page("Cet installateur est abîmé")
            .with(Glyph::Alert, Tone::Alert)
            .text("Son contenu a changé, ou un autre programme y écrit. Téléchargez-le de nouveau, puis relancez-le.")
            .text(NOTHING_CHANGED)
            .press(only_close),
        Page::Empty => page("Cet installateur est vide")
            .with(Glyph::Info, Tone::Warning)
            .text("Il sert aux essais : kyfTopo n'est pas dedans, et rien ne s'installera.")
            .block(Block::Text(vec![
                Word::Plain("Le vrai se fabrique avec ".into()),
                Word::Mono("cargo xtask paquet".into()),
                Word::Plain(".".into()),
            ]))
            .press(only_close),
        Page::Raised => raised(page, "L'installateur", "Il installe kyfTopo pour vous seul, et n'en a pas besoin.")
            .press(only_close),
        Page::Licence => page("Licence MIT")
            .block(Block::Long(LICENCE))
            .press(Press::main("Retour", Act::Back)),
    }
}

/// Lancé en tant qu'administrateur : kyfTopo irait peut-être dans le compte d'un autre, et ses fichiers ne seraient plus à celui-ci.
pub(crate) fn raised<A>(page: impl FnOnce(&str) -> Sheet<A>, who: &str, why: &str) -> Sheet<A> {
    page("Relancez-le sans droits d'administrateur")
        .with(Glyph::Shield, Tone::Warning)
        .text(format!("{who} a été lancé « en tant qu'administrateur ». {why}"))
        .text("Fermez cette fenêtre, puis ouvrez-le d'un double-clic.")
        .text(NOTHING_CHANGED)
}

/// L'installation d'avant est retirée, et ce que le moteur en a laissé. Ses fichiers inconnus restent toujours.
fn removed(setup: &Setup) -> Option<String> {
    let kept = &setup.removed.as_ref()?.kept;
    let has_shortcut = kept
        .iter()
        .any(|kept| matches!(kept, Kept::StartMenu | Kept::Desktop));
    let has_file = kept
        .iter()
        .any(|kept| matches!(kept, Kept::File(_) | Kept::Folder));
    let rest = match (has_shortcut, has_file) {
        (false, false) => "",
        (true, false) => " Un raccourci reste : Windows refuse de l'effacer.",
        (false, true) => " Des fichiers restent dans son dossier.",
        (true, true) => {
            " Un raccourci reste, que Windows refuse d'effacer, et des fichiers restent dans son dossier."
        }
    };
    Some(format!("{REMOVED}{rest}"))
}

/// Ce qui n'a pas changé. Une installation retirée juste avant ne se tait pas.
fn unchanged(setup: &Setup) -> String {
    match removed(setup) {
        Some(removed) => format!("{removed} Rien d'autre n'a été modifié."),
        None => NOTHING_CHANGED.to_owned(),
    }
}

/// Tout est comme avant l'installation : ce que c'était, tel qu'on l'avait vu.
fn restored(setup: &Setup) -> String {
    let Some(survey) = &setup.survey else {
        return unchanged(setup);
    };
    match (survey.situation, setup.installed()) {
        (_, Some(version)) => {
            format!("Tout a été remis comme avant : la version {version} fonctionne toujours.")
        }
        (Situation::Fresh | Situation::Gone, None) => {
            "Tout a été remis comme avant. Rien n'est installé.".to_owned()
        }
        (Situation::Update(_) | Situation::Same, None) => {
            "Tout a été remis comme avant : il manque toujours le programme de kyfTopo.".to_owned()
        }
        (Situation::Interrupted, None) => {
            let program = if survey.has_program {
                " Le programme, lui, est entier."
            } else {
                ""
            };
            format!("Tout a été remis comme avant : l'installation reste à finir.{program}")
        }
    }
}

/// Comment nommer ce qui se fait.
pub(crate) struct Deed {
    /// « L'installation ».
    whole: &'static str,
    /// « Installation en cours ».
    going: &'static str,
    /// « L'installation n'a pas abouti ».
    failed: &'static str,
    /// « Installation annulée ».
    cancelled: &'static str,
    /// « kyfTopo est installé ».
    done: &'static str,
}

impl Setup {
    /// Selon ce que l'on avait vu.
    fn deed(&self) -> Deed {
        Deed::of(self.survey.as_ref().map(|survey| survey.situation))
    }
}

impl Deed {
    fn of(situation: Option<Situation>) -> Self {
        match situation {
            Some(Situation::Update(_)) => Self {
                whole: "La mise à jour",
                going: "Mise à jour en cours",
                failed: "La mise à jour n'a pas abouti",
                cancelled: "Mise à jour annulée",
                done: "kyfTopo est à jour",
            },
            Some(Situation::Same | Situation::Interrupted) => Self {
                whole: "La réparation",
                going: "Réparation en cours",
                failed: "La réparation n'a pas abouti",
                cancelled: "Réparation annulée",
                done: "kyfTopo est réparé",
            },
            _ => Self {
                whole: "L'installation",
                going: "Installation en cours",
                failed: "L'installation n'a pas abouti",
                cancelled: "Installation annulée",
                done: "kyfTopo est installé",
            },
        }
    }
}

fn versions(
    one: &str,
    first: &impl ToString,
    other: &str,
    second: &impl ToString,
    is_first_strong: bool,
) -> Block<Act> {
    let say = |version: String, is_strong| {
        vec![if is_strong {
            Word::Strong(version)
        } else {
            Word::Plain(version)
        }]
    };
    Block::Rows(vec![
        (one.into(), say(first.to_string(), is_first_strong)),
        (other.into(), say(second.to_string(), !is_first_strong)),
    ])
}

fn first(setup: &Setup, sheet: Sheet<Act>) -> Sheet<Act> {
    let survey = setup.survey.as_ref();
    let sheet = match removed(setup) {
        Some(removed) => sheet.text(removed),
        None => sheet,
    };
    let mut sheet = sheet
        .text("Dessinez vos schémas réseau. Chacun est un fichier à vous, dans le dossier de votre choix.");
    let mut rows = vec![(
        "Pour".into(),
        plain("vous seul, sans mot de passe administrateur"),
    )];
    if let Some(survey) = survey {
        rows.push(("Place".into(), plain(size(survey.needed))));
    }
    rows.push(("Internet".into(), plain("pas nécessaire")));
    rows.push((
        "Licence".into(),
        vec![
            Word::Plain("MIT. ".into()),
            Word::Link("Lire la licence".into(), Act::Licence),
        ],
    ));
    sheet = sheet.block(Block::Rows(rows));
    if survey.is_some_and(|survey| survey.situation == Situation::Gone) {
        sheet = sheet.block(Block::Soft(plain(
            "kyfTopo était installé dans un autre dossier, et n'y est plus. Cette installation prend sa place.",
        )));
    }
    sheet
        .press(Press::new("Personnaliser…", Act::Customize))
        .press(Press::main("Installer", Act::Install))
}

fn custom(setup: &Setup, home: &Home, sheet: Sheet<Act>) -> Sheet<Act> {
    let choices = setup.order.choices;
    // Refusé, c'est le dossier demandé que l'on montre ; sinon, celui où kyfTopo ira vraiment.
    let asked = setup.order.folder.as_ref().map(PathBuf::from);
    let settled = setup.survey.as_ref().map(|survey| survey.folder.clone());
    let folder = match setup.refusal {
        Some(_) => asked.or(settled),
        None => settled.or(asked),
    };
    let folder = folder.map_or_else(
        || r"%LOCALAPPDATA%\Programs\kyfTopo".to_owned(),
        |folder| home.shown(&folder),
    );
    let check = |name: &str, is_on, choice| Check {
        name: name.to_owned(),
        note: None,
        is_on,
        is_strong: false,
        act: Act::Toggle(choice),
    };
    let others = Check {
        note: Some("Dans « Ouvrir avec ». Votre application habituelle ne change pas.".into()),
        ..check(
            "Proposer kyfTopo pour .drawio et .vsdx",
            choices.other_files,
            Choice::OtherFiles,
        )
    };
    let change = setup
        .can_move()
        .then(|| ("Changer…".to_owned(), Act::ChooseFolder));
    let why_not = setup.refusal.map(|_| "Choisissez d'abord un autre dossier");
    sheet
        .block(Block::Head("Dossier".into(), change))
        .block(Block::Folder(
            folder,
            setup.refusal.map(|refusal| refused(refusal).to_owned()),
        ))
        .block(Block::Head("Raccourcis".into(), None))
        .block(Block::Checks(vec![
            check("Menu Démarrer", choices.start_menu, Choice::StartMenu),
            check("Bureau", choices.desktop, Choice::Desktop),
        ]))
        .block(Block::Head("Fichiers".into(), None))
        .block(Block::Checks(vec![check(
            "Ouvrir les fichiers .kyftopo avec kyfTopo",
            choices.own_files,
            Choice::OwnFiles,
        )]))
        .block(Block::Checks(vec![others]))
        .press(Press::new("Retour", Act::Back))
        .press(Press::main("Installer", Act::Install).because(why_not))
}

/// Pourquoi un dossier ne convient pas, et quoi choisir.
pub(crate) fn refused(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Path => {
            "Ce n'est pas un chemin que Windows accepte. Choisissez un dossier d'un disque de ce PC."
        }
        Refusal::Share => "C'est un partage du réseau. Choisissez un dossier d'un disque de ce PC.",
        Refusal::Drive => "Ce disque est amovible, ou absent. Choisissez un disque fixe de ce PC.",
        Refusal::Root => "C'est la racine d'un disque. Choisissez un dossier dedans.",
        Refusal::Windows => "Ce dossier est à Windows. Choisissez-en un autre.",
        Refusal::Personal => "C'est votre dossier personnel, ou Documents. Choisissez un dossier dedans.",
        Refusal::Data => "kyfTopo garde déjà vos réglages dans ce dossier. Choisissez-en un autre.",
        Refusal::Occupied => "Ce dossier contient déjà autre chose. Choisissez-en un autre, ou videz-le.",
        Refusal::Exposed => {
            "Un autre compte de ce PC pourrait y changer kyfTopo. Choisissez un dossier que vous seul pouvez modifier."
        }
        Refusal::Programs => {
            "Le dossier Programs de votre compte est ouvert à d'autres, ou n'est pas sur ce PC. kyfTopo ne pourrait plus s'en retirer."
        }
        Refusal::Lost => {
            "Windows ne dit pas où sont les dossiers de votre compte. Redémarrez le PC, puis réessayez."
        }
    }
}

/// Les étapes d'un travail, et où il en est.
pub(crate) fn steps<A>(all: &[(Step, &str)], now: Step) -> Block<A> {
    let state = |step: Step| match step.cmp(&now) {
        std::cmp::Ordering::Less => State::Done,
        std::cmp::Ordering::Equal => State::Now,
        std::cmp::Ordering::Greater => State::Next,
    };
    Block::Steps(
        all.iter()
            .map(|(step, name)| ((*name).to_owned(), state(*step)))
            .collect(),
    )
}

const STEPS: [(Step, &str); 4] = [
    (Step::Room, "Place vérifiée"),
    (Step::Files, "Copie des fichiers"),
    (Step::Links, "Raccourcis et fichiers .kyftopo"),
    (Step::Check, "Vérification"),
];

fn working(setup: &Setup) -> Sheet<Act> {
    let progress = setup.progress;
    let title = if setup.is_cancelling {
        "Annulation en cours"
    } else {
        setup.deed().going
    };
    let plan = Plan::Wired(f32::from(progress.percent) / 100.0);
    let mut sheet = Sheet::new(title, plan, setup.version);
    sheet.percent = Some(progress.percent);
    if let Some((_, step)) = STEPS.iter().find(|(step, _)| *step == progress.step) {
        sheet.said = format!("{title}. {step}");
    }
    let why_not = match (setup.is_cancelling, progress.can_cancel) {
        (true, _) => Some(STOPPING),
        (false, false) => Some(NEARLY),
        _ => None,
    };
    sheet
        .block(steps(&STEPS, progress.step))
        .press(Press::new("Annuler", Act::Cancel).because(why_not))
}

fn done(setup: &Setup, installed: &Installed) -> Sheet<Act> {
    let Installed {
        kept,
        before,
        is_in_start_menu,
        ..
    } = installed;
    let choices = setup
        .survey
        .as_ref()
        .filter(|survey| matches!(survey.situation, Situation::Update(_) | Situation::Same))
        .map_or(setup.order.choices, |survey| survey.choices);
    // Ce que le moteur a trouvé, et non ce que l'on avait vu : un autre installateur a pu passer.
    let mut sheet = Sheet::new(Deed::of(Some(*before)).done, Plan::Wired(1.0), setup.version).signed();
    let start = "Commencez par un plan vide, ou par l'un des modèles de l'accueil.";
    sheet = if *is_in_start_menu {
        sheet.text(format!("Il est dans le menu Démarrer. {start}"))
    } else {
        sheet.text(start)
    };
    let mut aside = false;
    for kept in kept {
        let said = match kept {
            Kept::StartMenu if !choices.start_menu => {
                "Un ancien raccourci reste dans le menu Démarrer : Windows refuse de l'effacer. Il ne sert plus."
            }
            Kept::Desktop if !choices.desktop => {
                "Un ancien raccourci reste sur le Bureau : Windows refuse de l'effacer. Il ne sert plus."
            }
            Kept::StartMenu => {
                "Le raccourci du menu Démarrer n'a pas été posé : un autre porte déjà ce nom, ou Windows le refuse."
            }
            Kept::Desktop => {
                "Le raccourci du Bureau n'a pas été posé : un autre porte déjà ce nom, ou Windows le refuse."
            }
            Kept::OwnFiles => {
                "Un autre programme ouvre déjà les fichiers .kyftopo. Pour changer : clic droit sur un schéma, « Ouvrir avec »."
            }
            Kept::Aside(_) if !std::mem::replace(&mut aside, true) => ASIDE,
            // Une seule phrase pour tous. Les autres ne se disent qu'au retrait.
            Kept::Aside(_) | Kept::File(_) | Kept::Folder | Kept::PersonalData => continue,
        };
        sheet = sheet.block(Block::Strip(Glyph::Info, Tone::Plain, plain(said)));
    }
    let next = if *is_in_start_menu {
        "Réessayez, ou ouvrez-le depuis le menu Démarrer."
    } else {
        "Réessayez, ou relancez cet installateur pour le réparer."
    };
    missed(setup.cannot_run, next, sheet)
        .block(Block::Rule)
        .block(Block::Soft(plain(
            "Pour le retirer un jour : Paramètres de Windows, « Applications installées ».",
        )))
        .press(Press::new("Fermer", Act::Close))
        .press(Press::main("Ouvrir kyfTopo", Act::Open))
}

fn stopped(setup: &Setup, home: &Home, stop: &Stop, page: impl Fn(&str) -> Sheet<Act>) -> Sheet<Act> {
    let close = Press::new("Fermer", Act::Close);
    let only_close = Press::main("Fermer", Act::Close);
    let again = Press::main("Réessayer", Act::Install);
    let location = || {
        let folder = setup.location.as_ref()?;
        let shown = home.shown(Path::new(folder));
        Some(Block::Rows(vec![("Dossier".into(), vec![Word::Mono(shown)])]))
    };
    match stop {
        Stop::Newer(newer) => missed(
            setup.cannot_run,
            "Réessayez, ou réparez-le avec l'installateur de sa version.",
            page("Une version plus récente est déjà là")
                .block(versions("Installée", newer, "Ce fichier", &setup.version, true))
                .text(format!(
                    "Une version plus ancienne ne remplace pas une plus récente. {}",
                    unchanged(setup)
                )),
        )
        .press(close)
        .press(Press::main("Ouvrir kyfTopo", Act::Open)),
        Stop::ForEveryone(version) => {
            let said = version.map_or_else(String::new, |version| format!(", en version {version}"));
            page("kyfTopo est déjà installé pour tous")
                .text(format!(
                    "Tous les comptes de ce PC l'ont déjà{said}. Ouvrez-le depuis le menu Démarrer."
                ))
                .text(unchanged(setup))
                .press(only_close)
        }
        Stop::Busy => busy(page, &unchanged(setup)).press(close).press(again),
        Stop::NoRoom { needed, free } => no_room(setup, *needed, *free, page),
        Stop::Damaged => {
            let sheet = page("L'installation d'avant ne se lit plus").with(Glyph::Warning, Tone::Warning);
            let sheet = location().into_iter().fold(sheet, Sheet::block);
            sheet
                .text(
                    "kyfTopo ne reconnaît plus ses propres fichiers. Retirez cette installation, puis installez de nouveau : ses \
                     raccourcis partent, ses fichiers restent dans leur dossier.",
                )
                .text("Vos schémas et vos réglages ne changent pas.")
                .press(close)
                .press(Press::main("Retirer cette installation", Act::Forget))
        }
        Stop::Away => {
            let sheet = page("Le disque de kyfTopo n'est pas là").with(Glyph::Drive, Tone::Warning);
            let sheet = location().into_iter().fold(sheet, Sheet::block);
            sheet
                .text("Rebranchez-le, puis relancez cet installateur.")
                .text(
                    "Vous ne l'avez plus ? Retirez cette installation : ses raccourcis partent, et vous pourrez installer kyfTopo \
                     ailleurs.",
                )
                .press(Press::new("Retirer cette installation", Act::Forget))
                .press(only_close)
        }
        Stop::Unfit(_) => {
            let sheet = page("Le dossier de kyfTopo n'est plus sûr").with(Glyph::Shield, Tone::Warning);
            let sheet = location().into_iter().fold(sheet, Sheet::block);
            sheet
                .text(
                    "Un autre compte de ce PC peut maintenant y changer le programme. Retirez cette installation, puis installez de \
                     nouveau, dans un dossier que vous seul pouvez modifier.",
                )
                .text("Vos schémas et vos réglages ne changent pas.")
                .press(close)
                .press(Press::main("Retirer cette installation", Act::Forget))
        }
        Stop::Cancelled => page(setup.deed().cancelled)
            .with(Glyph::Reset, Tone::Plain)
            .text(restored(setup))
            .press(close)
            .press(Press::main("Recommencer", Act::Install)),
        Stop::Failed(failure) => failed(setup, failure, page),
        Stop::Refused(_) | Stop::Open | Stop::Drafts(_) | Stop::NotInstalled | Stop::NotYet => {
            let why = match stop {
                Stop::Refused(refusal) => refused(*refusal),
                _ => "Fermez cette fenêtre, puis relancez l'installateur.",
            };
            page("L'installation ne peut pas se faire")
                .with(Glyph::Alert, Tone::Alert)
                .text(why)
                .text(unchanged(setup))
                .press(only_close)
        }
    }
}

fn busy(page: impl Fn(&str) -> Sheet<Act>, unchanged: &str) -> Sheet<Act> {
    page("Une autre installation est en cours")
        .with(Glyph::Clock, Tone::Warning)
        .text(format!(
            "Un autre programme installe ou retire kyfTopo. Laissez-le finir, puis réessayez. {unchanged}"
        ))
}

/// L'installation d'avant est encore là, en tout ou en partie.
fn not_removed(stop: &Stop, page: impl Fn(&str) -> Sheet<Act>) -> Sheet<Act> {
    let close = Press::new("Fermer", Act::Close);
    let again = Press::main("Réessayer", Act::Forget);
    match stop {
        Stop::Open => page("kyfTopo est ouvert")
            .with(Glyph::Screen, Tone::Warning)
            .text(format!("Fermez-le, puis réessayez. {NOTHING_CHANGED}"))
            .press(close)
            .press(again),
        Stop::Busy => busy(page, NOTHING_CHANGED).press(close).press(again),
        Stop::Failed(failure) => {
            let (why, _) = reasons(failure.error.cause);
            page("Le retrait n'a pas abouti")
                .with(Glyph::Alert, Tone::Alert)
                .text(format!("{why} Réessayer retire ce qui reste."))
                .block(blame(failure))
                .press(Press::aside("Copier le détail", Act::CopyDetail).with(Glyph::Copy))
                .press(close)
                .press(again)
        }
        _ => page("Le retrait ne peut pas se faire")
            .with(Glyph::Alert, Tone::Alert)
            .text(format!(
                "{NOTHING_CHANGED} Fermez cette fenêtre, puis relancez l'installateur."
            ))
            .press(Press::main("Fermer", Act::Close)),
    }
}

fn no_room(setup: &Setup, needed: u64, free: u64, page: impl Fn(&str) -> Sheet<Act>) -> Sheet<Act> {
    let folder = setup
        .survey
        .as_ref()
        .map(|survey| survey.folder.display().to_string());
    let drive = folder.and_then(|folder| folder.get(..2).map(str::to_owned));
    let drive = drive.filter(|drive| drive.ends_with(':'));
    let label = drive.map_or_else(|| "Libre".to_owned(), |drive| format!("Libre sur {drive}"));
    // Arrondie en dessous : rien ne se promet.
    let left = match free >> 20 {
        0 => "moins de 1 Mo".to_owned(),
        mega => format!("{mega} Mo"),
    };
    let missing = size(needed.saturating_sub(free));
    let can_move = setup.can_move();
    let advice = if can_move {
        "Rien n'a été copié. Libérez de la place puis réessayez, ou installez ailleurs."
    } else {
        "Rien n'a été copié. Libérez de la place, puis réessayez."
    };
    page(&format!("Il manque {missing}"))
        .with(Glyph::Drive, Tone::Warning)
        .block(Block::Rows(vec![
            ("Nécessaire".into(), plain(size(needed))),
            (label, plain(left)),
        ]))
        .text(advice)
        .press(if can_move {
            Press::new("Changer de dossier…", Act::ChooseFolder)
        } else {
            Press::new("Fermer", Act::Close)
        })
        .press(Press::main("Réessayer", Act::Install))
}

/// Pourquoi, et quoi faire. Puis le nom court de la cause.
pub(crate) fn reasons(cause: Cause) -> (&'static str, &'static str) {
    match cause {
        Cause::Full => (
            "Le disque est plein. Libérez de la place, puis réessayez.",
            "Disque plein.",
        ),
        Cause::Held => (
            "Un autre programme tient un fichier. Attendez un instant, puis réessayez.",
            "Fichier occupé.",
        ),
        Cause::Refused => (
            "Windows a refusé d'écrire un fichier. Un antivirus ou une règle de ce PC l'en empêche peut-être.",
            "Accès refusé.",
        ),
        Cause::ReadOnly => (
            "Un fichier est en lecture seule. Décochez cette case dans ses propriétés, puis réessayez.",
            "Lecture seule.",
        ),
        Cause::Missing | Cause::Unreachable => (
            "Le dossier d'installation ne répond plus. Vérifiez son disque, puis réessayez.",
            "Dossier injoignable.",
        ),
        _ => (
            "Windows n'a pas pu finir. Réessayez ; si cela continue, copiez le détail et signalez-le.",
            "Échec de Windows.",
        ),
    }
}

/// Le bandeau d'un échec : sa cause, et sur quoi.
pub(crate) fn blame<A>(failure: &Failure) -> Block<A> {
    let (_, name) = reasons(failure.error.cause);
    let object = failure.object.to_string();
    let object = match failure.object {
        Object::File(_) | Object::Inventory => Word::Mono(object),
        _ => Word::Plain(crate::sheet::capital(&object)),
    };
    Block::Strip(
        Glyph::Alert,
        Tone::Alert,
        vec![Word::Strong(format!("{name} ")), object],
    )
}

fn failed(setup: &Setup, failure: &Failure, page: impl Fn(&str) -> Sheet<Act>) -> Sheet<Act> {
    let (why, _) = reasons(failure.error.cause);
    let state = if failure.is_restored {
        restored(setup)
    } else {
        "Tout n'a pas pu être remis comme avant. Réessayez, maintenant ou plus tard : l'installateur répare."
            .to_owned()
    };
    let mut sheet = page(setup.deed().failed)
        .with(Glyph::Reset, Tone::Alert)
        .text(format!("{why} {state}"))
        .block(blame(failure));
    if !failure.aside.is_empty() {
        sheet = sheet.block(Block::Strip(Glyph::Info, Tone::Plain, plain(ASIDE)));
    }
    sheet
        .press(Press::aside("Copier le détail", Act::CopyDetail).with(Glyph::Copy))
        .press(Press::new("Fermer", Act::Close))
        .press(Press::main("Réessayer", Act::Install))
}
