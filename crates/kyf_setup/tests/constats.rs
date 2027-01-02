//! Chaque phrase de fin vient de ce que le moteur a constaté, jamais de ce que l'on a demandé. Un faux moteur répond ; rien ne s'installe.
#![allow(clippy::unwrap_used, reason = "un essai : s'arrêter est sa façon d'échouer")]

use kyf_install::{
    Choices, Failure, Farewell, Fate, Installed, Item, Kept, Object, PersonalData, Progress, Refusal,
    Removed, Situation, Step, Stop, Survey, Version,
};
use kyf_setup::installing::{self, Home};
use kyf_setup::leaving::{self, Leaving};
use kyf_setup::recents::Schemas;
use kyf_setup::removing;
use kyf_setup::setup::{Act, News, Setup, Start, Task};
use kyf_setup::sheet::{Plan, Sheet};
use kyf_storage::{Cause, Fault, Step as At};
use std::path::PathBuf;

const THIS: Version = Version(0, 2, 0);
const OLD: Version = Version(0, 1, 0);
const FOLDER: &str = r"C:\Essai\kyfTopo";

fn survey(situation: Situation, has_program: bool) -> Survey {
    Survey {
        situation,
        folder: PathBuf::from(FOLDER),
        choices: Choices::default(),
        needed: 30 << 20,
        free: 90 << 30,
        is_open: false,
        has_program,
    }
}

fn start() -> Setup {
    let mut setup = Setup::new(
        THIS,
        Start {
            is_full: true,
            is_raised: false,
        },
    );
    setup.take_tasks();
    setup
}

fn found(situation: Situation, has_program: bool) -> Setup {
    let mut setup = start();
    setup.hear(News::Surveyed(
        Ok(survey(situation, has_program)),
        Some(FOLDER.to_owned()),
    ));
    setup
}

/// Installé : ce que le moteur a répondu.
fn after(mut setup: Setup, result: Result<Installed, Stop>) -> Setup {
    setup.press(Act::Install);
    assert!(matches!(setup.take_tasks()[..], [Task::Install(_)]));
    setup.hear(News::Installed(result));
    setup
}

fn done(before: Situation, is_in_start_menu: bool, kept: Vec<Kept>) -> Installed {
    Installed {
        program: PathBuf::from(FOLDER).join("kyftopo.exe"),
        before,
        kept,
        is_in_start_menu,
    }
}

fn failure(step: Step, is_restored: bool) -> Stop {
    Stop::Failed(Failure {
        step,
        object: Object::File(Item::Program),
        error: Fault::new(Cause::Held).at(At::Remove),
        is_restored,
        aside: Vec::new(),
    })
}

/// La page de l'installateur, en toutes lettres.
fn page(setup: &Setup) -> Sheet<Act> {
    installing::sheet(setup, &Home::default())
}

fn said<A: std::fmt::Debug>(sheet: &Sheet<A>) -> String {
    // Un chemin s'écrit ici avec ses barres doublées.
    format!("{} {:?}", sheet.title, sheet.blocks).replace(r"\\", r"\")
}

#[track_caller]
fn assert_says<A: std::fmt::Debug>(sheet: &Sheet<A>, yes: &[&str], no: &[&str]) {
    let said = said(sheet);
    for text in yes {
        assert!(said.contains(text), "il manque « {text} » dans : {said}");
    }
    for text in no {
        assert!(!said.contains(text), "« {text} » est faux ici : {said}");
    }
}

fn names<A>(sheet: &Sheet<A>) -> Vec<&'static str> {
    sheet.presses.iter().map(|press| press.name).collect()
}

