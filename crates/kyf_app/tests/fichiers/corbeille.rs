//! La Corbeille et « Supprimer pour de bon », sur un disque simulé : la vraie n'est jamais touchée.

use crate::ailleurs::KEY;
use crate::faux_disque::{Breakdown, FakeDisk, FakeDress, When};
use crate::monde::{B, World, bytes, ms, s, small};
use crate::reprise::restarted;
use kyf_app::file_texts;
use kyf_app::files::{Doomed, Failure, MAX_RECENTS, Proof, RecentId, ShelfJob, ShelfReply, Work, open};
use kyf_app::model::Document;
use kyf_app::tabs::{Choice, Event, KeptWork, Notice, Preview, Question, Which};
use kyf_storage::{Cause, Disk};
use std::path::Path;
use std::time::Duration;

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

/// De même, quand une copie résiste : kyfTopo insiste plus de deux secondes, puis le dit.
fn erase_held(world: &mut World) {
    erase(world);
    world.pass(s(4));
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

/// Les phrases dites, et si leur bouton mène à un onglet ouvert.
fn told_with(world: &mut World) -> Vec<(Notice, bool)> {
    let events = std::mem::take(&mut world.events);
    let said = events.into_iter().filter_map(|event| match event {
        Event::Said(work, notice) => Some((notice, world.tabs.get(work).is_some())),
        _ => None,
    });
    said.collect()
}

/// Un onglet a ce fichier par un autre chemin, que les onglets ne savent pas reconnaître : rien ne part, et le message mène à cet onglet.
#[test]
fn un_fichier_ouvert_par_un_autre_chemin_reste() {
    const OTHER: &str = "/schemas/second.kyftopo";
    for recycles in [true, false] {
        let mut world = listed(&[T]);
        world.disk.second_name(T, OTHER);
        let work = world.open(OTHER);
        world.said();
        if recycles {
            world.tabs.recycle(line(T), world.now);
        } else {
            world.tabs.ask_erase(line(T), world.now);
        }
        world.pass(s(1));
        assert_eq!(world.tabs.question(world.now), None);
        let said: Vec<_> = std::mem::take(&mut world.events)
            .into_iter()
            .filter_map(|event| match event {
                Event::Said(work, notice) => Some((work, notice)),
                _ => None,
            })
            .collect();
        assert_eq!(said, [(work, Notice::OpenElsewhere("temoin-7f3".into()))]);
        assert!(holds(&world, T, &witness()) && binned(&world).is_empty() && is_listed(&world, T));
        assert_eq!(world.tabs.all().len(), 1);
    }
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
        assert_eq!(
            told_with(&mut world),
            [(Notice::NotRecycled("temoin-7f3".into(), !is_closed), !is_closed)]
        );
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
    assert_eq!(world.said(), [Notice::NotRecycled("temoin-7f3".into(), true)]);
    world.mute(T, false);
    world.pass(s(5));
    assert!(world.read(T).is_some() && binned(&world).is_empty());
    assert_eq!(world.tabs.all().len(), 1);
}

/// Le disque tarde, et le schéma ouvert n'a jamais été modifié : rien ne part, mais on ne parle pas d'un travail non enregistré. Un peu plus
/// tard, le même geste suffit.
#[test]
fn un_disque_lent_ne_fait_pas_croire_a_un_travail_perdu() {
    // Le contrôle de ce fichier ne répond plus ; ou bien l'onglet d'avant, enregistré puis fermé, attend encore que sa copie de reprise parte.
    for is_copy in [false, true] {
        let mut world = listed(&[T]);
        if is_copy {
            let work = world.open(T);
            world.edit(35.0);
            world.pass(ms(700));
            world.slow(ms(20), s(20));
            world.tabs.close(work, world.now);
            world.pass(s(1));
            world.open(T);
        } else {
            world.tabs.open([T.into()]);
            world.pass(ms(30));
            world.mute(T, true);
        }
        let last = world.document();
        assert!(holds(&world, T, &last), "tout son travail est dans son fichier");
        world.said();
        world.tabs.recycle(line(T), world.now);
        world.pass(s(6));
        let expected = Notice::NotRemoved("temoin-7f3".into(), Failure::Late);
        assert_eq!(world.said(), [expected], "copie : {is_copy}");
        assert!(holds(&world, T, &last) && binned(&world).is_empty());
        assert_eq!(world.tabs.all().len(), 1);
        world.mute(T, false);
        world.pass(s(40));
        recycle(&mut world, line(T));
        assert_eq!(world.said(), [Notice::Recycled("temoin-7f3".into(), true)]);
        assert!(holds(&world, &binned(&world)[0], &last));
    }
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
        "ils seront perdus aussi",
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
    erase_held(&mut world);
    assert_eq!(world.said(), [Notice::PartlyErased("temoin-7f3".into(), 1, true)]);
    assert_eq!(world.read(T), None);
    assert_eq!(world.local("versions"), [version]);
}

/// Un antivirus tient un instant un de nos fichiers, n'importe lequel, au moment de l'effacer : il part quand il est rendu, et rien ne se dit
/// resté.
#[test]
fn ce_qui_n_est_tenu_qu_un_instant_s_efface() {
    let asked = || {
        let mut world = with_a_leftover(T);
        world.disk.other_removes(T);
        ask(&mut world, line(T));
        world.said();
        world.disk.restart();
        world
    };
    let mut world = asked();
    erase(&mut world);
    let all = world.disk.trace().into_iter().enumerate();
    let all: Vec<_> = all.filter(|(_, (what, _))| *what == "remove").collect();
    assert!(all.len() > 3, "{all:?}");
    for (rank, (_, path)) in all {
        let mut world = asked();
        let own = path.to_str().unwrap().replace('\\', "/");
        world.disk.event(When::Before(rank), move |disk| {
            // Déjà parti : il n'y a rien à tenir.
            if disk.content(&own).is_some() {
                disk.hold(&own, true);
                let free = move |disk: &FakeDisk| disk.hold(&own, false);
                disk.event(When::Wait(disk.waits() + 6), free);
            }
        });
        erase(&mut world);
        world.pass(s(5));
        assert_eq!(world.said(), [Notice::Cleared("temoin-7f3".into())], "{path:?}");
        assert_eq!(traces(&world), [""; 0], "{path:?}");
    }
}

/// Un des deux fils compte une version restée, puis elle s'en va avant que l'autre ait fini : on ne dit que ce qui reste à la fin.
#[test]
fn ce_qui_part_apres_le_premier_compte_ne_se_dit_pas_reste() {
    let mut world = with_a_version(T);
    world.disk.other_removes(T);
    let version = world.local("versions")[0].clone();
    ask(&mut world, line(T));
    world.said();
    world.slow(Duration::ZERO, s(3));
    world.disk.hold(&version, true);
    erase(&mut world);
    assert!(world.said().is_empty(), "l'autre fil n'a pas fini");
    world.disk.hold(&version, false);
    world.pass(s(5));
    assert_eq!(world.said(), [Notice::Cleared("temoin-7f3".into())]);
    assert_eq!(traces(&world), [""; 0]);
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
                    [Notice::NotRemoved(..) | Notice::NotRecycled(..)] => {
                        there && world.tabs.all().len() == 1
                    }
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
                    [Notice::PartlyErased(_, left, _)] => {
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

/// Ce schéma a déjà une version sur ce poste : il a changé une fois, et kyfTopo s'est relancé.
fn with_a_version(path: &str) -> World {
    let mut world = listed(&[path]);
    world.open(path);
    world.edit(20.0);
    world.pass(s(5));
    let mut world = World::on(world.disk.clone());
    home(&mut world);
    assert_eq!(world.local("versions").len(), 1);
    world
}

/// Sans ses espaces insécables.
fn plain(asked: &file_texts::Asked) -> String {
    let help = asked.help.as_deref().unwrap_or_default();
    format!("{} {help}", asked.text).replace('\u{a0}', " ")
}

/// Ce que dit la question posée, quelle qu'elle soit.
fn asked(world: &World) -> String {
    match world.tabs.question(world.now) {
        Some(Question::Erase(doomed)) => plain(&file_texts::erase(&doomed)),
        Some(Question::NoBin(doomed)) => plain(&file_texts::no_bin(&doomed)),
        other => panic!("pas de question : {other:?}, {:?}", world.tabs.all().len()),
    }
}

/// Un arrêt brutal a laissé pour ce fichier une copie dont le travail n'y est pas. Puis kyfTopo se relance.
fn with_a_leftover(path: &str) -> World {
    let mut world = listed(&[path]);
    world.open(path);
    world.mute(path, true);
    world.edit(35.0);
    world.pass(s(10));
    let mut world = restarted(world);
    assert_eq!(world.tabs.leftovers().len(), 1);
    home(&mut world);
    world
}

/// Une vieille copie de reprise ne vaut pas pour le travail que l'on vient de faire : le oui ne porte que sur ce qui a été dit.
#[test]
fn sans_corbeille_une_vieille_copie_ne_cache_pas_un_travail_neuf() {
    for path in [FAR, KEY] {
        for is_muted in [true, false] {
            let mut world = with_a_leftover(path);
            world.open(path);
            world.pass(s(3));
            recycle(&mut world, line(path));
            assert!(!asked(&world).contains("perdu"), "{}", asked(&world));
            assert!(
                asked(&world).contains("brouillon"),
                "elle reste : {}",
                asked(&world)
            );
            world.said();
            // Un travail de plus, puis oui.
            world.mute(path, is_muted);
            world.edit(77.0);
            let last = world.document();
            erase(&mut world);
            world.pass(s(12));
            world.mute(path, false);
            world.pass(s(5));
            assert!(world.is_kept(&last), "{path}, muet : {is_muted}");
            assert!(world.read(path).is_some());
            assert_eq!(world.tabs.all().len(), 1);
            if is_muted {
                assert_eq!(world.said()[0], Notice::NotRecycled(shown(path), true));
            } else {
                // Enregistré entre-temps : la question se repose, et un second oui suffit.
                asked(&world);
                erase(&mut world);
                assert_eq!(world.said(), [Notice::Erased(shown(path))]);
                assert_eq!(world.read(path), None);
                // La vieille copie est toujours là, comme la question l'a dit.
                assert_eq!(restarted(world).tabs.leftovers().len(), 1);
            }
        }
    }

    fn shown(path: &str) -> String {
        kyf_app::files::shown_name(Path::new(path))
    }
}

/// Le oui à « Supprimer pour de bon » ne vaut que pour ce que la question a dit : tout ce qui change la repose.
#[test]
fn le_oui_ne_vaut_que_pour_ce_qui_a_ete_dit() {
    for change in ["dessin", "onglet", "version", "second nom", "rien"] {
        let mut world = with_a_version(T);
        if change == "dessin" {
            world.open(T);
        }
        ask(&mut world, line(T));
        let before = asked(&world);
        match change {
            "dessin" => {
                // Il s'enregistre même avant le oui.
                world.edit(35.0);
                world.pass(s(5));
            }
            "onglet" => _ = world.open(T),
            "version" => {
                let name = world.local("versions")[0].clone();
                let content = world.disk.content(&name).unwrap();
                let other = name.replace("-opened-", "-working-").replace("/00", "/01");
                assert_ne!(name, other);
                world.disk.put(&other, &content);
            }
            "second nom" => world.disk.second_name(T, "/schemas/second.kyftopo"),
            _ => {}
        }
        world.said();
        world.disk.restart();
        erase(&mut world);
        world.pass(s(6));
        if change == "rien" {
            assert_eq!(world.said(), [Notice::Erased("temoin-7f3".into())]);
            continue;
        }
        assert!(world.said().is_empty() && world.read(T).is_some(), "{change}");
        assert!(
            world.disk.trace().iter().all(|(name, _)| *name != "erase"),
            "{change}"
        );
        if change != "dessin" {
            assert_ne!(asked(&world), before, "{change}");
        }
        // Rien n'a changé depuis : celui-ci vaut.
        erase(&mut world);
        assert_eq!(world.said(), [Notice::Erased("temoin-7f3".into())], "{change}");
        assert_eq!(world.read(T), None, "{change}");
    }
}

/// Une copie que l'on ne sait pas lire est peut-être celle d'un autre schéma : elle reste, et la question le dit.
#[test]
fn une_copie_illisible_reste_et_se_dit() {
    let mut world = listed(&[T]);
    world.open(T);
    world.weather.borrow_mut().files = Some(112);
    world.edit(35.0);
    world.pass(s(10));
    let copies = world.local("reprise");
    assert_eq!(copies.len(), 1);
    let content = world.disk.content(&copies[0]).unwrap();
    world.disk.put(&copies[0], &content[..content.len() - 9]);
    let mut world = restarted(world);
    home(&mut world);
    ask(&mut world, line(T));
    assert!(
        asked(&world).contains("Une copie illisible reste sur ce poste."),
        "{}",
        asked(&world)
    );
    erase(&mut world);
    assert_eq!(world.local("reprise"), copies);
    // Sans elle, rien n'est dit.
    let mut world = listed(&[T]);
    ask(&mut world, line(T));
    assert!(!asked(&world).contains("illisible"));
}

/// Un second nom du même fichier garde son contenu : les deux questions le disent.
#[test]
fn un_second_nom_se_dit() {
    let said = "Ce fichier existe aussi sous un autre nom : son contenu restera.";
    for has_other in [false, true] {
        let mut world = listed(&[T, KEY]);
        if has_other {
            world.disk.second_name(T, "/schemas/second.kyftopo");
            world.disk.second_name(KEY, "/usb/second.kyftopo");
        }
        ask(&mut world, line(T));
        assert_eq!(asked(&world).contains(said), has_other, "{}", asked(&world));
        world.tabs.spare();
        recycle(&mut world, line(KEY));
        assert_eq!(asked(&world).contains(said), has_other, "{}", asked(&world));
        erase(&mut world);
        assert_eq!(world.read(KEY), None);
        assert_eq!(world.read("/usb/second.kyftopo").is_some(), has_other);
    }
}

/// Aucun délai n'est promis : les versions restent, soixante jours après aussi.
#[test]
fn sans_corbeille_les_versions_restent_comme_promis() {
    let mut world = listed(&[KEY]);
    recycle(&mut world, line(KEY));
    assert!(asked(&world).contains("ses versions restent sur ce poste."));
    assert!(!asked(&world).contains("jours"));
    erase(&mut world);
    let kept = world.local("versions");
    world.disk.tick(s(60 * 86_400));
    let mut world = World::on(world.disk.clone());
    home(&mut world);
    world.pass(s(60));
    assert_eq!(world.local("versions"), kept);
}

/// La Corbeille s'est vidée, et un autre fichier y a pris la même place : « Annuler » ne le sort pas, et le dit.
#[test]
fn annuler_ne_rend_jamais_un_autre_fichier() {
    let mut world = listed(&[T]);
    recycle(&mut world, line(T));
    let place = binned(&world)[0].clone();
    world.disk.other_removes(&place);
    world.disk.put(&place, &bytes(small(9)));
    world.said();
    world.tabs.restore(world.now);
    world.pass(s(1));
    let said = world.said();
    assert!(matches!(&said[..], [Notice::NotRestored(..)]), "{said:?}");
    assert_eq!(world.read(T), None);
    assert!(holds(&world, &place, &small(9)));
    let text = file_texts::notice(&said[0]).text.replace('\u{a0}', " ");
    assert_eq!(
        text,
        " n'est plus dans la Corbeille de Windows : il n'est pas revenu."
    );
}

/// Tout ce qu'un schéma peut laisser, puis oui : un autre travail dans une autre fenêtre, des versions, un aperçu, une ligne.
fn about_to_erase(path: &str) -> World {
    let mut world = with_a_leftover(path);
    world.open(path);
    world.edit(20.0);
    world.pass(s(5));
    ask(&mut world, line(path));
    world.said();
    world.disk.restart();
    world
}

/// kyfTopo relancé sur ce disque, et le temps qu'il finisse ce qu'il a à finir.
fn relaunched(disk: FakeDisk) -> World {
    let mut world = World::on(disk);
    world.tabs.seek_leftovers();
    home(&mut world);
    world.pass(s(5));
    world
}

const CUT: &str = "« temoin-7f3 » : l'effacement a été interrompu. Ce que ce poste en garde est toujours là.";

/// L'effacement a été interrompu avant que l'on sache si le fichier était parti : rien n'est perdu, on le dit une seule fois, et la question
/// du fichier parti permet de finir.
fn is_kept_and_said(mut world: World, context: &str) {
    assert_eq!(told(&mut world), [CUT], "{context}");
    assert!(!world.local("versions").is_empty(), "{context}");
    assert_eq!(world.tabs.leftovers().len(), 1, "{context}");
    assert!(is_listed(&world, T), "{context}");
    assert!(world.disk.content(&mark_of(T)).is_none(), "{context}");
    let disk = world.disk.clone();
    drop(world);
    let mut world = relaunched(disk);
    assert_eq!(told(&mut world), [""; 0], "{context}");
    assert!(!world.local("versions").is_empty(), "{context}");
    ask(&mut world, line(T));
    let said = asked(&world);
    assert!(said.starts_with("Le fichier n'est plus à sa place."), "{said}");
    erase(&mut world);
    assert_eq!(world.said(), [Notice::Cleared("temoin-7f3".into())], "{context}");
    assert_eq!(traces(&world), [""; 0], "{context}");
}

/// Le courant se coupe à chaque opération de l'effacement. Au lancement suivant : ou bien le fichier est là, avec tout ce qui est à lui ;
/// ou bien plus rien n'en parle ; ou bien il est parti sans que kyfTopo ait eu le temps de l'écrire, et tout le reste est gardé.
#[test]
fn un_arret_au_milieu_se_finit_au_lancement_suivant() {
    let (mut kept, mut finished, mut unsure) = (0, 0, 0);
    for rank in 0.. {
        let mut world = about_to_erase(T);
        world.disk.crash(When::Before(rank));
        world.tabs.erase(world.now);
        world.pass(s(5));
        if !world.disk.is_dead() {
            assert_eq!(world.said(), [Notice::Erased("temoin-7f3".into())]);
            break;
        }
        for (which, disk) in world.disk.after_reboot().into_iter().enumerate() {
            let context = format!("coupure {rank}, disque {which}");
            let is_there = disk.content(T).is_some();
            let mark = disk.content(&mark_of(T)).unwrap_or_default();
            let is_numbered = !mark.is_empty() && !mark.ends_with(b"null}");
            let mut world = relaunched(disk.clone());
            assert_eq!(world.disk.content(T).is_some(), is_there, "{context}");
            if is_numbered && !is_there {
                unsure += 1;
                is_kept_and_said(world, &context);
                continue;
            }
            assert_eq!(told(&mut world), [""; 0], "{context}");
            if is_there {
                kept += 1;
                assert!(!world.local("versions").is_empty(), "{context}");
                assert_eq!(world.tabs.leftovers().len(), 1, "{context}");
                assert!(is_listed(&world, T), "{context}");
                // Et rien ne se finira plus tard, si le fichier part autrement.
                world.disk.other_removes(T);
                let world = relaunched(world.disk.clone());
                assert!(!world.local("versions").is_empty(), "{context}");
            } else {
                finished += usize::from(disk.names().iter().any(|name| name.starts_with("/local/")));
                assert_eq!(traces(&world), [""; 0], "{context}");
                assert!(world.tabs.leftovers().is_empty(), "{context}");
                assert!(!is_listed(&world, T), "{context}");
            }
        }
    }
    assert!(
        kept > 5 && finished > 5 && unsure > 0,
        "{kept}, {finished} et {unsure}"
    );
}

/// Un fichier est revenu à cette place avant le lancement suivant, ou pendant que kyfTopo tourne : ses versions ne s'effacent pas.
#[test]
fn un_fichier_revenu_garde_ses_versions() {
    for is_running in [false, true] {
        let mut world = with_a_version(T);
        let version = world.local("versions")[0].clone();
        world.disk.hold(&version, true);
        ask(&mut world, line(T));
        world.said();
        erase_held(&mut world);
        assert_eq!(world.said(), [Notice::PartlyErased("temoin-7f3".into(), 1, true)]);
        world.disk.hold(&version, false);
        world.disk.put(T, &bytes(small(4)));
        if is_running {
            world.open(T);
            world.edit(5.0);
            world.pass(s(5));
            world.disk.other_removes(T);
        } else {
            world = relaunched(world.disk.clone());
            world.disk.other_removes(T);
        }
        let world = relaunched(world.disk.clone());
        assert!(world.local("versions").contains(&version), "{is_running}");
    }
}

/// Une marque restée là par erreur ne fait jamais effacer les versions d'un schéma qui part autrement.
#[test]
fn une_vieille_marque_n_efface_rien_de_plus() {
    // L'effacement échoue, et on l'a dit. Puis un autre programme retire le fichier.
    let mut world = with_a_version(T);
    let versions = world.local("versions");
    ask(&mut world, line(T));
    world.said();
    world.disk.hold(T, true);
    erase(&mut world);
    world.pass(s(5));
    assert!(matches!(&world.said()[..], [Notice::NotRemoved(..)]));
    world.disk.hold(T, false);
    world.disk.other_removes(T);
    let world = relaunched(world.disk.clone());
    assert_eq!(world.local("versions"), versions);

    // Une marque qui n'a pas pu partir, puis « Mettre à la Corbeille ».
    let mut world = with_a_version(T);
    let mark = mark_of(T);
    let content = format!(r#"{{"format":1,"path":"{T}","file":null}}"#);
    world.disk.put(&mark, content.as_bytes());
    recycle(&mut world, line(T));
    assert!(matches!(&world.said()[..], [Notice::Recycled(..)]));
    let kept = world.local("versions");
    let world = relaunched(world.disk.clone());
    assert_eq!(world.local("versions"), kept);

    // Une marque qui ne dit pas ce que dit son nom : elle s'en va, sans rien effacer.
    let world = with_a_version(T);
    world.disk.put(
        &mark,
        br#"{"format":1,"path":"/schemas/autre.kyftopo","file":null}"#,
    );
    world.disk.other_removes(T);
    let world = relaunched(world.disk.clone());
    assert_eq!(world.local("versions"), versions);
    assert!(world.disk.content(&mark).is_none());
}

/// Une copie de reprise trouvée après la question, et un onglet que la question reposée rend.
#[test]
fn la_question_reposee_dit_tout_et_rend_l_onglet() {
    let world = with_a_leftover(T);
    let mut world = World::on(world.disk.after_reboot().remove(0));
    home(&mut world);
    ask(&mut world, line(T));
    assert!(!asked(&world).contains("perdu"));
    world.tabs.seek_leftovers();
    world.pass(s(1));
    erase(&mut world);
    assert!(world.read(T).is_some());
    assert!(
        asked(&world).contains("Un travail à reprendre n'est pas dans le fichier : il sera perdu aussi.")
    );

    let mut world = listed(&[T]);
    let work = world.open(T);
    ask(&mut world, line(T));
    world.disk.second_name(T, "/schemas/second.kyftopo");
    erase(&mut world);
    assert!(asked(&world).contains("sous un autre nom"));
    assert!(shown(&world, work) && world.read(T).is_some());
}

/// Ce qui résistait s'efface au lancement suivant. Sur un partage, rien n'est regardé : on ne sait pas si un fichier y est revenu.
#[test]
fn ce_qui_resistait_s_efface_au_lancement_suivant() {
    for path in [T, FAR] {
        let mut world = with_a_version(path);
        let version = world.local("versions")[0].clone();
        world.disk.hold(&version, true);
        ask(&mut world, line(path));
        world.said();
        erase_held(&mut world);
        assert!(matches!(&world.said()[..], [Notice::PartlyErased(_, 1, _)]));
        world.disk.hold(&version, false);
        world.disk.restart();
        let mut world = relaunched(world.disk.clone());
        assert!(world.said().is_empty());
        if path == T {
            assert_eq!(traces(&world), [""; 0]);
            assert!(world.local("versions").is_empty());
        } else {
            assert_eq!(world.local("versions"), [version.as_str()]);
            let trace = world.disk.trace();
            assert!(trace.iter().all(|(_, place)| !place.starts_with("/partage")));
        }
    }
}

/// Les bruits de kyfTopo, comme on les lit.
fn told(world: &mut World) -> Vec<String> {
    let said = world.said().into_iter();
    let said = said.map(|one| file_texts::notice(&one));
    said.map(|one| format!("{}{}", one.name.unwrap_or_default(), one.text).replace('\u{a0}', " "))
        .collect()
}

fn mark_of(path: &str) -> String {
    format!("/local/versions/efface-{}.json", id(path))
}

/// Un autre programme écrit dans le fichier à chaque moment de l'effacement, même juste avant qu'il parte : ce qu'il a écrit reste.
#[test]
fn ce_qui_s_ecrit_juste_avant_l_effacement_reste() {
    for path in [T, FAR] {
        let mut late = 0;
        for rank in 0.. {
            let mut world = with_a_version(path);
            let versions = world.local("versions");
            if path == T {
                ask(&mut world, line(path));
            } else {
                recycle(&mut world, line(path));
            }
            world.said();
            world.disk.restart();
            let written = std::rc::Rc::new(std::cell::Cell::new(false));
            let done = written.clone();
            world.disk.event(When::Before(rank), move |disk| {
                done.set(disk.other_writes(path, &bytes(small(9))));
            });
            erase(&mut world);
            world.pass(s(3));
            let trace = world.disk.trace();
            if trace.len() <= rank {
                break;
            }
            if !written.get() {
                continue;
            }
            let context = format!("{path}, avant {rank} {:?}", trace[rank]);
            assert!(holds(&world, path, &small(9)), "{context}");
            let said = world.said();
            let [Notice::NotRemoved(_, failure)] = &said[..] else {
                panic!("{context} : {said:?}");
            };
            assert!(matches!(failure.cause(), Some(Cause::Changed(_))), "{context}");
            assert!(world.local("versions").starts_with(&versions), "{context}");
            assert!(world.disk.content(&mark_of(path)).is_none(), "{context}");
            late += usize::from(trace[rank].0 == "erase");
        }
        assert_eq!(late, 1, "{path}");
    }
}

/// Tenu un instant par un autre programme, qui y écrit puis le rend : on n'insiste pas pour effacer ce que personne n'a vu.
#[test]
fn un_fichier_ecrit_pendant_que_l_on_insiste_reste() {
    let mut world = with_a_version(T);
    ask(&mut world, line(T));
    world.said();
    world.disk.restart();
    world.disk.event(When::Wait(0), |disk| {
        disk.hold(T, false);
        assert!(disk.other_writes(T, &bytes(small(9))));
    });
    // Seul l'effacement est refusé : le reste ne l'ouvre pas.
    world.disk.hold(T, true);
    erase(&mut world);
    world.pass(s(3));
    assert!(holds(&world, T, &small(9)));
    assert!(
        matches!(&world.said()[..], [Notice::NotRemoved(_, failure)] if matches!(failure.cause(), Some(Cause::Changed(_))))
    );
    let trace = world.disk.trace();
    let tries = trace.iter().filter(|(name, _)| *name == "erase").count();
    assert_eq!(tries, 2, "changé : on ne réessaie pas");
}

/// Coupé après la marque, avant que le fichier parte. Puis l'utilisateur le range ailleurs, sur ce disque ou sur un autre, ou le met
/// lui-même à la Corbeille : rien de ce qui est à lui ne s'efface.
#[test]
fn un_fichier_range_ailleurs_apres_un_arret_garde_ses_versions() {
    // Sur un autre disque, c'est une copie, avec un autre numéro.
    let other = "/autre/plan.kyftopo";
    for place in ["/schemas/range/plan.kyftopo", "/corbeille/$R7.kyftopo", other] {
        let mut seen = 0;
        for rank in 0.. {
            let mut world = about_to_erase(T);
            world.disk.crash(When::Before(rank));
            world.tabs.erase(world.now);
            world.pass(s(5));
            if !world.disk.is_dead() {
                break;
            }
            for disk in world.disk.after_reboot() {
                let is_marked = disk.content(&mark_of(T)).is_some();
                if disk.content(T).is_none() || !is_marked {
                    continue;
                }
                seen += 1;
                if place == other {
                    let content = disk.content(T).unwrap();
                    disk.other_removes(T);
                    disk.put(place, &content);
                } else {
                    disk.other_moves(T, place);
                }
                is_kept_and_said(relaunched(disk.clone()), &format!("{place}, coupure {rank}"));
                assert!(disk.content(place).is_some());
            }
        }
        assert!(seen > 0, "{place}");
    }
}

/// L'effacement échoue, et sa marque ne part pas. Elle ne permet rien : le fichier passé sur un autre disque garde ses versions.
#[test]
fn une_marque_qui_ne_part_pas_n_efface_rien() {
    let mut world = with_a_version(T);
    let versions = world.local("versions");
    ask(&mut world, line(T));
    world.said();
    world.disk.hold(T, true);
    world.disk.restart();
    world
        .disk
        .event(When::Wait(0), |disk| disk.hold(&mark_of(T), true));
    erase(&mut world);
    world.pass(s(5));
    assert_eq!(
        told(&mut world),
        ["« temoin-7f3 » n'a pas été supprimé. Un autre programme tient ce fichier."]
    );
    world.disk.hold(T, false);
    world.disk.hold(&mark_of(T), false);
    world.disk.other_removes(T);
    let mut world = relaunched(world.disk.clone());
    assert_eq!(told(&mut world), [CUT]);
    assert_eq!(world.local("versions"), versions);
}

/// Une version résiste, et une panne tombe à chaque opération : ce qui est promis pour le prochain lancement se fait. Quand la marque n'a
/// pas pu dire que le fichier est parti, rien n'est promis, rien ne s'efface, et le lancement suivant le dit.
#[test]
fn une_panne_de_plus_ne_fait_rien_promettre_a_tort() {
    let (mut promised, mut silent) = (0, 0);
    for lasts in [false, true] {
        for rank in 0.. {
            let mut world = with_a_version(T);
            let version = world.local("versions")[0].clone();
            world.disk.hold(&version, true);
            ask(&mut world, line(T));
            world.said();
            world.disk.restart();
            world.disk.break_down(Some(Breakdown {
                at: rank,
                code: 5,
                lasts,
                done_anyway: false,
            }));
            erase(&mut world);
            world.pass(s(30));
            let is_over = world.disk.operations() <= rank;
            world.disk.break_down(None);
            world.disk.hold(&version, false);
            let context = format!("rang {rank}, durable : {lasts}");
            let said = world.said();
            if let [Notice::PartlyErased(_, _, will_finish)] = said[..] {
                let is_numbered = world.disk.content(&mark_of(T)).unwrap().ends_with(b"]]}");
                let mut world = relaunched(world.disk.clone());
                assert!(!will_finish || !is_numbered, "{context}");
                assert_eq!(world.local("versions").is_empty(), !is_numbered, "{context}");
                let told = told(&mut world);
                assert_eq!(told, vec![CUT; usize::from(is_numbered)], "{context}");
                promised += usize::from(will_finish);
                silent += usize::from(is_numbered);
            } else {
                assert!(
                    matches!(said[..], [Notice::NotRemoved(..)]),
                    "{context} : {said:?}"
                );
                assert_eq!(world.local("versions"), [version.as_str()], "{context}");
            }
            if is_over {
                break;
            }
        }
    }
    assert!(promised > 0 && silent > 0, "{promised} et {silent}");
}

/// Une version résiste : la marque reste, celle que kyfTopo écrit vraiment.
fn with_a_mark(path: &str) -> (World, String) {
    let mut world = with_a_version(path);
    let version = world.local("versions")[0].clone();
    world.disk.hold(&version, true);
    ask(&mut world, line(path));
    world.said();
    erase(&mut world);
    world.disk.hold(&version, false);
    let mark = world.disk.content(&mark_of(path)).unwrap();
    (world, String::from_utf8(mark).unwrap())
}

/// Sur un partage ou une clé, on ne sait pas si le fichier est là : rien ne s'efface, rien n'est dit, et la marque attend.
#[test]
fn dans_le_doute_la_marque_attend() {
    for path in [FAR, KEY] {
        let (world, mark) = with_a_mark(path);
        assert!(mark.ends_with(r#""file":null}"#), "{mark}");
        let versions = world.local("versions");
        let numbered = mark.replace("null}", &format!("[1,{:?}]}}", [7; 16]));
        for mark in [mark, numbered] {
            world.disk.put(&mark_of(path), mark.as_bytes());
            let mut world = relaunched(world.disk.clone());
            assert_eq!(told(&mut world), [""; 0]);
            assert_eq!(world.local("versions"), versions);
            assert_eq!(world.disk.content(&mark_of(path)), Some(mark.into_bytes()));
        }
    }
}

/// Une version plus récente de kyfTopo a pu vouloir dire autre chose : sa marque n'est ni suivie, ni retirée.
#[test]
fn une_marque_d_un_autre_format_attend() {
    let (world, mark) = with_a_mark(T);
    let versions = world.local("versions");
    assert!(mark.contains(r#""format":1"#), "{mark}");
    for other in [
        mark.replace(r#""format":1"#, r#""format":2"#),
        mark.replacen('{', r#"{"only":"preview","#, 1),
        mark.replace(r#""format":1,"#, ""),
        // Sans dire si le fichier est parti.
        mark.replace(r#","file":null"#, ""),
    ] {
        assert_ne!(other, mark);
        world.disk.put(&mark_of(T), other.as_bytes());
        let world = relaunched(world.disk.clone());
        assert_eq!(world.local("versions"), versions, "{other}");
        assert_eq!(world.disk.content(&mark_of(T)), Some(other.into_bytes()));
    }
    // Abîmée, elle ne veut plus rien dire : elle s'en va, sans rien effacer.
    for torn in [&mark[..mark.len() - 3], ""] {
        world.disk.put(&mark_of(T), torn.as_bytes());
        let world = relaunched(world.disk.clone());
        assert_eq!(world.local("versions"), versions);
        assert!(world.disk.content(&mark_of(T)).is_none());
    }
    world.disk.put(&mark_of(T), mark.as_bytes());
    let world = relaunched(world.disk.clone());
    assert_eq!(traces(&world), [""; 0]);
}

/// Le fichier est déjà parti : il ne peut plus s'effacer, mais ce que ce poste en garde, si. La question le dit.
#[test]
fn un_fichier_deja_parti_s_efface_d_ici() {
    for path in [T, FAR] {
        for is_binned in [false, true] {
            let mut world = with_a_version(path);
            let place = "/corbeille/$R7.kyftopo";
            if is_binned {
                world.disk.other_moves(path, place);
            } else {
                world.disk.other_removes(path);
            }
            home(&mut world);
            let doomed = ask(&mut world, line(path));
            let name = doomed.name();
            let asked = file_texts::erase(&doomed);
            assert_eq!(
                asked.title.replace('\u{a0}', " "),
                format!("Effacer ce que ce poste garde de « {name} » ?")
            );
            assert_eq!(
                plain(&asked),
                "Le fichier n'est plus à sa place. Sa version et sa vignette seront effacées de ce poste. Ce sont peut-être les \
                 dernières copies de ce schéma. Ce geste ne s'annule pas. S'il est à la Corbeille ou dans un autre dossier, le \
                 fichier y reste."
            );
            erase(&mut world);
            assert_eq!(
                told(&mut world),
                [format!("« {name} » : ce poste n'en garde plus rien.")]
            );
            assert!(world.local("versions").is_empty() && !is_listed(&world, path));
            assert_eq!(world.disk.content(place).is_some(), is_binned);
            if path == T {
                assert_eq!(traces(&world), [""; 0]);
            }
        }
    }
}

/// Windows protège ce schéma : ce poste n'en garde que la ligne, qui n'est la copie de rien. Son onglet, lui, en est une.
#[test]
fn la_ligne_seule_n_est_pas_une_copie() {
    for is_open in [false, true] {
        let world = World::new();
        world.disk.put(T, &bytes(witness()));
        let dress = FakeDress {
            encrypted: true,
            ..FakeDress::default()
        };
        world.disk.set_dress(T, dress);
        let mut world = World::on(world.disk.clone());
        world.open(T);
        world.pass(s(5));
        if !is_open {
            world = World::on(world.disk.clone());
        }
        world.disk.other_removes(T);
        home(&mut world);
        ask(&mut world, line(T));
        let middle = if is_open {
            " Son onglet sera fermé. Ce sont peut-être les dernières copies de ce schéma."
        } else {
            ""
        };
        assert_eq!(
            asked(&world),
            format!(
                "Le fichier n'est plus à sa place. Sa ligne quittera la liste des schémas récents.{middle} Ce geste ne s'annule pas. \
                 S'il est à la Corbeille ou dans un autre dossier, le fichier y reste."
            )
        );
    }
}

/// Il est revenu depuis la question, ou son dossier ne répond pas : on ne peut plus dire qu'il est parti.
#[test]
fn un_fichier_parti_se_verifie_avant_d_effacer() {
    let mut world = with_a_version(T);
    let content = world.disk.content(T).unwrap();
    world.disk.other_removes(T);
    ask(&mut world, line(T));
    world.disk.put(T, &content);
    world.said();
    erase(&mut world);
    assert!(world.said().is_empty() && world.disk.content(T).is_some());
    assert!(!world.local("versions").is_empty());
    assert!(
        asked(&world).starts_with("Le fichier, sa version"),
        "{}",
        asked(&world)
    );

    let mut world = with_a_version(T);
    world.disk.other_removes(T);
    world.weather.borrow_mut().away = true;
    // Un disque fixe dit sans l'ouvrir que le fichier n'y est pas ; un partage qui ne répond pas ne dit rien.
    let far = "/partage/parti/loin.kyftopo";
    world.disk.put(far, &bytes(small(3)));
    world.weather.borrow_mut().away = false;
    world.open(far);
    world.edit(9.0);
    world.pass(s(5));
    let mut world = World::on(world.disk.clone());
    home(&mut world);
    // Le dossier entier manque : la clé est peut-être débranchée, ou le partage coupé.
    world.disk.other_removes(far);
    world.tabs.ask_erase(line(far), world.now);
    world.pass(s(3));
    assert_eq!(world.tabs.question(world.now), None);
    assert!(matches!(&world.said()[..], [Notice::NotRemoved(..)]));
}

/// Son onglet est encore ouvert : la question dit ce qui serait perdu avec lui.
#[test]
fn un_fichier_parti_et_son_onglet() {
    let mut world = with_a_version(T);
    let work = world.open(T);
    world.disk.other_removes(T);
    world.edit(35.0);
    world.pass(s(8));
    world.said();
    ask(&mut world, Which::Tab(work));
    let said = asked(&world);
    assert!(said.contains("Votre dernier travail sera perdu aussi."), "{said}");
    assert!(said.contains("Son onglet sera fermé."), "{said}");
    world.tabs.spare();
    assert!(shown(&world, work));
    ask(&mut world, Which::Tab(work));
    erase(&mut world);
    assert!(world.tabs.all().is_empty());
    assert_eq!(traces(&world), [""; 0]);
}

/// Coupé au milieu, l'effacement d'un fichier déjà parti se finit aussi.
#[test]
fn un_arret_pendant_l_effacement_d_un_fichier_parti() {
    let mut finished = 0;
    for rank in 0.. {
        let mut world = with_a_version(T);
        world.disk.other_removes(T);
        ask(&mut world, line(T));
        world.disk.restart();
        world.disk.crash(When::Before(rank));
        world.tabs.erase(world.now);
        world.pass(s(5));
        if !world.disk.is_dead() {
            break;
        }
        for disk in world.disk.after_reboot() {
            let is_marked = disk.content(&mark_of(T)).is_some_and(|mark| mark.ends_with(b"}"));
            let world = relaunched(disk);
            if is_marked {
                finished += 1;
                assert_eq!(traces(&world), [""; 0], "coupure {rank}");
            }
        }
    }
    assert!(finished > 3, "{finished}");
}

/// Ce qui a résisté : on ne promet le prochain lancement que s'il y pourra quelque chose.
#[test]
fn ce_qui_reste_ne_promet_que_ce_qui_se_fera() {
    for (path, has_other) in [(T, false), (T, true), (FAR, false), (KEY, false)] {
        let mut world = with_a_version(path);
        if has_other {
            world.disk.second_name(T, "/schemas/second.kyftopo");
        }
        let version = world.local("versions")[0].clone();
        world.disk.hold(&version, true);
        let name = ask(&mut world, line(path)).name();
        world.said();
        erase_held(&mut world);
        let start = format!("« {name} » est effacé, mais une copie gardée par kyfTopo reste sur ce poste.");
        let is_retried = path == T;
        let end = if is_retried {
            " Elle partira au prochain lancement."
        } else {
            ""
        };
        assert_eq!(told(&mut world), [format!("{start}{end}")]);
        world.disk.hold(&version, false);
        let world = relaunched(world.disk.clone());
        assert_eq!(
            world.local("versions").is_empty(),
            is_retried,
            "{path}, {has_other}"
        );
    }
}

/// Un travail de ce schéma, fermé sans avoir atteint son fichier, ou laissé par un autre lancement. « Écarter » vient d'être demandé, et le
/// disque met ce temps à le faire.
fn going_aside(is_left: bool, lasts: Duration) -> World {
    let mut world = if is_left {
        with_a_leftover(T)
    } else {
        let mut world = listed(&[T]);
        let work = world.open(T);
        world.weather.borrow_mut().files = Some(112);
        world.edit(35.0);
        world.pass(s(3));
        world.tabs.close(work, world.now);
        world.pass(s(10));
        world.weather.borrow_mut().files = None;
        world
    };
    world.said();
    world.slow(ms(1), lasts);
    if is_left {
        world.tabs.set_aside(world.tabs.leftovers()[0].id);
    } else {
        let KeptWork::Closed(work) = world.tabs.unsaved()[0].kept else {
            unreachable!()
        };
        world.tabs.set_draft_aside(work);
    }
    world
}

/// « Écarter » finit bientôt : la question l'attend, et compte la version que cela fait.
#[test]
fn la_question_attend_un_travail_qui_s_ecarte() {
    for is_left in [true, false] {
        let mut world = going_aside(is_left, s(2));
        let before = world.local("versions").len();
        world.tabs.ask_erase(line(T), world.now);
        world.pass(s(1));
        assert_eq!(world.tabs.question(world.now), None, "{is_left}");
        world.pass(s(3));
        assert_eq!(world.local("versions").len(), before + 1);
        let Some(Question::Erase(doomed)) = world.tabs.question(world.now) else {
            panic!("pas de question : {is_left}")
        };
        assert_eq!((doomed.versions(), doomed.has_draft()), (before + 1, false));
        world.slow(ms(1), ms(1));
        erase(&mut world);
        world.pass(s(5));
        assert_eq!(world.said(), [Notice::Erased("temoin-7f3".into())]);
        assert_eq!(traces(&world), [""; 0], "{is_left}");
    }
}

/// « Écarter » tarde, ou le disque le refuse après le oui : la question a compté ce travail, sa copie part avec le reste, et il ne revient
/// pas.
#[test]
fn un_travail_qui_s_ecarte_part_avec_le_reste() {
    for is_left in [true, false] {
        for is_refused in [true, false] {
            let what = format!("laissé : {is_left}, refusé : {is_refused}");
            let mut world = going_aside(is_left, s(20));
            // Le disque travaille tout de suite, et répond en retard : sa copie ne peut pas se ranger parmi les versions.
            world.weather.borrow_mut().local = is_refused.then_some(5);
            world.pass(ms(1));
            world.weather.borrow_mut().local = None;
            world.tabs.ask_erase(line(T), world.now);
            world.pass(s(6));
            let Some(Question::Erase(doomed)) = world.tabs.question(world.now) else {
                panic!("pas de question : {what}")
            };
            assert!(doomed.has_draft(), "{what}");
            assert_eq!(doomed.has_unsaved(), !is_left, "{what}");
            world.tabs.erase(world.now);
            world.pass(s(1));
            assert_eq!(world.read(T), None, "{what}");
            world.pass(s(55));
            assert_eq!(world.said(), [Notice::Erased("temoin-7f3".into())], "{what}");
            assert!(world.tabs.unsaved().is_empty(), "{what}");
            assert_eq!(traces(&world), [""; 0], "{what}");
        }
    }
}

/// « Écarter » vient après la question : c'est une version de plus, et le oui ne la comprenait pas. La question se repose.
#[test]
fn un_travail_ecarte_apres_la_question() {
    for is_done in [false, true] {
        let mut world = going_aside(false, s(2));
        world.pass(s(5));
        let work = world.open(T);
        world.weather.borrow_mut().files = Some(112);
        world.edit(50.0);
        world.pass(s(3));
        world.tabs.close(work, world.now);
        world.pass(s(10));
        world.weather.borrow_mut().files = None;
        world.said();
        let first = ask(&mut world, line(T));
        assert!(first.has_unsaved());
        world.tabs.set_draft_aside(work);
        world.pass(if is_done { s(3) } else { ms(1) });
        world.tabs.erase(world.now);
        world.pass(s(10));
        assert!(world.read(T).is_some() && world.said().is_empty());
        let Some(Question::Erase(second)) = world.tabs.question(world.now) else {
            panic!("pas de question")
        };
        assert_eq!(second.versions(), first.versions() + 1);
        world.tabs.erase(world.now);
        world.pass(s(10));
        if !is_done {
            // Tant qu'il s'écartait, la question le disait encore non enregistré.
            world.tabs.erase(world.now);
            world.pass(s(10));
        }
        assert_eq!(world.said(), [Notice::Erased("temoin-7f3".into())]);
        assert_eq!(traces(&world), [""; 0]);
    }
}

/// Mettre à la Corbeille attend aussi : la copie écartée est une version, et les versions restent.
#[test]
fn a_la_corbeille_un_travail_qui_s_ecarte_reste_une_version() {
    for (lasts, is_binned) in [(2, true), (20, false)] {
        let mut world = going_aside(false, s(lasts));
        let before = world.local("versions").len();
        recycle(&mut world, line(T));
        assert!(binned(&world).is_empty(), "{lasts}");
        world.pass(s(30));
        assert_eq!(binned(&world).len(), usize::from(is_binned), "{lasts}");
        assert!(world.local("versions").len() > before, "{lasts}");
        let name = "temoin-7f3".to_owned();
        let said = if is_binned {
            Notice::Recycled(name, false)
        } else {
            Notice::NotRecycled(name, false)
        };
        assert_eq!(world.said(), [said]);
    }
}

/// Une autre place, où le schéma a été rangé hors de kyfTopo.
const NEW: &str = "/schemas/neuf/plan.kyftopo";
const MOVING: &str =
    "« plan » n'a pas été supprimé. Ses versions changent encore de place : réessayez dans un instant.";

/// Les versions de ce fichier-là.
fn versions_of(world: &World, path: &str) -> usize {
    let print = kyf_storage::Fingerprint::of(path.to_lowercase().as_bytes()).to_string();
    world.under(&format!("/local/versions/{}", &print[..16])).len()
}

/// Ce schéma a des versions, et l'accueil dit qu'il n'est plus à sa place. À [`NEW`] : lui, ou un autre.
fn moved_away(is_same: bool) -> World {
    let mut world = with_a_version(T);
    let content = world.disk.content(T).unwrap();
    world.disk.other_removes(T);
    let other = bytes(small(6));
    world.disk.put(NEW, if is_same { &content } else { &other });
    home(&mut world);
    world.said();
    world
}

/// Les versions n'ont pas pu suivre : l'ancienne ligne reste, sans son épingle, et mène à la question qui les efface. Le fichier retrouvé
/// garde tout.
#[test]
fn des_versions_restees_gardent_leur_ligne() {
    for fails in [false, true] {
        let mut world = moved_away(fails);
        world.tabs.pin_recent(id(T), true);
        world.pass(s(1));
        world.weather.borrow_mut().local = fails.then_some(5);
        world.tabs.find_recent(id(T), NEW.into());
        world.pass(s(3));
        world.weather.borrow_mut().local = None;
        assert_eq!(
            world.said(),
            [Notice::VersionsStayed("plan".into(), false, id(T))]
        );
        for is_relaunched in [false, true] {
            if is_relaunched {
                world = relaunched(world.disk.clone());
            }
            home(&mut world);
            let recents = world.tabs.recents();
            assert!(recents.is_surely_missing(id(T)), "{fails} {is_relaunched}");
            if !fails {
                let pins = [T, NEW].map(|path| recents.get(id(path)).unwrap().is_pinned);
                assert_eq!(pins, [false, true], "{is_relaunched}");
            }
        }
        let content = world.disk.content(NEW);
        let doomed = ask(&mut world, line(T));
        assert!(doomed.is_gone() && doomed.versions() == 1);
        erase(&mut world);
        assert_eq!(world.said(), [Notice::Cleared("temoin-7f3".into())]);
        assert_eq!(versions_of(&world, T), 0);
        assert!(!is_listed(&world, T));
        assert_eq!(world.disk.content(NEW), content);
    }
}

/// La liste demandée juste avant le oui répond après lui, avec la ligne : elle ne revient pas.
#[test]
fn une_liste_en_retard_ne_rend_pas_la_ligne_effacee() {
    for is_gone in [false, true] {
        let mut world = with_a_version(T);
        if is_gone {
            world.disk.other_removes(T);
            home(&mut world);
        }
        ask(&mut world, line(T));
        world.is_shelf_mute = true;
        world.tabs.seek_recents();
        erase(&mut world);
        assert!(!is_listed(&world, T), "{is_gone}");
        world.is_shelf_mute = false;
        world.pass(s(1));
        assert!(!is_listed(&world, T), "{is_gone}");
        // Un nouveau fichier à cette place a sa ligne.
        world.disk.put(T, &bytes(small(3)));
        world.open(T);
        home(&mut world);
        assert!(is_listed(&world, T), "{is_gone}");
    }
}

/// Le courant se coupe pendant que l'accueil retrouve le fichier : tant que des versions sont à l'ancienne place, une ligne y mène.
#[test]
fn un_arret_pendant_que_les_versions_suivent_garde_la_ligne() {
    for is_same in [true, false] {
        let mut left = 0;
        for rank in 0.. {
            let mut world = moved_away(is_same);
            world.disk.restart();
            world.disk.crash(When::Before(rank));
            world.tabs.find_recent(id(T), NEW.into());
            world.pass(s(5));
            if !world.disk.is_dead() {
                break;
            }
            for disk in world.disk.after_reboot() {
                let world = relaunched(disk);
                assert!(versions_of(&world, T) + versions_of(&world, NEW) > 0, "{rank}");
                if versions_of(&world, T) > 0 {
                    left += 1;
                    assert!(is_listed(&world, T), "{is_same}, coupure {rank}");
                }
            }
        }
        assert!(left > 0);
    }
}

/// Une panne qui dure, à chaque opération : un dossier de versions illisible n'est pas vide. Dans le doute, la ligne reste.
#[test]
fn une_panne_pendant_que_les_versions_suivent_garde_la_ligne() {
    let mut left = 0;
    for rank in 0.. {
        let mut world = moved_away(true);
        world.disk.restart();
        world.disk.break_down(Some(Breakdown {
            at: rank,
            code: 5,
            lasts: true,
            done_anyway: false,
        }));
        world.tabs.find_recent(id(T), NEW.into());
        world.pass(s(15));
        let is_over = world.disk.operations() <= rank;
        world.disk.break_down(None);
        let world = relaunched(world.disk.clone());
        if versions_of(&world, T) > 0 {
            left += 1;
            assert!(is_listed(&world, T), "panne {rank}");
        }
        if is_over {
            break;
        }
    }
    assert!(left > 0);
}

/// Une faute du programme pendant que les versions suivent, ou un poste où rien n'est gardé : une réponse vient quand même, sinon plus rien
/// de ces deux fichiers ne s'effacerait.
#[test]
fn des_versions_en_route_ont_toujours_une_reponse() {
    let job = ShelfJob::Move {
        work: Work::start(),
        old: T.into(),
        new: NEW.into(),
        proof: Proof::Given(None),
        was_open: false,
    };
    let Some(ShelfReply::Moved(moved)) = job.nowhere() else {
        panic!("pas de réponse")
    };
    assert_eq!((moved.old, moved.new), (id(T), id(NEW)));
    assert!(!moved.has_stayed && moved.lines.is_none());
}

/// Un schéma neuf prend l'ancien nom : kyfTopo ne reconnaît un schéma que par sa place, et lui montre les versions restées là. Sa question
/// les compte avec les siennes.
#[test]
fn un_schema_neuf_a_l_ancien_nom_en_recoit_les_versions() {
    let mut world = moved_away(false);
    world.tabs.find_recent(id(T), NEW.into());
    world.pass(s(3));
    world.disk.put(T, &bytes(small(9)));
    world.open(T);
    world.pass(s(3));
    home(&mut world);
    assert!(is_listed(&world, T) && !world.tabs.recents().is_surely_missing(id(T)));
    let doomed = ask(&mut world, line(T));
    assert!(!doomed.is_gone());
    assert_eq!(doomed.versions(), 1);
}

/// Les versions du fichier retrouvé sont encore en route : la question les attend, et les compte. Elles tardent trop : rien ne s'efface,
/// et on le dit.
#[test]
fn la_question_attend_les_versions_en_route() {
    for is_late in [false, true] {
        let mut world = moved_away(true);
        world.is_shelf_mute = true;
        world.tabs.find_recent(id(T), NEW.into());
        world.pass(s(3));
        let work = world.shown();
        for which in [Which::Tab(work), line(T)] {
            world.tabs.ask_erase(which, world.now);
        }
        world.pass(s(4));
        assert_eq!(world.tabs.question(world.now), None);
        assert!(world.said().is_empty());
        if is_late {
            world.pass(s(2));
            assert_eq!(world.tabs.question(world.now), None);
            let old = MOVING.replace("plan", "temoin-7f3");
            assert_eq!(told(&mut world), [MOVING, &old]);
            world.is_shelf_mute = false;
            world.pass(s(1));
            world.tabs.ask_erase(Which::Tab(work), world.now);
        }
        world.is_shelf_mute = false;
        world.pass(s(1));
        assert!(asked(&world).contains("sa version"), "{}", asked(&world));
        erase(&mut world);
        assert_eq!(world.said(), [Notice::Erased("plan".into())]);
        assert_eq!((versions_of(&world, T), versions_of(&world, NEW)), (0, 0));
        assert_eq!(world.disk.content(NEW), None);
    }
}

/// Le oui vient pendant que des versions arrivent : la question ne les disait pas. Elle se repose, et les compte.
#[test]
fn un_oui_ne_vaut_pas_pour_des_versions_venues_depuis() {
    for is_there in [false, true] {
        let mut world = moved_away(true);
        let work = world.open(NEW);
        let first = ask(&mut world, Which::Tab(work));
        assert_eq!(first.versions(), 0);
        world.is_shelf_mute = true;
        world.tabs.find_recent(id(T), NEW.into());
        world.pass(s(1));
        world.is_shelf_mute = !is_there;
        world.pass(s(1));
        world.said();
        erase(&mut world);
        world.pass(s(2));
        world.is_shelf_mute = false;
        world.pass(s(1));
        assert!(world.disk.content(NEW).is_some(), "{is_there}");
        let Some(Question::Erase(second)) = world.tabs.question(world.now) else {
            panic!("pas de question : {is_there}")
        };
        assert_eq!(second.versions(), 1, "{is_there}");
        assert!(!is_listed(&world, T), "elles ont suivi, et sa ligne aussi");
        erase(&mut world);
        assert_eq!(world.said(), [Notice::Erased("plan".into())]);
        assert_eq!(versions_of(&world, NEW), 0);
    }
}

/// Mettre à la Corbeille n'efface aucune version : cela les attend un peu, puis se fait.
#[test]
fn a_la_corbeille_des_versions_en_route_ne_se_perdent_pas() {
    for is_late in [false, true] {
        let mut world = moved_away(true);
        world.is_shelf_mute = true;
        world.tabs.find_recent(id(T), NEW.into());
        world.pass(s(3));
        let work = world.shown();
        world.said();
        recycle(&mut world, Which::Tab(work));
        assert!(binned(&world).is_empty());
        world.pass(if is_late { s(5) } else { s(1) });
        world.is_shelf_mute = false;
        world.pass(s(3));
        assert_eq!(world.said(), [Notice::Recycled("plan".into(), true)]);
        assert_eq!(binned(&world).len(), 1);
        home(&mut world);
        let left = (versions_of(&world, T), versions_of(&world, NEW));
        assert_eq!(left, if is_late { (1, 1) } else { (0, 2) });
        assert_eq!(is_listed(&world, T), is_late);
    }
}

/// Un autre lecteur amovible a pu prendre la même lettre : que le fichier n'y soit pas ne dit rien. Rien ne s'efface.
#[test]
fn un_lecteur_amovible_ne_prouve_jamais_qu_un_fichier_est_parti() {
    let mut world = with_a_version(KEY);
    let content = world.disk.content(KEY).unwrap();
    let doomed = ask(&mut world, line(KEY));
    let name = doomed.name();
    world.tabs.spare();
    world.disk.other_removes(KEY);
    world.tabs.ask_erase(line(KEY), world.now);
    world.pass(s(3));
    assert_eq!(world.tabs.question(world.now), None);
    let expected = format!("« {name} » n'a pas été supprimé. Le fichier n'est plus à sa place.");
    assert_eq!(told(&mut world), [expected.as_str()]);
    // Parti après la question : le oui ne vaut plus.
    world.disk.put(KEY, &content);
    ask(&mut world, line(KEY));
    world.disk.other_removes(KEY);
    erase(&mut world);
    world.pass(s(3));
    assert_eq!(world.tabs.question(world.now), None);
    assert_eq!(told(&mut world), [expected]);
    assert_eq!(world.local("versions").len(), 1);
    assert!(is_listed(&world, KEY));
}

/// Coupé après le départ du fichier, sur une place qui ne prouve rien : c'est kyfTopo qui l'a effacé, et sa marque le dit. La question du
/// fichier parti permet de finir, même si la clé n'est plus là.
#[test]
fn un_effacement_coupe_se_finit_sur_une_cle() {
    for path in [KEY, FAR] {
        let mut finished = 0;
        for rank in 0.. {
            let mut world = about_to_erase(path);
            world.disk.crash(When::Before(rank));
            world.tabs.erase(world.now);
            world.pass(s(5));
            if !world.disk.is_dead() {
                break;
            }
            for disk in world.disk.after_reboot() {
                let mark = disk.content(&mark_of(path)).unwrap_or_default();
                if disk.content(path).is_some() || !mark.ends_with(b"null}") {
                    continue;
                }
                let mut world = relaunched(disk);
                if !is_listed(&world, path) {
                    continue;
                }
                finished += 1;
                assert!(ask(&mut world, line(path)).is_gone(), "{path}, coupure {rank}");
                erase(&mut world);
                world.pass(s(3));
                assert!(
                    matches!(&world.said()[..], [Notice::Cleared(_)]),
                    "{path}, {rank}"
                );
                assert_eq!(traces(&world), Vec::<String>::new(), "{path}, {rank}");
            }
        }
        assert!(finished > 5, "{path} : {finished}");
    }
}

/// La marque dit que kyfTopo a effacé ce fichier. Un fichier à cette place passe avant ; une marque qui porte encore un numéro ne dit rien.
#[test]
fn sur_une_cle_seule_une_marque_sans_numero_prouve_le_depart() {
    let numbered = format!("[1,{:?}]", [7; 16]);
    // La dernière est d'une autre version de kyfTopo, l'avant-dernière d'un autre fichier.
    for (format, path, file, is_there, is_gone) in [
        (1, KEY, "null", false, true),
        (1, KEY, "null", true, false),
        (1, KEY, &numbered, false, false),
        (1, FAR, "null", false, false),
        (2, KEY, "null", false, false),
    ] {
        let mut world = with_a_version(KEY);
        let mark = format!(r#"{{"format":{format},"path":"{path}","file":{file}}}"#);
        world.disk.put(&mark_of(KEY), mark.as_bytes());
        if !is_there {
            world.disk.other_removes(KEY);
        }
        world.tabs.ask_erase(line(KEY), world.now);
        world.pass(s(3));
        let what = format!("{mark} {is_there}");
        match world.tabs.question(world.now) {
            Some(Question::Erase(doomed)) => assert_eq!(doomed.is_gone(), is_gone, "{what}"),
            other => assert!(other.is_none() && !is_gone && !is_there, "{what}"),
        }
        assert_eq!(world.local("versions").len(), 1, "{what}");
    }
}

/// Celui qu'on retrouve était épinglé, l'ancienne ligne non : il le reste.
#[test]
fn retrouver_un_fichier_epingle_le_laisse_epingle() {
    let mut world = with_a_version(NEW);
    world.tabs.pin_recent(id(NEW), true);
    world.pass(s(1));
    world.disk.put(T, &bytes(witness()));
    let work = world.open(T);
    world.pass(s(1));
    let content = world.disk.content(T).unwrap();
    world.disk.other_removes(T);
    world.disk.put(NEW, &content);
    world.pass(s(20));
    world.tabs.find(work, NEW.into());
    world.pass(s(5));
    home(&mut world);
    assert!(!is_listed(&world, T));
    assert!(
        world
            .tabs
            .recents()
            .get(id(NEW))
            .is_some_and(|line| line.is_pinned)
    );
}

/// La clé débranchée, le partage coupé : la marque sans numéro suffit encore, et tout s'en va.
#[test]
fn une_cle_debranchee_n_empeche_pas_de_finir() {
    for path in [
        "/usb/partie/temoin-7f3.kyftopo",
        "/partage/parti/temoin-7f3.kyftopo",
    ] {
        let mut world = with_a_version(path);
        world.disk.other_removes(path);
        let mark = format!(r#"{{"format":1,"path":"{path}","file":null}}"#);
        world.disk.put(&mark_of(path), mark.as_bytes());
        assert!(ask(&mut world, line(path)).is_gone(), "{path}");
        erase(&mut world);
        world.pass(s(3));
        assert!(matches!(&world.said()[..], [Notice::Cleared(_)]), "{path}");
        assert_eq!(traces(&world), Vec::<String>::new(), "{path}");
    }
}

/// Le fichier est revenu, mais le système refuse de le montrer : un refus n'est pas une absence.
#[test]
fn un_refus_ne_prouve_pas_le_depart() {
    let mut refused = 0;
    for path in [KEY, FAR] {
        for rank in 0..12 {
            let mut world = with_a_version(path);
            let mark = format!(r#"{{"format":1,"path":"{path}","file":null}}"#);
            world.disk.put(&mark_of(path), mark.as_bytes());
            world.disk.break_down(Some(Breakdown {
                at: world.disk.operations() + rank,
                code: 5,
                lasts: true,
                done_anyway: false,
            }));
            world.tabs.ask_erase(line(path), world.now);
            world.pass(s(3));
            match world.tabs.question(world.now) {
                Some(Question::Erase(doomed)) => assert!(!doomed.is_gone(), "{path}, {rank}"),
                other => refused += usize::from(other.is_none()),
            }
        }
    }
    assert!(refused > 0);
}

/// Retrouvé depuis son onglet, comme depuis l'accueil : l'ancienne ligne donne son épingle, et ne reste que si des versions y sont encore.
#[test]
fn retrouve_depuis_l_onglet_l_ancienne_ligne_suit() {
    for choice in [
        None,
        Some(Choice::Mine),
        Some(Choice::Theirs),
        Some(Choice::Beside),
    ] {
        for is_taken in [false, true] {
            let what = format!("{choice:?} {is_taken}");
            let mut world = if is_taken {
                with_a_version(NEW)
            } else {
                World::new()
            };
            world.disk.put(T, &bytes(witness()));
            let work = world.open(T);
            world.edit(20.0);
            world.pass(s(5));
            world.tabs.pin_recent(id(T), true);
            world.pass(s(1));
            let content = world.disk.content(T).unwrap();
            world.disk.other_removes(T);
            let other = bytes(small(6));
            let there = if choice.is_none() { &content } else { &other };
            world.disk.put(NEW, there);
            world.pass(s(20));
            world.tabs.find(work, NEW.into());
            world.pass(s(5));
            if let Some(choice) = choice {
                world.tabs.choose(work, choice, world.now);
                world.pass(s(5));
            }
            home(&mut world);
            let has_moved = choice != Some(Choice::Beside);
            let stays = !has_moved || is_taken;
            assert_eq!(versions_of(&world, T) > 0, stays, "{what}");
            let pin = |path| world.tabs.recents().get(id(path)).map(|line| line.is_pinned);
            assert_eq!(pin(T), stays.then_some(!has_moved), "{what}");
            if has_moved {
                assert_eq!(pin(NEW), Some(true), "{what}");
            }
        }
    }
}

/// Ouvre, puis ferme, assez d'autres schémas pour remplir la liste.
fn fill(world: &mut World) {
    for rank in 0..32 {
        let path = format!("/schemas/f{rank}.kyftopo");
        world.disk.put(&path, &bytes(small(rank)));
        let work = world.open(&path);
        world.pass(s(1));
        world.tabs.close(work, world.now);
        world.pass(s(1));
    }
    home(world);
}

/// La liste est pleine : la ligne qui mène à des versions restées ne prend la place d'aucune autre, et n'en sort pas.
#[test]
fn une_liste_pleine_garde_les_lignes_des_versions_restees() {
    let mut world = moved_away(false);
    world.tabs.find_recent(id(T), NEW.into());
    world.pass(s(3));
    fill(&mut world);
    for is_relaunched in [false, true] {
        if is_relaunched {
            world = relaunched(world.disk.clone());
        }
        assert!(is_listed(&world, T), "{is_relaunched}");
        assert!(!is_listed(&world, NEW), "{is_relaunched}");
        assert_eq!(world.tabs.recents().search("").len(), MAX_RECENTS + 1);
    }
    assert!(ask(&mut world, line(T)).is_gone());
    erase(&mut world);
    assert_eq!(versions_of(&world, T), 0);
    assert!(!is_listed(&world, T));
}

/// Son onglet est resté ouvert, et sa ligne était déjà sortie d'une liste pleine : elle revient avec les versions restées, et seulement
/// s'il en reste.
#[test]
fn une_ligne_sortie_revient_si_des_versions_restent() {
    for is_taken in [true, false] {
        let mut world = if is_taken {
            with_a_version(NEW)
        } else {
            World::new()
        };
        world.disk.put(T, &bytes(witness()));
        let work = world.open(T);
        world.edit(20.0);
        world.pass(s(5));
        fill(&mut world);
        assert!(!is_listed(&world, T));
        let content = world.disk.content(T).unwrap();
        world.disk.other_removes(T);
        world.disk.put(NEW, &content);
        world.pass(s(20));
        world.tabs.find(work, NEW.into());
        world.pass(s(5));
        let mut world = relaunched(world.disk.clone());
        home(&mut world);
        assert_eq!(versions_of(&world, T) > 0, is_taken);
        assert_eq!(is_listed(&world, T), is_taken);
        assert!(is_listed(&world, NEW));
        if is_taken {
            assert!(world.tabs.recents().is_surely_missing(id(T)));
            ask(&mut world, line(T));
            erase(&mut world);
            assert_eq!(versions_of(&world, T), 0);
        }
    }
}

/// Ces lignes ont leur propre limite. Un schéma revenu à cette place y redevient comme les autres.
#[test]
fn les_lignes_des_versions_restees_sont_bornees() {
    let mut world = World::new();
    let lines: Vec<String> = (0..80)
        .map(|rank| {
            let stays = rank < 40;
            format!(r#"{{"path":"/schemas/l{rank}.kyftopo","seen":{rank},"stays":{stays}}}"#)
        })
        .collect();
    world
        .disk
        .put(LIST, format!(r#"{{"recents":[{}]}}"#, lines.join(",")).as_bytes());
    world.disk.tick(s(10));
    world.disk.put("/schemas/l39.kyftopo", &bytes(small(3)));
    world.open("/schemas/l39.kyftopo");
    world.pass(s(3));
    home(&mut world);
    let listed: Vec<bool> = (0..80)
        .map(|rank| is_listed(&world, &format!("/schemas/l{rank}.kyftopo")))
        .collect();
    let count = |range: std::ops::Range<usize>| listed[range].iter().filter(|is| **is).count();
    // Trente de chaque, et la dernière des versions restées vient de passer chez les autres.
    assert_eq!((count(0..39), count(39..80)), (MAX_RECENTS - 1, MAX_RECENTS));
    assert!(listed[39] && listed[38] && !listed[9]);
}
