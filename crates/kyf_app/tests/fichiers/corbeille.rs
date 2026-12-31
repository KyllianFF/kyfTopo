//! La Corbeille et « Supprimer pour de bon », sur un disque simulé : la vraie n'est jamais touchée.

use crate::ailleurs::KEY;
use crate::faux_disque::Breakdown;
use crate::monde::{B, World, bytes, ms, s, small};
use crate::reprise::restarted;
use kyf_app::file_texts;
use kyf_app::files::{Doomed, Failure, RecentId, Work, open};
use kyf_app::model::Document;
use kyf_app::tabs::{Notice, Preview, Question, Which};
use kyf_storage::{Cause, Disk};
use std::path::Path;

/// Le schéma dont rien ne doit rester. Son nom et son titre sont cherchés dans tous nos fichiers.
const T: &str = "/schemas/temoin-7f3.kyftopo";
const FAR: &str = "/partage/loin.kyftopo";
const LIST: &str = "/local/recents/recents.json";

fn witness() -> Document {
    let plain = small(1);
    Document::new("TEMOIN-7F3", plain.devices().to_vec(), plain.links().to_vec()).unwrap()
}

fn line(path: &str) -> Which {
    Which::Recent(id(path))
}

fn id(path: &str) -> RecentId {
    RecentId::of(Path::new(path))
}

fn home(world: &mut World) {
    world.tabs.seek_recents();
    world.pass(ms(100));
}

fn is_listed(world: &World, path: &str) -> bool {
    world.tabs.recents().get(id(path)).is_some()
}

/// Ce fichier est dans la liste, et kyfTopo vient de se lancer.
fn listed(all: &[&str]) -> World {
    let mut world = World::new();
    for path in all {
        let document = if *path == B { small(2) } else { witness() };
        world.disk.put(path, &bytes(document));
        world.open(path);
        world.pass(s(5));
    }
    let mut world = World::on(world.disk.clone());
    home(&mut world);
    world
}

fn recycle(world: &mut World, which: Which) {
    world.tabs.recycle(which, world.now);
    world.pass(s(1));
}

fn ask(world: &mut World, which: Which) -> Doomed {
    world.tabs.ask_erase(which, world.now);
    world.pass(s(1));
    match world.tabs.question(world.now) {
        Some(Question::Erase(doomed)) => doomed,
        other => panic!("pas de question : {other:?}"),
    }
}

fn erase(world: &mut World) {
    world.tabs.erase(world.now);
    world.pass(s(1));
}

fn binned(world: &World) -> Vec<String> {
    world.under("/corbeille")
}

/// Le fichier est là, entier.
fn holds(world: &World, path: &str, document: &Document) -> bool {
    world.read(path).as_ref() == Some(document)
}

/// Nos fichiers dont le nom ou le contenu parle du témoin.
fn traces(world: &World) -> Vec<String> {
    let names = world.disk.names().into_iter();
    let names = names.filter(|name| name.starts_with("/local"));
    names
        .filter(|name| {
            let content = world.disk.content(name).unwrap();
            let text = String::from_utf8_lossy(&content).to_lowercase();
            // Un schéma est comprimé : il se lit par son titre.
            let is_ours = open(&content).is_ok_and(|found| {
                let note = String::from_utf8(found.recovery.unwrap_or_default()).unwrap();
                found.session.document().title() == "TEMOIN-7F3" || note.contains("temoin-7f3")
            });
            is_ours || text.contains("temoin-7f3") || name.to_lowercase().contains("temoin-7f3")
        })
        .collect()
}

fn shown(world: &World, work: Work) -> bool {
    world.tabs.shown().is_some_and(|tab| tab.work() == work)
}

