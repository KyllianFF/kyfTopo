//! Ajouter, copier, coller, dupliquer : la partie 3 de la spécification du lot.

use crate::{Bench, document, ids, trio};
use kyf_app::catalog::{self, DeviceKind};
use kyf_app::clipboard::Clipboard;
use kyf_app::session::Session;
use kyf_app::shortcuts::{Action, Key, Mods};
use kyf_app::tabs::Tabs;
use kyf_app::tools::{Button, Cursor, Effect, Input, Tool};
use kyf_model::{
    Device, DeviceDetails, Document, Interface, MAX_ALL_INTERFACES, MAX_INTERFACES, ObjectId, noted,
};
use kyf_scene::Point;

fn kind(key: &str) -> &'static DeviceKind {
    catalog::find(key).unwrap()
}

fn empty() -> Document {
    document(Vec::new(), Vec::new())
}

/// Les noms des équipements choisis.
fn names(session: &Session) -> Vec<String> {
    let chosen = session.selection().iter();
    let devices = chosen.filter_map(|id| session.document().device(id));
    devices.map(|device| device.name.clone()).collect()
}

fn said(effect: &Effect) -> String {
    match effect {
        Effect::Say(notice) | Effect::Copied { notice, .. } => notice.to_string(),
        _ => format!("{effect:?}"),
    }
}

#[test]
fn une_tuile_armee_suit_le_pointeur_s_aligne_et_se_pose_au_clic() {
    let mut bench = Bench::new(trio(), 1.0);
    assert!(bench.tools.arm(kind("imprimante"), &mut bench.session));
    // Tant que le pointeur n'est pas sur le plan, rien ne se voit.
    assert!(bench.tools.preview().is_none());
    // À 7 pixels de la verticale de B, et loin de tout en hauteur : la grille.
    bench.move_to(407.0, 293.0);
    let (_, at) = bench.tools.preview().unwrap();
    assert_eq!((at.x, at.y), (400.0, 300.0));
    let guides: Vec<_> = bench.tools.guides().collect();
    assert_eq!(guides, [(at, Point::new(400.0, 130.0))]);
    // Alt coupe l'aimant et la grille.
    bench.mods = Mods::ALT;
    bench.tick(0.0);
    let (_, at) = bench.tools.preview().unwrap();
    assert_eq!((at.x, at.y), (407.0, 293.0));
    assert_eq!(bench.tools.guides().count(), 0);
    bench.mods = Mods::NONE;
    bench.click(407.0, 293.0);
    assert_eq!(bench.places()[3], (400.0, 300.0));
    assert_eq!(names(&bench.session), ["IMP 1"]);
    // Une fois : le clic suivant choisit.
    assert!(bench.tools.preview().is_none() && bench.tools.placing().is_none());
    bench.click(0.0, 0.0);
    assert_eq!(bench.chosen(), ["a"]);
    assert_eq!(bench.steps(), 1);
}

#[test]
fn une_tuile_visee_sur_un_equipement_se_pose_a_cote() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.tools.arm(kind("nas"), &mut bench.session);
    bench.move_to(0.0, 0.0);
    // L'aperçu s'écarte avant le clic, et rien ne dit qu'il s'aligne.
    let (_, at) = bench.tools.preview().unwrap();
    assert!(at.x.abs().max(at.y.abs()) >= 60.0, "{at:?}");
    assert_eq!(bench.tools.guides().count(), 0);
    bench.click(0.0, 0.0);
    assert_eq!(bench.places()[3], (at.x, at.y));
    assert_eq!(bench.places()[0], (0.0, 0.0));
}

#[test]
fn on_renonce_a_une_tuile() {
    let mut bench = Bench::new(trio(), 1.0);
    let before = bench.session.document().clone();
    // Échap, tuile armée, puis pendant le clic.
    bench.tools.arm(kind("nas"), &mut bench.session);
    assert_eq!(bench.key(Mods::NONE, Key::Escape), Effect::Taken);
    bench.click(300.0, 300.0);
    bench.tools.arm(kind("nas"), &mut bench.session);
    bench.press(300.0, 300.0);
    assert_eq!(bench.key(Mods::NONE, Key::Escape), Effect::Taken);
    bench.release(300.0, 300.0);
    // La même tuile une seconde fois ; un autre outil.
    assert!(
        bench.tools.arm(kind("nas"), &mut bench.session) && !bench.tools.arm(kind("nas"), &mut bench.session)
    );
    bench.click(300.0, 300.0);
    bench.tools.arm(kind("nas"), &mut bench.session);
    bench.key(Mods::NONE, Key::Char('v'));
    bench.click(300.0, 300.0);
    assert_eq!(bench.session.document(), &before);
    // Une autre fenêtre passe devant : une tuile armée le reste.
    bench.tools.arm(kind("nas"), &mut bench.session);
    bench.give(Input::FocusLost);
    assert!(bench.tools.placing().is_some());
}