/// Retirer l'installation d'avant ne s'arrête pas en chemin : la page le dit, et la croix attend la fin.
#[test]
fn retirer_l_ancienne_se_dit_et_va_au_bout() {
    for stop in [Stop::Damaged, Stop::Away, Stop::Unfit(Refusal::Exposed)] {
        let begin = || {
            let mut setup = start();
            setup.hear(News::Surveyed(Err(stop.clone()), Some(FOLDER.to_owned())));
            setup.press(Act::Forget);
            assert_eq!(setup.take_tasks(), [Task::Forget(FOLDER.to_owned())]);
            setup
        };
        let mut setup = begin();
        assert_says(&page(&setup), &["Retrait en cours"], &["regarde ce qui est déjà"]);
        assert!(
            page(&setup).presses.iter().all(|press| press.why_not.is_some()),
            "rien ne s'annule"
        );
        for act in [Act::Close, Act::Cancel, Act::Forget, Act::Install] {
            setup.press(act);
        }
        setup.leave();
        assert!(!setup.is_over, "fermé en plein retrait");
        assert_eq!(setup.take_tasks(), []);
        // Une réponse du premier regard, en retard, n'y change rien.
        setup.hear(News::Surveyed(Ok(survey(Situation::Fresh, false)), None));
        assert_says(&page(&setup), &["Retrait en cours"], &[]);
        setup.hear(News::Forgotten(Ok(Removed { kept: vec![] })));
        assert!(setup.is_over, "la croix vaut à la fin du retrait");

        // Sans la croix, tout se revoit, et la suite dit que l'ancienne est partie.
        let mut setup = begin();
        setup.hear(News::Forgotten(Ok(Removed { kept: vec![] })));
        assert!(!setup.is_over);
        assert!(matches!(setup.take_tasks()[..], [Task::Survey(_)]));
        setup.hear(News::Surveyed(Ok(survey(Situation::Fresh, false)), None));
        assert_says(&page(&setup), &["L'installation d'avant est retirée"], &[]);
        let setup = after(setup, Err(Stop::Busy));
        assert_says(
            &page(&setup),
            &["L'installation d'avant est retirée"],
            &["Rien n'a été modifié"],
        );
    }
}

/// Ce que Windows a refusé d'effacer se dit, au lieu de tout dire parti.
#[test]
fn ce_qui_reste_de_l_ancienne_se_dit() {
    for (kept, yes, no) in [
        (vec![], "", "reste"),
        (vec![Kept::Desktop], "Un raccourci reste", "fichiers restent"),
        (
            vec![Kept::File(Item::Program)],
            "fichiers restent",
            "raccourci reste",
        ),
        (vec![Kept::Folder], "fichiers restent", "raccourci reste"),
    ] {
        let mut setup = start();
        setup.hear(News::Surveyed(Err(Stop::Damaged), Some(FOLDER.to_owned())));
        setup.press(Act::Forget);
        setup.hear(News::Forgotten(Ok(Removed { kept })));
        setup.hear(News::Surveyed(Ok(survey(Situation::Fresh, false)), None));
        assert_says(&page(&setup), &["L'installation d'avant est retirée", yes], &[no]);
    }
}

/// Un retrait raté se dit comme un retrait, et « Réessayer » le reprend.
#[test]
fn un_retrait_de_l_ancienne_rate_n_est_pas_une_installation_ratee() {
    for (stop, title) in [
        (Stop::Open, "kyfTopo est ouvert"),
        (Stop::Busy, "Une autre installation est en cours"),
        (failure(Step::Erase, false), "Le retrait n'a pas abouti"),
    ] {
        let mut setup = start();
        setup.hear(News::Surveyed(Err(Stop::Damaged), Some(FOLDER.to_owned())));
        setup.press(Act::Forget);
        setup.take_tasks();
        setup.hear(News::Forgotten(Err(stop.clone())));
        let sheet = page(&setup);
        assert_eq!(sheet.title, title);
        assert_says(
            &sheet,
            &[],
            &["L'installation n'a pas abouti", "l'installateur répare"],
        );
        if matches!(stop, Stop::Failed(_)) {
            setup.press(Act::CopyDetail);
            let tasks = setup.take_tasks();
            let [Task::Copy(detail)] = &tasks[..] else {
                panic!("{tasks:?}")
            };
            assert!(
                detail.contains("retrait") && !detail.contains("installation."),
                "{detail}"
            );
        }
        let again = sheet
            .presses
            .iter()
            .find(|press| press.name == "Réessayer")
            .unwrap();
        setup.press(again.act);
        assert_eq!(setup.take_tasks(), [Task::Forget(FOLDER.to_owned())]);
    }
}