#[test]
fn a_la_corbeille_puis_annuler_rend_tout() {
    let mut world = listed(&[B, T]);
    world.tabs.pin_recent(id(T), true);
    world.pass(ms(100));
    recycle(&mut world, line(T));
    assert_eq!(world.said(), [Notice::Recycled("temoin-7f3".into(), false)]);
    assert_eq!(world.read(T), None);
    assert_eq!(binned(&world).len(), 1);
    // Une version est gardée avant, et la ligne ne revient pas à la lecture suivante.
    let kept = |world: &World| {
        world
            .local("versions")
            .into_iter()
            .any(|name| name.contains("-removing-"))
    };
    assert!(kept(&world));
    home(&mut world);
    assert!(!is_listed(&world, T) && is_listed(&world, B));

    world.tabs.restore(world.now);
    world.pass(s(1));
    assert_eq!(world.said(), [Notice::Restored("temoin-7f3".into())]);
    assert!(holds(&world, T, &witness()) && binned(&world).is_empty());
    home(&mut world);
    assert!(world.tabs.recents().get(id(T)).unwrap().is_pinned);
    world.tabs.seek_preview(id(T));
    world.pass(ms(100));
    assert!(matches!(world.tabs.recents().preview(id(T)), Preview::Known(_)));
    // Rien de plus à annuler.
    world.tabs.restore(world.now);
    world.pass(s(1));
    assert!(world.said().is_empty());
}

/// La ligne et l'aperçu partent pour de bon avec kyfTopo ; la version reste.
#[test]
fn a_la_fermeture_la_ligne_d_un_fichier_a_la_corbeille_s_oublie() {
    for is_known in [true, false] {
        let mut world = listed(&[T]);
        if !is_known {
            world = World::on(world.disk.clone());
            let work = world.open(T);
            recycle(&mut world, Which::Tab(work));
        } else {
            recycle(&mut world, line(T));
        }
        world.tabs.quit(world.now);
        world.pass(s(1));
        assert!(world.local("recents").is_empty());
        assert!(
            !String::from_utf8(world.disk.content(LIST).unwrap())
                .unwrap()
                .contains("temoin")
        );
        assert!(!world.local("versions").is_empty());
    }
}

/// Ce qui vient d'être dessiné est dans le fichier avant qu'il parte. « Annuler » rend le fichier, pas l'onglet, et « Rouvrir » le saute.
#[test]
fn un_fichier_ouvert_s_enregistre_puis_son_onglet_se_ferme() {
    let mut world = listed(&[B, T]);
    let other = world.open(B);
    world.open(T);
    let work = world.shown();
    world.edit(35.0);
    let last = world.document();
    recycle(&mut world, Which::Tab(work));
    assert_eq!(
        world.said().last(),
        Some(&Notice::Recycled("temoin-7f3".into(), true))
    );
    assert_eq!(world.tabs.all().len(), 1);
    assert!(shown(&world, other) && !world.tabs.can_reopen());
    assert!(holds(&world, &binned(&world)[0], &last));
    world.tabs.restore(world.now);
    world.pass(s(1));
    assert!(holds(&world, T, &last));
    assert_eq!(world.tabs.all().len(), 1);
    // Il se rouvre comme un autre.
    world.open(T);
    assert_eq!(world.document(), last);
}

#[test]
fn rouvrir_saute_un_schema_a_la_corbeille() {
    let mut world = listed(&[B, T]);
    let first = world.open(B);
    world.pass(s(1));
    let second = world.open(T);
    for work in [first, second] {
        world.tabs.close(work, world.now);
        world.pass(s(1));
    }
    home(&mut world);
    recycle(&mut world, line(T));
    world.tabs.reopen(world.now);
    world.pass(s(1));
    assert!(shown(&world, first) && !world.tabs.can_reopen());
}

