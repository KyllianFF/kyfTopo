//! Chaque page, avec un faux moteur : ses réponses sont écrites ici. Réseaux, noms et dossiers sont inventés.

use kyf_install::{
    Choices, Failure, Farewell, Installed, Item, Kept, Object, PersonalData, Progress, Refusal, Removed,
    Situation, Step, Stop, Survey, Version,
};
use kyf_setup::installing::Home;
use kyf_setup::leaving::{self, Leaving};
use kyf_setup::recents::Schemas;
use kyf_setup::setup::{Act, News, Setup, Start};
use kyf_setup::sheet::Sheet;
use kyf_setup::{installing, removing};
use kyf_storage::{Cause, Fault, Step as At};
use std::path::PathBuf;

const NEW: Version = Version(1, 1, 0);
const OLD: Version = Version(1, 0, 0);

pub fn home() -> Home {
    Home {
        local: Some(PathBuf::from(r"C:\Users\Compte\AppData\Local")),
        profile: Some(PathBuf::from(r"C:\Users\Compte")),
    }
}

pub fn survey(situation: Situation) -> Survey {
    Survey {
        situation,
        folder: PathBuf::from(r"C:\Users\Compte\AppData\Local\Programs\kyfTopo"),
        choices: Choices::default(),
        needed: 24 << 20,
        free: 90 << 30,
        is_open: false,
        has_program: !matches!(situation, Situation::Fresh | Situation::Gone),
    }
}

fn start() -> Setup {
    Setup::new(
        NEW,
        Start {
            is_full: true,
            is_raised: false,
        },
    )
}

pub fn found(survey: Survey) -> Setup {
    let mut setup = start();
    setup.hear(News::Surveyed(Ok(survey), None));
    setup
}

fn at(situation: Situation, acts: &[Act]) -> Setup {
    let mut setup = found(survey(situation));
    for act in acts {
        setup.press(*act);
    }
    setup
}

fn stopped(situation: Situation, stop: Stop) -> Setup {
    let mut setup = at(situation, &[Act::Install]);
    setup.hear(News::Installed(Err(stop)));
    setup
}

fn refused_at_start(stop: Stop) -> Setup {
    let mut setup = start();
    setup.hear(News::Surveyed(Err(stop), Some(r"E:\Outils\kyfTopo".to_owned())));
    setup
}

fn moved(situation: Situation, step: Step, percent: u8, can_cancel: bool) -> Setup {
    let mut setup = at(situation, &[Act::Install]);
    setup.hear(News::Moved(Progress {
        step,
        percent,
        can_cancel,
    }));
    setup
}

fn failure(cause: Cause, is_restored: bool) -> Stop {
    Stop::Failed(Failure {
        step: Step::Files,
        object: Object::File(Item::Program),
        error: Fault::new(cause).at(At::Replace),
        is_restored,
        aside: Vec::new(),
    })
}

fn done(situation: Situation, kept: Vec<Kept>) -> Setup {
    let mut setup = at(situation, &[Act::Install]);
    setup.hear(News::Installed(Ok(Installed {
        program: PathBuf::from(r"C:\Users\Compte\AppData\Local\Programs\kyfTopo\kyftopo.exe"),
        before: situation,
        is_in_start_menu: !kept.contains(&Kept::StartMenu),
        kept,
    })));
    setup
}

fn refusing(refusal: Refusal) -> Setup {
    let mut setup = at(Situation::Fresh, &[Act::Customize, Act::ChooseFolder]);
    setup.hear(News::Chosen(Some(r"\\serveur.example\partage\outils".to_owned())));
    setup.hear(News::Surveyed(Err(Stop::Refused(refusal)), None));
    setup
}

/// kyfTopo est ouvert : on attend qu'il se ferme.
pub fn waiting() -> Setup {
    let mut open = survey(Situation::Update(OLD));
    open.is_open = true;
    let mut waiting = found(open);
    waiting.press(Act::Install);
    waiting
}

/// kyfTopo vient d'être installé, avec plusieurs choses à en dire.
pub fn installed() -> Setup {
    done(
        Situation::Fresh,
        vec![Kept::StartMenu, Kept::Desktop, Kept::OwnFiles],
    )
}

/// kyfTopo ne se lance pas depuis cette page.
fn unlaunched(mut setup: Setup) -> Setup {
    setup.press(Act::Open);
    setup.hear(News::Ran(false));
    setup
}