/// « Il est dans le menu Démarrer » : seulement s'il y est.
#[test]
fn la_fin_ne_dit_que_ce_qui_y_est() {
    let old = Situation::Update(OLD);
    for (before, title) in [
        (Situation::Fresh, "kyfTopo est installé"),
        (old, "kyfTopo est à jour"),
        (Situation::Same, "kyfTopo est réparé"),
    ] {
        for is_in_start_menu in [true, false] {
            let setup = after(found(before, true), Ok(done(before, is_in_start_menu, vec![])));
            let sheet = page(&setup);
            assert_eq!(sheet.title, title);
            assert_eq!(
                said(&sheet).contains("Il est dans le menu Démarrer"),
                is_in_start_menu
            );
        }
    }
    // Mis à jour par un autre pendant que l'on regardait : c'est ce que le moteur a trouvé qui compte.
    let setup = after(found(old, true), Ok(done(Situation::Same, true, vec![])));
    assert_eq!(page(&setup).title, "kyfTopo est réparé");
    // Réparer ne promet pas de raccourcis à qui n'en a pas voulu.
    assert_says(&page(&found(Situation::Same, true)), &[], &["ses raccourcis"]);
}

/// Le bouton « Ouvrir » et « la version fonctionne toujours » demandent un programme entier.
#[test]
fn sans_son_programme_kyftopo_n_est_pas_dit_en_marche() {
    let setup = found(Situation::Same, false);
    let sheet = page(&setup);
    assert_says(&sheet, &["programme"], &["kyfTopo est déjà là"]);
    assert_eq!(names(&sheet), ["Fermer", "Réparer"]);
    assert_eq!(setup.installed(), None);
    for (situation, has_program) in [
        (Situation::Same, false),
        (Situation::Update(OLD), false),
        (Situation::Interrupted, true),
        (Situation::Interrupted, false),
    ] {
        for stop in [Stop::Cancelled, failure(Step::Files, true)] {
            let setup = after(found(situation, has_program), Err(stop));
            let sheet = page(&setup);
            assert_says(
                &sheet,
                &["comme avant"],
                &["fonctionne toujours", "ien n'est installé"],
            );
            assert_ne!(sheet.plan, Plan::InPlace);
        }
    }
}

/// Coupée, reprise, annulée : l'ancien programme est là, et l'installation reste à finir.
#[test]
fn annuler_une_reprise_dit_ce_qui_est_la() {
    for (has_program, yes) in [(true, "Le programme, lui, est entier"), (false, "reste à finir")] {
        let setup = after(found(Situation::Interrupted, has_program), Err(Stop::Cancelled));
        let sheet = page(&setup);
        assert_says(&sheet, &[yes, "reste à finir"], &["ien n'est installé"]);
        assert_eq!(
            said(&sheet).contains("Le programme, lui, est entier"),
            has_program
        );
    }
    let setup = after(found(Situation::Fresh, false), Err(Stop::Cancelled));
    assert_says(&page(&setup), &["Rien n'est installé"], &[]);
    let setup = after(found(Situation::Update(OLD), true), Err(Stop::Cancelled));
    assert_says(&page(&setup), &["la version 0.1.0 fonctionne toujours"], &[]);
}

/// Après un échec qui n'a pas tout remis, ce que l'on savait ne vaut plus.
#[test]
fn apres_un_echec_mal_remis_rien_n_est_promis() {
    let setup = after(
        found(Situation::Update(OLD), true),
        Err(failure(Step::Files, false)),
    );
    assert_says(
        &page(&setup),
        &["Tout n'a pas pu être remis"],
        &["fonctionne toujours"],
    );
    let setup = after(setup, Err(Stop::Cancelled));
    assert_says(
        &page(&setup),
        &["reste à finir"],
        &["fonctionne toujours", "ien n'est installé", "est entier"],
    );
}