/// Son dernier travail ne s'écrit pas : rien ne part, l'onglet reste, et on dit pourquoi.
#[test]
fn un_travail_non_enregistre_retient_le_fichier() {
    for is_closed in [false, true] {
        let mut world = listed(&[T]);
        let work = world.open(T);
        world.weather.borrow_mut().files = Some(112);
        world.edit(35.0);
        world.pass(s(10));
        if is_closed {
            world.tabs.close(work, world.now);
            world.pass(s(5));
            assert!(world.tabs.all().is_empty());
        }
        world.said();
        world.disk.restart();
        recycle(&mut world, line(T));
        assert_eq!(world.said(), [Notice::NotRecycled("temoin-7f3".into())]);
        assert!(holds(&world, T, &witness()) && binned(&world).is_empty());
        assert!(is_listed(&world, T));
        assert_eq!(world.tabs.all().len(), usize::from(!is_closed));
        assert!(world.disk.trace().iter().all(|(name, _)| *name != "recycle"));
    }
    // Muet : on n'attend pas sans fin.
    let mut world = listed(&[T]);
    world.open(T);
    world.edit(35.0);
    world.mute(T, true);
    world.tabs.recycle(line(T), world.now);
    world.pass(s(4));
    assert!(world.said().is_empty());
    world.pass(s(2));
    assert_eq!(world.said(), [Notice::NotRecycled("temoin-7f3".into())]);
    world.mute(T, false);
    world.pass(s(5));
    assert!(world.read(T).is_some() && binned(&world).is_empty());
    assert_eq!(world.tabs.all().len(), 1);
}

/// Critère 51.
#[test]
fn sans_corbeille_rien_ne_s_efface_avant_la_reponse() {
    for path in [FAR, KEY] {
        let mut world = listed(&[path]);
        let work = world.open(path);
        recycle(&mut world, line(path));
        let Some(Question::NoBin(doomed)) = world.tabs.question(world.now) else {
            panic!("la question ne vient pas");
        };
        assert!(doomed.versions() >= 1);
        let asked = file_texts::no_bin(&doomed);
        assert_eq!(asked.keyboard, file_texts::Button::KeepFile);
        world.pass(s(60));
        assert!(holds(&world, path, &witness()) && shown(&world, work));
        world.tabs.spare();
        world.pass(s(5));
        assert_eq!(world.tabs.question(world.now), None);
        assert!(holds(&world, path, &witness()) && is_listed(&world, path));
        // L'onglet sert toujours.
        world.edit(5.0);
        world.pass(s(5));
        assert!(holds(&world, path, &world.document()));
        world.said();

        recycle(&mut world, line(path));
        erase(&mut world);
        assert_eq!(world.said().last(), Some(&Notice::Erased(doomed.name())));
        assert_eq!(world.read(path), None);
        assert!(world.tabs.all().is_empty() && !is_listed(&world, path));
        assert!(!world.local("versions").is_empty(), "ses versions restent");
    }
}