/// Chaque page de l'installateur, dans l'ordre des planches, puis ses imprévus.
pub fn installer() -> Vec<(&'static str, Sheet<Act>)> {
    let waiting = waiting();
    let mut cancelling = moved(Situation::Fresh, Step::Files, 62, true);
    cancelling.press(Act::Cancel);
    let mut broken = start();
    broken.hear(News::Broken);
    let removing = |answer: Option<Result<Vec<Kept>, Stop>>| {
        let mut setup = refused_at_start(Stop::Damaged);
        setup.press(Act::Forget);
        if let Some(answer) = answer {
            setup.hear(News::Forgotten(answer.map(|kept| Removed { kept })));
        }
        setup
    };
    let mut removed = removing(Some(Ok(vec![])));
    removed.hear(News::Surveyed(Ok(survey(Situation::Fresh)), None));
    let mut partly = removing(Some(Ok(vec![Kept::Desktop, Kept::File(Item::Program)])));
    partly.hear(News::Surveyed(Ok(survey(Situation::Fresh)), None));
    let mut broken_program = survey(Situation::Same);
    broken_program.has_program = false;
    let mut stuck = at(Situation::Fresh, &[Act::Install]);
    stuck.hear(News::Stuck);
    let raised = Start {
        is_full: true,
        is_raised: true,
    };
    let all = [
        ("01-accueil", at(Situation::Fresh, &[])),
        ("02-personnaliser", at(Situation::Fresh, &[Act::Customize])),
        ("03-progression", moved(Situation::Fresh, Step::Files, 62, true)),
        ("04-presque-fini", moved(Situation::Fresh, Step::Check, 85, false)),
        ("05-termine", done(Situation::Fresh, vec![])),
        ("06-mise-a-jour", at(Situation::Update(OLD), &[])),
        ("07-ouvert", waiting),
        ("08-plus-recente", refused_at_start(Stop::Newer(Version(1, 2, 0)))),
        (
            "09-place",
            stopped(
                Situation::Fresh,
                Stop::NoRoom {
                    needed: 24 << 20,
                    free: 6 << 20,
                },
            ),
        ),
        (
            "10-echec",
            stopped(Situation::Update(OLD), failure(Cause::Refused, true)),
        ),
        (
            "11-echec-a-reparer",
            stopped(Situation::Fresh, failure(Cause::Unreachable, false)),
        ),
        ("12-annulation", cancelling),
        ("13-annulee", stopped(Situation::Fresh, Stop::Cancelled)),
        ("14-deja-la", at(Situation::Same, &[])),
        ("15-interrompue", at(Situation::Interrupted, &[])),
        ("16-dossier-refuse", refusing(Refusal::Share)),
        (
            "17-termine-avec-restes",
            done(
                Situation::Fresh,
                vec![
                    Kept::Desktop,
                    Kept::OwnFiles,
                    Kept::Aside(Object::File(Item::Program)),
                ],
            ),
        ),
        ("18-pour-tous", refused_at_start(Stop::ForEveryone(Some(OLD)))),
        ("19-autre-installateur", stopped(Situation::Fresh, Stop::Busy)),
        ("20-illisible", refused_at_start(Stop::Damaged)),
        ("21-disque-absent", refused_at_start(Stop::Away)),
        ("22-ailleurs", at(Situation::Gone, &[])),
        ("23-abime", broken),
        ("24-vide", Setup::new(NEW, Start::default())),
        ("25-administrateur", Setup::new(NEW, raised)),
        ("26-licence", at(Situation::Fresh, &[Act::Licence])),
        ("27-regarde", start()),
        ("28-encore-ouvert", removing(Some(Err(Stop::Open)))),
        ("29-retrait-de-l-ancienne", removing(None)),
        (
            "30-retrait-rate",
            removing(Some(Err(failure(Cause::Held, false)))),
        ),
        (
            "31-dossier-plus-sur",
            refused_at_start(Stop::Unfit(Refusal::Exposed)),
        ),
        ("32-programme-absent", found(broken_program)),
        (
            "33-reprise-annulee",
            stopped(Situation::Interrupted, Stop::Cancelled),
        ),
        (
            "34-mise-a-jour-annulee",
            stopped(Situation::Update(OLD), Stop::Cancelled),
        ),
        ("35-sans-fil", stuck),
        (
            "36-programs-ouvert",
            refused_at_start(Stop::Refused(Refusal::Programs)),
        ),
        ("37-accueil-apres-retrait", removed),
        ("38-lancement-rate", unlaunched(installed())),
        ("39-lancement-rate-deja-la", unlaunched(at(Situation::Same, &[]))),
        ("40-accueil-apres-retrait-partiel", partly),
    ];
    all.map(|(name, setup)| (name, installing::sheet(&setup, &home())))
        .into()
}

fn farewell() -> Farewell {
    Farewell {
        folder: PathBuf::from(r"C:\Users\Compte\AppData\Local\Programs\kyfTopo"),
        version: Some(OLD),
        data: PersonalData {
            size: 38 << 20,
            ..PersonalData::default()
        },
        is_open: false,
    }
}