/// Le premier regard a échoué : on ne sait pas ce qu'il y a, et « Réessayer » regarde de nouveau avant d'installer.
#[test]
fn sans_avoir_pu_regarder_rien_n_est_affirme() {
    let mut setup = start();
    setup.hear(News::Surveyed(Err(failure(Step::Room, true)), None));
    assert_says(
        &page(&setup),
        &["Rien n'a été modifié"],
        &["ien n'est installé", "remis comme avant"],
    );
    setup.press(Act::Install);
    assert!(matches!(setup.take_tasks()[..], [Task::Survey(_)]));
}

/// Un autre dossier n'y changerait rien : la page ne le propose pas.
#[test]
fn un_dossier_que_l_on_ne_peut_pas_changer_ne_se_propose_pas() {
    for refusal in [Refusal::Programs, Refusal::Lost] {
        let mut setup = start();
        setup.hear(News::Surveyed(Err(Stop::Refused(refusal)), None));
        let sheet = page(&setup);
        assert_says(&sheet, &["Rien n'a été modifié"], &["Changer…", "autre dossier"]);
        assert_eq!(names(&sheet), ["Fermer"]);
    }
    let mut setup = start();
    setup.hear(News::Surveyed(
        Err(Stop::Unfit(Refusal::Exposed)),
        Some(FOLDER.to_owned()),
    ));
    let sheet = page(&setup);
    assert_says(&sheet, &[FOLDER, "Retirez cette installation"], &["Changer…"]);
    assert_eq!(names(&sheet), ["Fermer", "Retirer cette installation"]);
}

/// « Annuler » trop tard : kyfTopo est installé quand même. Fermer sans le dire le cacherait.
#[test]
fn une_annulation_arrivee_trop_tard_se_voit() {
    let mut setup = found(Situation::Fresh, false);
    setup.press(Act::Install);
    setup.leave();
    assert!(setup.is_cancelling);
    setup.hear(News::Installed(Ok(done(Situation::Fresh, true, vec![]))));
    assert!(!setup.is_over);
    assert_eq!(page(&setup).title, "kyfTopo est installé");
}

/// Ce qui n'a pas pu se remettre à sa place se dit, comme à la fin d'une installation.
#[test]
fn un_fichier_reste_a_cote_apres_un_echec_se_dit() {
    let Stop::Failed(mut lost) = failure(Step::Files, false) else {
        panic!("un échec")
    };
    lost.aside = vec![Object::File(Item::Program)];
    let setup = after(found(Situation::Fresh, false), Err(Stop::Failed(lost)));
    assert_says(&page(&setup), &["mis-de-cote-"], &[]);
}

fn farewell(version: Option<Version>) -> Farewell {
    Farewell {
        folder: PathBuf::from(FOLDER),
        version,
        data: PersonalData {
            size: 38 << 20,
            ..PersonalData::default()
        },
        is_open: false,
    }
}

fn asked(farewell: Farewell) -> Leaving {
    let mut leaving = Leaving::new(false);
    leaving.take_tasks();
    leaving.hear(leaving::News::Surveyed(Ok(farewell), Schemas::default()));
    leaving
}

fn removed(mut leaving: Leaving, kept: Vec<Kept>) -> Sheet<leaving::Act> {
    leaving.press(leaving::Act::Remove);
    assert!(matches!(leaving.take_tasks()[..], [leaving::Task::Remove(_)]));
    leaving.hear(leaving::News::Removed(Ok(Removed { kept })));
    removing::sheet(&leaving, &Home::default())
}