#[test]
fn une_tuile_glissee_se_pose_ou_on_la_lache_sauf_sur_une_barre() {
    let mut bench = Bench::new(trio(), 1.0);
    let before = bench.session.document().clone();
    let carry = |bench: &mut Bench| {
        bench.tools.carry(kind("nas"), &mut bench.session);
        bench.buttons.primary = true;
        bench.tick(0.0);
        assert!(bench.tools.preview().is_none());
        bench.move_to(303.0, 298.0);
        assert!(bench.tools.preview().is_some());
    };
    carry(&mut bench);
    bench.give(Input::Leave);
    assert!(bench.tools.preview().is_none());
    bench.release(303.0, 298.0);
    assert_eq!(bench.session.document(), &before);
    carry(&mut bench);
    assert_eq!(bench.key(Mods::NONE, Key::Escape), Effect::Taken);
    bench.release(303.0, 298.0);
    carry(&mut bench);
    bench.give(Input::FocusLost);
    bench.release(303.0, 298.0);
    assert_eq!(bench.session.document(), &before);
    assert!(bench.tools.placing().is_none());
    carry(&mut bench);
    bench.release(303.0, 298.0);
    assert_eq!(bench.places()[3], (300.0, 300.0));
    assert!(bench.tools.placing().is_none());
}

/// Critères 1 et 2.
#[test]
fn les_52_types_se_posent_avec_leur_nom() {
    let mut bench = Bench::new(empty(), 1.0);
    for (rank, kind) in catalog::all().iter().enumerate() {
        bench.tools.arm(kind, &mut bench.session);
        bench.click(200.0, -100.0);
        let device = &bench.session.document().devices()[rank];
        assert_eq!(*device.kind, *kind.key);
        assert!(device.name.starts_with(kind.prefix));
        assert_eq!(device.interfaces.len(), kind.port_count());
        assert_eq!(bench.session.selected().unwrap().id, device.id);
    }
    assert_eq!(bench.steps(), 52);
}

/// Critère 6.
#[test]
fn sans_pointeur_chacun_trouve_sa_place() {
    let mut bench = Bench::new(empty(), 1.0);
    let effect = bench.tools.pose(kind("switch"), None, &mut bench.session);
    assert_eq!(said(&effect), "Switch administrable posé sur le plan : SW 1.");
    assert_eq!(bench.places(), [(0.0, 0.0)]);
    for _ in 0..9 {
        bench.tools.pose(kind("switch"), None, &mut bench.session);
    }
    let places = bench.places();
    assert_eq!(places.len(), 10);
    for (rank, one) in places.iter().enumerate() {
        let others = &places[rank + 1..];
        assert!(
            others
                .iter()
                .all(|two| (one.0 - two.0).abs() >= 100.0 || (one.1 - two.1).abs() >= 90.0)
        );
    }
    assert_eq!(bench.steps(), 10);
}

/// Critère 4, et les touches S et F.
#[test]
fn les_touches_posent_sous_le_pointeur() {
    let mut bench = Bench::new(empty(), 1.0);
    bench.move_to(133.0, -47.0);
    let Effect::Insert(Some(here)) = bench.key(Mods::NONE, Key::Char('/')) else {
        panic!("la ligne ne s'ouvre pas")
    };
    assert_eq!((here.plan.x, here.plan.y), (140.0, -40.0));
    assert_eq!(here.screen, bench.screen(133.0, -47.0));
    assert_eq!(bench.key(Mods::NONE, Key::Char('s')), Effect::None);
    assert_eq!(bench.places(), [(140.0, -40.0)]);
    // Le switch posé est choisi : ni S ni F ne font plus rien.
    bench.key(Mods::NONE, Key::Char('f'));
    assert_eq!(bench.places().len(), 1);
    bench.select("");
    bench.move_to(300.0, 0.0);
    bench.key(Mods::NONE, Key::Char('f'));
    assert_eq!(names(&bench.session), ["FW 1"]);
    // Le pointeur est sur une barre : au milieu, et on le dit.
    bench.select("");
    bench.give(Input::Leave);
    assert_eq!(bench.key(Mods::NONE, Key::Char('/')), Effect::Insert(None));
    let effect = bench.key(Mods::NONE, Key::Char('s'));
    assert_eq!(said(&effect), "Switch administrable posé sur le plan : SW 2.");
}