fn schemas() -> Schemas {
    let inside = |name: &str| PathBuf::from(format!(r"C:\Users\Compte\Documents\Schémas\{name}.kyftopo"));
    let mut paths: Vec<PathBuf> = ["Réseau du siège", "Étage type", "Site distant"]
        .map(inside)
        .into();
    paths.extend((1..11).map(|rank| inside(&format!("Agence {rank}"))));
    paths.push(PathBuf::from(r"D:\Archives\Ancien site.kyftopo"));
    Schemas { paths }
}

pub fn asked(acts: &[leaving::Act]) -> Leaving {
    let mut leaving = Leaving::new(false);
    leaving.hear(leaving::News::Surveyed(Ok(farewell()), schemas()));
    for act in acts {
        leaving.press(*act);
    }
    leaving
}

fn removed(keeps: bool, kept: Vec<Kept>) -> Leaving {
    let mut leaving = asked(&[]);
    if !keeps {
        leaving.press(leaving::Act::ToggleKeep);
    }
    leaving.press(leaving::Act::Remove);
    leaving.hear(leaving::News::Removed(Ok(Removed { kept })));
    leaving
}

fn kept_back(stop: Stop) -> Leaving {
    let mut leaving = asked(&[leaving::Act::Remove]);
    leaving.hear(leaving::News::Removed(Err(stop)));
    leaving
}

/// Chaque page du désinstallateur.
pub fn uninstaller() -> Vec<(&'static str, Sheet<leaving::Act>)> {
    use leaving::Act as Leave;
    let mut going = asked(&[Leave::Remove]);
    going.hear(leaving::News::Moved(Progress {
        step: Step::Erase,
        percent: 40,
        can_cancel: false,
    }));
    let mut changed = asked(&[Leave::ToggleKeep, Leave::Remove]);
    changed.hear(leaving::News::Removed(Err(Stop::Drafts(1))));
    changed.hear(leaving::News::Surveyed(Ok(farewell()), schemas()));
    let mut empty = Leaving::new(false);
    empty.hear(leaving::News::Surveyed(
        Ok(Farewell {
            data: PersonalData::default(),
            ..farewell()
        }),
        Schemas::default(),
    ));
    let mut nothing = Leaving::new(false);
    nothing.hear(leaving::News::Surveyed(
        Err(Stop::NotInstalled),
        Schemas::default(),
    ));
    let mut unknown = Leaving::new(false);
    unknown.hear(leaving::News::Surveyed(
        Ok(Farewell {
            version: None,
            ..farewell()
        }),
        schemas(),
    ));
    let mut unseen = removed(true, vec![]);
    unseen.press(Leave::Folder);
    unseen.hear(leaving::News::Shown(false));
    let mut unlaunched = [kept_back(Stop::Open), asked(&[Leave::ToggleKeep])];
    for leaving in &mut unlaunched {
        leaving.press(Leave::Open);
        leaving.hear(leaving::News::Ran(false));
    }
    let [behind, not_resumed] = unlaunched;
    let mut stuck = asked(&[Leave::Remove]);
    stuck.hear(leaving::News::Stuck);
    let mut erasing = asked(&[Leave::ToggleKeep, Leave::Remove]);
    erasing.hear(leaving::News::Removed(Err(Stop::Open)));
    let all = [
        ("51-avant", asked(&[])),
        ("52-supprimer", asked(&[Leave::ToggleKeep])),
        ("53-pendant", going),
        ("54-fin", removed(true, vec![])),
        (
            "55-fin-avec-restes",
            removed(
                false,
                vec![Kept::Folder, Kept::File(Item::Notices), Kept::PersonalData],
            ),
        ),
        ("56-liste", asked(&[Leave::List])),
        ("57-ouvert", kept_back(Stop::Open)),
        ("57-ouvert-tout-supprimer", erasing),
        ("58-echec", kept_back(failure(Cause::Held, false))),
        ("59-brouillons-changes", changed),
        ("60-sans-schema", empty),
        ("61-deja-retire", nothing),
        ("62-occupe", kept_back(Stop::Busy)),
        ("63-administrateur", Leaving::new(true)),
        ("64-regarde", Leaving::new(false)),
        ("65-refuse", kept_back(Stop::Refused(Refusal::Programs))),
        ("66-inventaire-abime", unknown),
        (
            "67-programme-reste",
            removed(
                true,
                vec![
                    Kept::File(Item::Program),
                    Kept::File(Item::Notices),
                    Kept::File(Item::Uninstaller),
                    Kept::Folder,
                ],
            ),
        ),
        (
            "68-raccourci-reste",
            removed(true, vec![Kept::StartMenu, Kept::Desktop]),
        ),
        ("69-sans-fil", stuck),
        ("70-dossier-ferme", unseen),
        ("71-ouvert-introuvable", behind),
        ("72-brouillons-non-repris", not_resumed),
    ];
    all.map(|(name, leaving)| (name, removing::sheet(&leaving, &home())))
        .into()
}