/// kyfTopo se ferme sans proposer d'enregistrer. Les brouillons restent, sauf si l'on a choisi de les supprimer.
#[test]
fn attendre_kyftopo_ne_promet_que_ce_qui_est_vrai() {
    const KEPT: &str = "votre travail est gardé";
    const ERASED: &str = "les brouillons seront supprimés";
    const ASKS: &str = "proposera";
    let mut setup = found(Situation::Update(OLD), true);
    setup.press(Act::Install);
    setup.hear(News::Installed(Err(Stop::Open)));
    assert_says(&page(&setup), &[KEPT], &[ASKS, ERASED]);
    for (is_elsewhere, keeps) in [(false, true), (false, false), (true, true), (true, false)] {
        let mut farewell = farewell(Some(THIS));
        farewell.data.is_elsewhere = is_elsewhere;
        let mut leaving = asked(farewell);
        if !keeps {
            leaving.press(leaving::Act::ToggleKeep);
        }
        leaving.press(leaving::Act::Remove);
        leaving.hear(leaving::News::Removed(Err(Stop::Open)));
        let sheet = removing::sheet(&leaving, &Home::default());
        // Ailleurs, derrière un lien, rien n'est supprimé.
        if keeps || is_elsewhere {
            assert_says(&sheet, &[KEPT], &[ASKS, ERASED]);
        } else {
            assert_says(&sheet, &[ERASED, "vous sera d'abord montré"], &[ASKS, KEPT]);
        }
    }
}

/// L'inventaire ne se lit plus : ses fichiers restent, et la page le dit avant et après.
#[test]
fn un_programme_qui_reste_n_est_pas_dit_retire() {
    let leaving = asked(farewell(None));
    assert_says(
        &removing::sheet(&leaving, &Home::default()),
        &["ne reconnaît plus ses fichiers", "restent"],
        &["\"kyfTopo, ses raccourcis"],
    );
    let all = [Item::Program, Item::Notices, Item::Uninstaller].map(Kept::File);
    let sheet = removed(leaving, [&all[..], &[Kept::Folder]].concat());
    assert_says(&sheet, &["kyftopo.exe", FOLDER], &["kyfTopo est retiré"]);
    // Un seul fichier d'un autre, le programme étant parti : il est bien retiré.
    let sheet = removed(
        asked(farewell(Some(OLD))),
        vec![Kept::File(Item::Notices), Kept::Folder],
    );
    assert_says(
        &sheet,
        &["kyfTopo est retiré", "AVIS-DE-LICENCE.txt", FOLDER],
        &["kyftopo.exe"],
    );
    let sheet = removed(asked(farewell(Some(OLD))), vec![]);
    assert_says(&sheet, &["kyfTopo est retiré"], &[FOLDER, "reste"]);
}

#[test]
fn un_raccourci_qui_reste_se_dit() {
    for (kept, name) in [(Kept::StartMenu, "menu Démarrer"), (Kept::Desktop, "Bureau")] {
        let sheet = removed(asked(farewell(Some(OLD))), vec![kept]);
        assert_says(&sheet, &[name, "reste"], &[]);
    }
}

/// Ce que l'on gardait, ou effaçait, n'existait pas toujours.
#[test]
fn les_donnees_se_disent_comme_elles_sont() {
    let mut none = farewell(Some(OLD));
    none.data.size = 0;
    let sheet = removed(asked(none), vec![]);
    assert_says(&sheet, &[], &["sont gardés", "sont supprimés"]);
    let mut elsewhere = farewell(Some(OLD));
    elsewhere.data.is_elsewhere = true;
    let mut leaving = asked(elsewhere);
    leaving.press(leaving::Act::ToggleKeep);
    let sheet = removed(leaving, vec![Kept::PersonalData]);
    assert_says(
        &sheet,
        &["lien vers un autre endroit"],
        &["sont supprimés", "Une partie"],
    );
}