/// Annuler puis Suppr ne vise jamais autre chose.
#[test]
fn apres_un_ajout_annule_rien_n_est_choisi() {
    let mut bench = Bench::new(trio(), 1.0);
    let before = bench.session.document().clone();
    let acts: [fn(&mut Bench); 3] = [
        |bench| {
            bench.tools.arm(kind("nas"), &mut bench.session);
            bench.click(300.0, 300.0);
        },
        |bench| {
            bench.select("a");
            assert_eq!(
                said(&bench.act(Action::Copy)),
                "Copié (1) : Ctrl+V pour coller, ici ou dans un autre schéma."
            );
            assert_eq!(said(&bench.act(Action::Paste)), "Collé.");
        },
        |bench| {
            bench.select("a b");
            assert_eq!(said(&bench.act(Action::Duplicate)), "Dupliqué.");
        },
    ];
    for (rank, act) in acts.into_iter().enumerate() {
        // Avec ou sans le plan du changement.
        for settled in [false, true] {
            act(&mut bench);
            let arrived = [1, 1, 2][rank];
            assert_eq!(bench.session.selection().len(), arrived);
            assert!(
                bench
                    .session
                    .selection()
                    .iter()
                    .all(|id| before.rank(id).is_none())
            );
            assert_eq!(bench.session.arriving().count(), arrived);
            if settled {
                bench.settle();
                assert_eq!(bench.session.arriving().count(), 0);
            }
            bench.key(Mods::CTRL, Key::Char('z'));
            assert!(bench.chosen().is_empty());
            assert_eq!(bench.key(Mods::NONE, Key::Delete), Effect::None);
            assert_eq!(bench.session.document(), &before);
            bench.settle();
            // Rétablir ne choisit pas non plus.
            bench.key(Mods::CTRL, Key::Char('y'));
            assert!(bench.chosen().is_empty());
            bench.key(Mods::CTRL, Key::Char('z'));
            bench.settle();
        }
    }
}

/// Critères 7 et 8.
#[test]
fn coller_dit_les_numeros_que_la_copie_n_a_pas() {
    let note = |own: DeviceDetails| {
        let mut devices = trio().devices().to_vec();
        devices[0].details = noted(own);
        document(devices, trio().links().to_vec())
    };
    let text = || "RES-1".to_owned();
    let some = [
        (DeviceDetails::default(), ""),
        (
            DeviceDetails {
                vendor: text(),
                room: text(),
                ..DeviceDetails::default()
            },
            "",
        ),
        (
            DeviceDetails {
                hostname: text(),
                ..DeviceDetails::default()
            },
            ", sans nom d'hôte",
        ),
        (
            DeviceDetails {
                serial: text(),
                asset_tag: text(),
                hostname: text(),
                ..DeviceDetails::default()
            },
            ", sans numéro de série, numéro d'inventaire ni nom d'hôte",
        ),
    ];
    for (own, without) in some {
        let mut bench = Bench::new(note(own), 1.0);
        bench.select("a");
        bench.act(Action::Copy);
        // Les originaux peuvent changer entre-temps : la phrase parle de la copie.
        assert_eq!(said(&bench.act(Action::Paste)), format!("Collé{without}."));
        assert_eq!(said(&bench.act(Action::Paste)), format!("Collé{without}."));
        bench.select("a");
        assert_eq!(said(&bench.act(Action::Duplicate)), format!("Dupliqué{without}."));
        // Un autre équipement n'a rien perdu.
        bench.select("b");
        assert_eq!(said(&bench.act(Action::Duplicate)), "Dupliqué.");
    }
}

#[test]
fn copier_coller_garde_les_cables_et_se_decale() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a b");
    let Effect::Copied { text, .. } = bench.key(Mods::CTRL, Key::Char('c')) else {
        panic!("rien n'est copié")
    };
    assert_eq!(text, "A\r\nB");
    // L'original peut partir.
    bench.key(Mods::NONE, Key::Delete);
    // Le premier au milieu ; le suivant un peu plus loin, et sans recouvrir le premier.
    for (rank, by) in [(0.0, 0.0), (28.0, 108.0)].into_iter().enumerate() {
        bench.key(Mods::CTRL, Key::Char('v'));
        let added = &bench.places()[1 + 2 * rank..];
        assert_eq!(
            added,
            [(-200.0 + by.0, -65.0 + by.1), (200.0 + by.0, 65.0 + by.1)]
        );
    }
    assert_eq!(names(&bench.session), ["A copie 2", "B copie 2"]);
    assert_eq!(bench.session.document().links().len(), 2);
    // Une nouvelle copie repart du milieu.
    bench.select("c");
    bench.key(Mods::CTRL, Key::Char('c'));
    bench.key(Mods::CTRL, Key::Char('v'));
    assert_eq!(bench.places()[5], (0.0, 0.0));
    // Dupliquer ne touche pas à la copie.
    bench.select("c");
    bench.key(Mods::CTRL, Key::Char('d'));
    assert_eq!(bench.places()[6], (330.0, 470.0));
    bench.key(Mods::CTRL, Key::Char('v'));
    assert_eq!(bench.places()[7], (28.0, 108.0));
    assert_eq!(names(&bench.session), ["C copie 3"]);
}