/// Critère 52 : le fichier, ses versions, son brouillon, celui d'un autre lancement, son aperçu, sa ligne, et les listes abîmées.
#[test]
fn supprimer_pour_de_bon_ne_laisse_aucune_trace() {
    let mut world = listed(&[B, T]);
    // Un arrêt brutal, avec un travail que le fichier n'a pas.
    world.open(T);
    world.weather.borrow_mut().files = Some(112);
    world.edit(35.0);
    world.pass(s(10));
    let mut world = restarted(world);
    assert_eq!(world.tabs.leftovers().len(), 1);
    home(&mut world);
    // Puis un autre travail, dans une autre fenêtre du même schéma, avec ses versions.
    world.open(T);
    world.edit(20.0);
    world.pass(s(5));
    world.weather.borrow_mut().files = Some(112);
    world.edit(21.0);
    world.pass(s(10));
    // Une liste abîmée gardée de côté, une ligne d'une version plus récente, et un temporaire oublié.
    let list = String::from_utf8(world.disk.content(LIST).unwrap()).unwrap();
    world.disk.put(
        "/local/recents/recents-abime-12.json",
        &list.as_bytes()[..list.len() - 3],
    );
    let odd = r#"[{"path":{"lieu":"/SCHEMAS/temoin-7f3.kyftopo"}},{"path":{"lieu":"/schemas/autre"}},"#;
    world.disk.put(LIST, list.replacen('[', odd, 1).as_bytes());
    world
        .disk
        .put("/local/recents/.ecriture-aaaaaa.tmp", list.as_bytes());
    assert!(traces(&world).len() >= 6, "{:?}", traces(&world));

    let doomed = ask(&mut world, line(T));
    assert!(doomed.has_draft() && doomed.has_unsaved() && doomed.has_preview() && doomed.is_open());
    let text = file_texts::erase(&doomed).text.replace('\u{a0}', " ");
    for said in [
        "son brouillon",
        "sa vignette",
        "il sera perdu aussi",
        "Son onglet sera fermé",
    ] {
        assert!(text.contains(said), "« {said} » manque : {text}");
    }
    assert!(world.read(T).is_some(), "rien n'est parti avant oui");
    world.weather.borrow_mut().files = None;
    world.said();
    erase(&mut world);
    assert_eq!(world.said(), [Notice::Erased("temoin-7f3".into())]);
    assert_eq!(world.read(T), None);
    assert!(binned(&world).is_empty() && world.tabs.all().is_empty());
    assert_eq!(traces(&world), [""; 0]);
    // L'autre schéma est toujours là, avec tout ce qui est à lui.
    assert!(holds(&world, B, &small(2)) && is_listed(&world, B));
    assert_eq!(world.local("recents").len(), 1);
    assert!(
        String::from_utf8(world.disk.content(LIST).unwrap())
            .unwrap()
            .contains("/schemas/autre")
    );
    // Il ne revient pas, ni maintenant ni au lancement suivant.
    assert!(world.tabs.leftovers().is_empty() && !world.tabs.can_reopen());
    let world = restarted(world);
    assert!(world.tabs.leftovers().is_empty());
}

/// Seul dans kyfTopo : plus un octet de lui, nulle part. Une liste entièrement abîmée comprise.
#[test]
fn un_schema_seul_ne_laisse_rien() {
    for is_torn in [false, true] {
        let mut world = listed(&[T]);
        world.open(T);
        world.edit(20.0);
        world.pass(s(5));
        if is_torn {
            let list = world.disk.content(LIST).unwrap();
            world.disk.put(LIST, &list[..list.len() - 3]);
        }
        let work = world.shown();
        let doomed = ask(&mut world, Which::Tab(work));
        assert!(!doomed.has_unsaved() && doomed.versions() > 0);
        assert!(!file_texts::erase(&doomed).text.contains("perdu"));
        erase(&mut world);
        assert_eq!(traces(&world), [""; 0]);
        assert_eq!(world.under("/"), [""; 0]);
        let folder = Path::new("/local/versions");
        assert!(
            world.disk.list(folder).unwrap().is_empty(),
            "le dossier vide s'en va aussi"
        );
    }
}

/// Le fichier n'est plus celui que la question a montré : il reste, et tout ce qui est à lui aussi.
#[test]
fn un_autre_fichier_n_est_jamais_efface() {
    for how in ["remplacé", "écrit sur place", "disparu", "lien"] {
        let mut world = listed(&[T]);
        let before = world.under("/local");
        ask(&mut world, line(T));
        let other = bytes(small(9));
        match how {
            "remplacé" => world.disk.put(T, &other),
            "écrit sur place" => {
                world.disk.tick(s(1));
                assert!(world.disk.other_writes(T, &other));
            }
            "disparu" => world.disk.other_removes(T),
            _ => {
                world.disk.put("/ailleurs/temoin-7f3.kyftopo", &other);
                world.disk.link("/schemas", "/ailleurs");
            }
        }
        erase(&mut world);
        let said = world.said();
        let [Notice::NotRemoved(_, failure)] = &said[..] else {
            panic!("{how} : {said:?}");
        };
        let is_expected = match how {
            "remplacé" | "écrit sur place" => matches!(failure.cause(), Some(Cause::Changed(_))),
            _ => failure.cause() == Some(Cause::Missing),
        };
        assert!(is_expected, "{how} : {failure:?}");
        if how != "disparu" {
            assert!(world.disk.content(T).is_some(), "{how}");
        }
        if how == "lien" {
            assert!(world.disk.content("/ailleurs/temoin-7f3.kyftopo").is_some());
            // La Corbeille ne le suit pas non plus.
            recycle(&mut world, line(T));
            assert!(matches!(&world.said()[..], [Notice::NotRemoved(..)]) && binned(&world).is_empty());
        }
        assert_eq!(world.under("/local"), before, "{how}");
    }
}