/// « Annuler » pendant la relecture : sa réponse, en retard, ne retire rien.
#[test]
fn annuler_pendant_la_relecture_ne_retire_rien() {
    let begin = || {
        let mut leaving = asked(Farewell {
            is_open: true,
            ..farewell(Some(OLD))
        });
        leaving.press(leaving::Act::Remove);
        leaving.hear(leaving::News::Closed);
        leaving.take_tasks();
        leaving
    };
    let answer = || leaving::News::Surveyed(Ok(farewell(Some(OLD))), Schemas::default());
    let mut leaving = begin();
    leaving.hear(answer());
    assert_eq!(leaving.take_tasks(), [leaving::Task::Remove(Fate::Keep)]);
    for cancel in [|one: &mut Leaving| one.press(leaving::Act::Close), Leaving::leave] {
        let mut leaving = begin();
        cancel(&mut leaving);
        assert!(leaving.is_over);
        leaving.hear(answer());
        leaving.press(leaving::Act::Remove);
        assert_eq!(leaving.take_tasks(), []);
    }
}

/// De même pour l'installateur : fermé, il ne demande plus rien, quoi qu'il entende.
#[test]
fn ferme_l_installateur_ne_demande_plus_rien() {
    let mut setup = start();
    setup.leave();
    assert!(setup.is_over);
    setup.hear(News::Surveyed(Ok(survey(Situation::Fresh, false)), None));
    setup.press(Act::Install);
    setup.hear(News::Closed);
    setup.hear(News::Forgotten(Ok(Removed { kept: vec![] })));
    assert_eq!(setup.take_tasks(), []);
}

/// La croix, puis des brouillons qui ont changé : rien n'est parti, et la fenêtre se ferme.
#[test]
fn la_croix_tient_si_le_retrait_ne_s_est_pas_fait() {
    let mut leaving = asked(farewell(Some(OLD)));
    leaving.press(leaving::Act::ToggleKeep);
    leaving.press(leaving::Act::Remove);
    leaving.leave();
    leaving.hear(leaving::News::Removed(Err(Stop::Drafts(1))));
    assert!(leaving.is_over);
}

/// L'avancée compte pour la page, pas pour la fin.
#[test]
fn une_avancee_seule_ne_finit_rien() {
    let mut setup = found(Situation::Fresh, false);
    setup.press(Act::Install);
    setup.hear(News::Moved(Progress {
        step: Step::Check,
        percent: 100,
        can_cancel: false,
    }));
    assert_eq!(page(&setup).title, "Installation en cours");
}

fn opened(mut leaving: Leaving) -> Leaving {
    leaving.press(leaving::Act::Open);
    leaving
}

/// kyfTopo se lance une fois à la fois, et s'il ne se lance pas, la page le dit. Une autre demande est alors possible.
#[test]
fn kyftopo_ne_se_lance_qu_une_fois_a_la_fois() {
    let open = Farewell {
        is_open: true,
        ..farewell(Some(THIS))
    };
    let mut leaving = asked(open);
    leaving.press(leaving::Act::Remove);
    leaving.take_tasks();
    let mut leaving = opened(opened(leaving));
    assert_eq!(leaving.take_tasks(), [leaving::Task::Run]);
    leaving.hear(leaving::News::Ran(false));
    assert_says(
        &removing::sheet(&leaving, &Home::default()),
        &["pas pu lancer kyfTopo"],
        &[],
    );
    leaving.press(leaving::Act::Open);
    assert_eq!(leaving.take_tasks(), [leaving::Task::Run]);
    assert_says(
        &removing::sheet(&leaving, &Home::default()),
        &[],
        &["pas pu lancer kyfTopo"],
    );
    leaving.hear(leaving::News::Ran(true));
    assert_says(
        &removing::sheet(&leaving, &Home::default()),
        &[],
        &["pas pu lancer kyfTopo"],
    );

    let mut setup = start();
    let open = Survey {
        is_open: true,
        ..survey(Situation::Same, true)
    };
    setup.hear(News::Surveyed(Ok(open), None));
    setup.press(Act::Install);
    setup.take_tasks();
    setup.press(Act::Open);
    setup.press(Act::Open);
    assert!(matches!(setup.take_tasks()[..], [Task::Run(_)]));
    setup.hear(News::Ran(false));
    assert_says(&page(&setup), &["pas pu lancer kyfTopo"], &[]);
    setup.press(Act::Open);
    assert!(matches!(setup.take_tasks()[..], [Task::Run(_)]));
}