#[test]
fn sans_equipement_la_copie_d_avant_reste() {
    let mut bench = Bench::new(trio(), 1.0);
    assert_eq!(bench.key(Mods::CTRL, Key::Char('v')), Effect::None);
    bench.select("c");
    bench.act(Action::Copy);
    for chosen in ["", "ab"] {
        bench.select(chosen);
        assert_eq!(bench.act(Action::Copy), Effect::None);
        assert_eq!(bench.act(Action::Duplicate), Effect::None);
    }
    assert!(!bench.session.can_undo());
    bench.act(Action::Paste);
    assert_eq!(names(&bench.session), ["C copie"]);
}

#[test]
fn la_copie_sert_d_un_schema_a_l_autre() {
    let now = std::time::Duration::ZERO;
    let mut tabs = Tabs::new();
    let first = tabs.add_from(trio(), now);
    let mut tools = kyf_app::tools::Tools::default();
    tabs.session_mut().unwrap().select_only(ids("a b"));
    let mut act = |tabs: &mut Tabs, action| {
        let (session, clipboard) = tabs.desk().unwrap();
        tools.act(action, session, clipboard)
    };
    act(&mut tabs, Action::Copy);
    tabs.add(now);
    act(&mut tabs, Action::Paste);
    let session = tabs.shown().unwrap().session();
    assert_eq!(names(session), ["A copie", "B copie"]);
    assert_eq!(session.document().links().len(), 1);
    // Le schéma quitté n'a pas changé.
    assert!(!tabs.get(first).unwrap().session().can_undo());
}

#[test]
fn renommer_demande_un_equipement_et_un_seul() {
    let mut bench = Bench::new(trio(), 1.0);
    let c = ObjectId::new("c");
    for (chosen, effect) in [
        ("", Effect::None),
        ("a b", Effect::None),
        ("ab", Effect::None),
        ("c", Effect::Rename(c.clone())),
    ] {
        bench.select(chosen);
        assert_eq!(bench.key(Mods::NONE, Key::F2), effect, "{chosen}");
    }
    // Un double clic sur un équipement, pas dans le vide, ni sur un câble.
    let twice = |bench: &mut Bench, x: f64, y: f64| {
        bench.click(x, y);
        bench.click(x, y);
        let at = bench.screen(x, y);
        bench.give(Input::DoubleClick { at })
    };
    assert_eq!(twice(&mut bench, 210.0, 470.0), Effect::Rename(c));
    assert_eq!(twice(&mut bench, -300.0, 300.0), Effect::None);
    assert_eq!(twice(&mut bench, 200.0, 65.0), Effect::None);
    assert_eq!(bench.chosen(), ["ab"]);
    bench.mods = Mods::CTRL;
    assert_eq!(twice(&mut bench, 210.0, 470.0), Effect::None);
    bench.mods = Mods::NONE;
    // Le premier clic pose une tuile : le second, trop vite, n'ouvre pas de nom.
    bench.tools.arm(kind("nas"), &mut bench.session);
    bench.click(-200.0, 200.0);
    bench.settle();
    bench.click(-200.0, 200.0);
    let at = bench.screen(-200.0, 200.0);
    assert_eq!(bench.give(Input::DoubleClick { at }), Effect::None);
    assert!(matches!(twice(&mut bench, -200.0, 200.0), Effect::Rename(_)));
}