/// Du travail venu après la question : elle se repose, et le dit.
#[test]
fn un_travail_venu_apres_la_question_se_dit() {
    let mut world = listed(&[T]);
    world.open(T);
    assert!(!ask(&mut world, line(T)).has_unsaved());
    world.weather.borrow_mut().files = Some(112);
    world.edit(35.0);
    erase(&mut world);
    world.pass(s(6));
    let Some(Question::Erase(doomed)) = world.tabs.question(world.now) else {
        panic!("elle ne se repose pas");
    };
    assert!(doomed.has_unsaved() && world.read(T).is_some());
    world.tabs.spare();
    assert_eq!(world.tabs.question(world.now), None);
}

/// Un disque qui ne dit pas qui sont ses fichiers : rien ne s'y retire, et on le dit.
#[test]
fn sans_numero_sur_rien_ne_se_retire() {
    let mut world = listed(&[T]);
    world.disk.never_numbers();
    recycle(&mut world, line(T));
    world.tabs.ask_erase(line(T), world.now);
    world.pass(s(1));
    let expected = Notice::NotRemoved("temoin-7f3".into(), Failure::Unsure);
    assert_eq!(world.said(), [expected.clone(), expected]);
    assert_eq!(world.tabs.question(world.now), None);
    assert!(holds(&world, T, &witness()));
}

/// Son nom est repris : aucun des deux ne se perd, et le geste peut se refaire.
#[test]
fn annuler_ne_remplace_jamais_un_autre_fichier() {
    let mut world = listed(&[T]);
    recycle(&mut world, line(T));
    world.disk.put(T, &bytes(small(9)));
    world.said();
    for _ in 0..2 {
        world.tabs.restore(world.now);
        world.pass(s(1));
        let said = world.said();
        let [Notice::NotRestored(_, failure)] = &said[..] else {
            panic!("{said:?}");
        };
        assert_eq!(failure.cause(), Some(Cause::Exists));
        assert!(holds(&world, T, &small(9)));
        assert!(holds(&world, &binned(&world)[0], &witness()));
    }
    world.disk.other_removes(T);
    world.tabs.restore(world.now);
    world.pass(s(1));
    assert!(holds(&world, T, &witness()));
}

/// Deux questions à la suite : la seconde attend la réponse de la première, et chaque oui ne vaut que pour la sienne.
#[test]
fn une_question_ne_prend_pas_la_place_d_une_autre() {
    let mut world = listed(&[B, T]);
    world.tabs.ask_erase(line(T), world.now);
    world.tabs.ask_erase(line(B), world.now);
    // Un second clic n'en pose pas une de plus.
    world.tabs.ask_erase(line(B), world.now);
    world.pass(s(1));
    let name = |world: &World| match world.tabs.question(world.now) {
        Some(Question::Erase(doomed)) => doomed.name(),
        other => panic!("{other:?}"),
    };
    assert_eq!(name(&world), "temoin-7f3");
    world.tabs.spare();
    assert_eq!(name(&world), "b");
    erase(&mut world);
    assert_eq!(world.tabs.question(world.now), None);
    assert!(world.read(T).is_some() && world.read(B).is_none());
}