/// « Ouvrir kyfTopo » : la fenêtre ne se ferme que s'il est ouvert. Sinon elle le dit, et le bouton sert encore.
#[test]
fn ouvrir_kyftopo_ne_ferme_la_fenetre_que_s_il_s_ouvre() {
    let mut newer = start();
    newer.hear(News::Surveyed(
        Err(Stop::Newer(Version(1, 0, 0))),
        Some(FOLDER.to_owned()),
    ));
    let installed = Ok(done(Situation::Fresh, true, vec![]));
    for mut setup in [
        after(found(Situation::Fresh, false), installed),
        found(Situation::Same, true),
        newer,
    ] {
        let title = page(&setup).title;
        setup.press(Act::Open);
        setup.press(Act::Open);
        assert!(matches!(setup.take_tasks()[..], [Task::Run(_)]), "{title}");
        assert!(!setup.is_over, "{title}");
        setup.hear(News::Ran(false));
        assert!(!setup.is_over, "{title}");
        let sheet = page(&setup);
        assert_says(&sheet, &["pas pu lancer kyfTopo"], &[]);
        assert!(sheet.trouble.is_some() && sheet.said.contains("pas pu lancer kyfTopo"));
        assert_eq!(sheet.title, title);
        setup.press(Act::Open);
        assert!(matches!(setup.take_tasks()[..], [Task::Run(_)]), "{title}");
        assert_says(&page(&setup), &[], &["pas pu lancer kyfTopo"]);
        setup.hear(News::Ran(true));
        assert!(setup.is_over, "{title}");
    }
}

/// Une réponse en retard, ou un échec d'avant, ne dit rien de la page suivante et ne la ferme pas.
#[test]
fn un_lancement_d_avant_ne_change_rien_a_la_suite() {
    for is_done in [true, false] {
        for is_late in [true, false] {
            let mut setup = found(Situation::Same, true);
            setup.press(Act::Open);
            if !is_late && !is_done {
                setup.hear(News::Ran(is_done));
            }
            setup.press(Act::Install);
            assert!(matches!(setup.take_tasks()[..], [Task::Run(_), Task::Install(_)]));
            if is_late {
                setup.hear(News::Ran(is_done));
            }
            assert!(!setup.is_over);
            setup.hear(News::Installed(Ok(done(Situation::Same, true, vec![]))));
            assert!(!setup.is_over);
            assert_says(&page(&setup), &[], &["pas pu lancer kyfTopo"]);
        }
    }
}

/// « Ouvrir mes schémas » : une demande à la fois, et un échec donne l'adresse du dossier.
#[test]
fn un_dossier_qui_ne_s_ouvre_pas_se_dit() {
    let path = PathBuf::from(r"D:\Réseaux\Siège.kyftopo");
    let schemas = Schemas {
        paths: vec![path.clone()],
    };
    let mut leaving = Leaving::new(false);
    leaving.take_tasks();
    leaving.hear(leaving::News::Surveyed(Ok(farewell(Some(THIS))), schemas));
    leaving.press(leaving::Act::Remove);
    leaving.take_tasks();
    leaving.hear(leaving::News::Removed(Ok(Removed { kept: vec![] })));
    leaving.press(leaving::Act::Folder);
    leaving.press(leaving::Act::Folder);
    assert_eq!(leaving.take_tasks(), [leaving::Task::Show(path)]);
    assert_says(
        &removing::sheet(&leaving, &Home::default()),
        &[],
        &["pas pu ouvrir"],
    );
    leaving.hear(leaving::News::Shown(false));
    assert_says(
        &removing::sheet(&leaving, &Home::default()),
        &["pas pu ouvrir", r"D:\Réseaux"],
        &[],
    );
    leaving.press(leaving::Act::Folder);
    assert_eq!(leaving.take_tasks().len(), 1);
    leaving.hear(leaving::News::Shown(true));
    assert_says(
        &removing::sheet(&leaving, &Home::default()),
        &[],
        &["pas pu ouvrir"],
    );
}