#[test]
fn un_schema_plein_refuse_en_une_phrase() {
    // Plein d'interfaces : aussi plein que de 20 000 équipements, et bien plus vite dessiné.
    let device = |rank: usize| {
        let ports = (0..MAX_INTERFACES.min(MAX_ALL_INTERFACES - rank * MAX_INTERFACES))
            .map(|port| Interface::new(ObjectId::new(format!("i{port}")), "p"));
        Device {
            interfaces: ports.collect(),
            ..crate::device(&format!("d{rank}"), 0.0, 0.0)
        }
    };
    let devices = (0..=MAX_ALL_INTERFACES / MAX_INTERFACES).map(device).collect();
    let mut session = Session::new(document(devices, Vec::new()));
    let effect = kyf_app::tools::Tools::default().pose(kind("nas"), Some(Point::default()), &mut session);
    let Effect::Failed(refused) = effect else {
        panic!("{effect:?}")
    };
    let text = kyf_app::texts::refused(&refused).to_string();
    assert_eq!(
        text,
        "Rien n'a été ajouté : un schéma a 500\u{202f}000 ports au plus."
    );
    session.select_only(ids("d0"));
    let mut clipboard = Clipboard::default();
    assert_eq!(clipboard.copy(&session).unwrap().unwrap().count(), 1);
    assert!(clipboard.paste(&mut session).is_err());
    assert!(!session.can_undo());
}

/// Le plan ne connaît pas encore l'arrivant : le clavier l'a quand même.
#[test]
fn le_clavier_suit_ce_qui_arrive() {
    let mut bench = Bench::new(trio(), 1.0);
    bench
        .session
        .go_to(Some(&ObjectId::new("a")), kyf_app::session::Insets::default());
    bench
        .tools
        .pose(kind("nas"), Some(Point::new(0.0, 200.0)), &mut bench.session);
    let id = bench.session.selection()[0].clone();
    assert_eq!(bench.session.current(), Some(&id));
    let spots = bench.session.spots();
    assert_eq!(spots.current.unwrap().name, "NAS 1, NAS, choisi");
    assert!(spots.previous.is_none() && spots.next.is_none());
    bench.settle();
    let spots = bench.session.spots();
    assert_eq!(spots.current.unwrap().id, id);
    assert!(spots.previous.is_some() && spots.next.is_some());
    // Il s'en va : le clavier rentre par ce qui est à l'écran.
    bench.act(Action::Undo);
    bench.settle();
    assert!(bench.session.spots().current.is_some());
}

#[test]
fn les_noms_se_suivent_dans_l_ordre_ou_l_on_lit() {
    let bench = Bench::new(trio(), 1.0);
    let next = |name: &str, forward| {
        let next = bench.session.next_device(&ObjectId::new(name), forward);
        next.map(|id| id.as_str().to_owned())
    };
    assert_eq!(next("a", true).as_deref(), Some("b"));
    assert_eq!(next("c", false).as_deref(), Some("b"));
    assert_eq!((next("c", true), next("a", false)), (None, None));
}

#[test]
fn la_main_deplace_le_plan_meme_avec_une_tuile() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.tools.arm(kind("nas"), &mut bench.session);
    let origin = bench.session.view().origin;
    bench.press_at(Point::new(300.0, 300.0), Button::Middle);
    bench.move_at(Point::new(340.0, 300.0));
    bench.release_at(Point::new(340.0, 300.0), Button::Middle);
    assert_eq!(bench.session.view().origin.x, origin.x - 40.0);
    assert!(bench.tools.placing().is_some() && !bench.session.can_undo());
}

/// La main n'empêche pas de poser ; Espace et le bouton du milieu déplacent toujours le plan.
#[test]
fn une_tuile_armee_se_pose_meme_avec_la_main() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.key(Mods::NONE, Key::Char('h'));
    bench.tools.arm(kind("nas"), &mut bench.session);
    bench.move_to(300.0, 300.0);
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Arrow);
    let origin = bench.session.view().origin;
    let slide = |bench: &mut Bench, button| {
        bench.press_at(Point::new(300.0, 300.0), button);
        bench.move_at(Point::new(340.0, 300.0));
        bench.release_at(Point::new(340.0, 300.0), button);
    };
    bench.key(Mods::NONE, Key::Space);
    assert_eq!(bench.tools.cursor(&bench.session), Cursor::Open);
    slide(&mut bench, Button::Primary);
    bench.give(Input::KeyUp(Key::Space));
    slide(&mut bench, Button::Middle);
    assert_eq!(bench.session.view().origin.x, origin.x - 80.0);
    assert!(bench.tools.placing().is_some() && !bench.session.can_undo());
    bench.click(300.0, 300.0);
    assert_eq!(bench.places()[3], (300.0, 300.0));
    // Posée, la main reprend.
    assert_eq!(
        (bench.tools.tool(), bench.tools.cursor(&bench.session)),
        (Tool::Hand, Cursor::Open)
    );
    slide(&mut bench, Button::Primary);
    assert_eq!(bench.session.view().origin.x, origin.x - 120.0);
    assert_eq!(bench.steps(), 1);
}