/// Ce qui résiste se compte, et se dit.
#[test]
fn ce_qui_resiste_est_dit() {
    let mut world = listed(&[T]);
    world.open(T);
    world.edit(20.0);
    world.pass(s(5));
    let version = world.local("versions")[0].clone();
    world.disk.hold(&version, true);
    ask(&mut world, line(T));
    world.said();
    erase(&mut world);
    assert_eq!(world.said(), [Notice::PartlyErased("temoin-7f3".into(), 1)]);
    assert_eq!(world.read(T), None);
    assert_eq!(world.local("versions"), [version]);
}

/// kyfTopo se ferme avant que le fichier parte : il reste.
#[test]
fn quitter_ne_retire_rien_sans_le_dire() {
    let mut world = listed(&[T]);
    world.open(T);
    world.edit(20.0);
    world.tabs.recycle(line(T), world.now);
    world.tabs.quit(world.now);
    world.pass(s(5));
    assert!(world.read(T).is_some() && binned(&world).is_empty());
}

/// Une panne à chaque opération, passagère ou durable : le travail est toujours dans le fichier ou à la Corbeille, et ce qui est dit est
/// vrai.
#[test]
fn aucune_panne_ne_perd_le_travail_ni_ne_ment() {
    for code in [5, 32, 112, 1_117] {
        for lasts in [false, true] {
            for rank in 0.. {
                let mut world = listed(&[T]);
                world.open(T);
                world.edit(20.0);
                world.pass(s(5));
                let last = world.document();
                world.said();
                world.disk.restart();
                world.tabs.recycle(line(T), world.now);
                world.disk.break_down(Some(Breakdown {
                    at: rank,
                    code,
                    lasts,
                    done_anyway: false,
                }));
                world.pass(s(8));
                let is_over = world.disk.operations() <= rank;
                world.disk.break_down(None);
                let context = format!("code {code}, rang {rank}, durable : {lasts}");
                let (there, gone) = (holds(&world, T, &last), binned(&world));
                assert!(
                    there != (gone.len() == 1 && holds(&world, &gone[0], &last)),
                    "{context}"
                );
                let said = world.said();
                let is_true = match &said[..] {
                    [Notice::Recycled(..)] => !there && world.tabs.all().is_empty(),
                    [Notice::NotRemoved(..) | Notice::NotRecycled(_)] => there && world.tabs.all().len() == 1,
                    _ => false,
                };
                assert!(is_true, "{context} : {said:?}");
                if is_over {
                    break;
                }
            }
        }
    }
}

/// Une panne à chaque opération de l'effacement : « est effacé » n'est dit que s'il ne reste vraiment rien.
#[test]
fn aucune_panne_ne_fait_dire_efface_a_tort() {
    for code in [5, 32, 1_117] {
        for lasts in [false, true] {
            for rank in 0.. {
                let mut world = listed(&[T]);
                world.open(T);
                world.edit(20.0);
                world.pass(s(5));
                ask(&mut world, line(T));
                world.said();
                world.disk.restart();
                world.tabs.erase(world.now);
                world.disk.break_down(Some(Breakdown {
                    at: rank,
                    code,
                    lasts,
                    done_anyway: false,
                }));
                world.pass(s(30));
                let is_over = world.disk.operations() <= rank;
                world.disk.break_down(None);
                let context = format!("code {code}, rang {rank}, durable : {lasts}");
                let said = world.said();
                let is_there = world.read(T).is_some();
                match &said[..] {
                    [Notice::Erased(_)] => {
                        assert!(!is_there, "{context}");
                        assert_eq!(traces(&world), [""; 0], "{context}");
                    }
                    [Notice::PartlyErased(_, left)] => {
                        // Dans le doute, ce qui n'a pas pu être relu compte comme resté.
                        assert!(!is_there && *left > 0, "{context}");
                    }
                    [Notice::NotRemoved(..)] => {
                        assert!(is_there && world.tabs.all().len() == 1, "{context}");
                        assert!(!world.local("versions").is_empty(), "{context}");
                    }
                    _ => panic!("{context} : {said:?}"),
                }
                if is_over {
                    break;
                }
            }
        }
    }
}
