//! Le voisinage d'un équipement du siège : SW-Etage2, ses deux postes et le cœur, qui a quatre autres câbles.

use super::*;
use crate::samples;
use crate::session::Refused;
use kyf_edit::{AreaCommand, Command, NoteCommand, PageCommand, Plug, PlugPort};
use kyf_format::{Access, Kept};
use kyf_layout::Hints;
use kyf_model::{AreaKind, AreaShape, Extent, NoteKind, Position, RelationKind};

const BARS: Insets = Insets {
    left: 16.0,
    right: 16.0,
    top: 60.0,
    bottom: 60.0,
};

fn settle(session: &mut Session) {
    while let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
}

fn whole() -> Session {
    let mut session = Session::new(samples::siege().unwrap());
    session.resize(1200.0, 800.0);
    session.fit(BARS);
    session
}

fn id(session: &Session, name: &str) -> ObjectId {
    let mut devices = session.document().devices().iter();
    devices.find(|own| own.name == name).unwrap().id.clone()
}

fn names(session: &Session, ids: &[ObjectId]) -> Vec<String> {
    let name = |id| session.document().device(id).unwrap().name.clone();
    ids.iter().map(name).collect()
}

/// Ce que l'on voit autour de SW-Etage2.
fn near() -> Session {
    let mut session = whole();
    let centre = id(&session, "SW-Etage2");
    session.select(Some(centre));
    session.turn_near(BARS).unwrap();
    session
}

/// Les équipements que le plan dessine.
fn drawn(session: &Session) -> Vec<String> {
    let all = session.shown(1e9, 1e9, |_| true);
    let icons = all.filter(|own| matches!(own.item.shape, kyf_scene::Shape::Icon { .. }));
    let mut names: Vec<String> = icons
        .filter_map(|own| {
            Some(
                session
                    .sheet()
                    .device(&ObjectId::new(&*own.item.object))?
                    .name
                    .clone(),
            )
        })
        .collect();
    names.sort();
    names
}

const SEEN: [&str; 4] = ["PC-201", "SW-Core", "SW-Etage2", "Tel-201"];

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

fn moves(session: &mut Session, name: &str) {
    let objects = vec![id(session, name)];
    let by = at(20.0, 0.0);
    session.play(&Command::Move { objects, by }).unwrap().unwrap();
}

#[test]
fn seuls_les_voisins_et_leurs_cables_se_dessinent() {
    let session = near();
    assert_eq!(drawn(&session), SEEN);
    let own = session.neighbours().unwrap();
    assert_eq!(own.line(), "SW-Etage2 et 3 voisins, sur 13");
    assert_eq!(own.more, [(id(&session, "SW-Core"), 4)]);
    let lines = session.shown(1e9, 1e9, |_| true);
    let lines = lines.filter(|own| matches!(own.item.shape, kyf_scene::Shape::Path { .. }));
    assert_eq!(lines.count(), 3);
    assert!(session.seen_relations().is_empty(), "celle des pare-feu");
}

#[test]
fn rien_ne_bouge_et_rien_ne_s_ecrit() {
    let before = whole();
    let session = near();
    assert!(session.scene() == before.scene());
    assert!(session.document() == before.document());
    assert!(!session.can_undo() && !session.is_changed());
    assert!(session.saving().bytes(None).unwrap() == before.saving().bytes(None).unwrap());
    assert!(
        session.pictured().items == before.pictured().items,
        "une image a la page entière"
    );
}

#[test]
fn le_plan_se_cadre_sur_eux_et_revient_d_ou_il_etait() {
    let mut session = whole();
    session.pan_by(37.0, -12.0);
    let before = session.view();
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    assert!(session.view().zoom > before.zoom && session.view().zoom <= MOST);
    let seen = session.neighbours().unwrap().devices.clone();
    assert!(seen.iter().all(|id| session.sees(id, BARS)));
    // Une zone n'agrandit pas le cadre : elle a aussi la place de ce qui est caché.
    assert!(session.shows_whole());
    session.turn_near(BARS).unwrap();
    assert!(session.neighbours().is_none());
    assert_eq!(session.view(), before);
    assert_eq!(drawn(&session).len(), 13);
    // Un tout petit voisinage ne s'approche pas plus que 150 %.
    session.resize(6000.0, 4000.0);
    session.turn_near(BARS).unwrap();
    assert!(
        (session.view().zoom - MOST).abs() < 0.01,
        "{}",
        session.view().zoom
    );
}

#[test]
fn la_fenetre_change_de_taille_et_la_vue_d_avant_la_suit() {
    let mut session = whole();
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    session.reframe(900.0, 600.0, BARS, false);
    let seen = session.neighbours().unwrap().devices.clone();
    assert!(
        seen.iter().all(|id| session.sees(id, BARS)),
        "le voisinage se recadre"
    );
    session.set_room(BARS);
    session.turn_near(BARS).unwrap();
    assert!(session.shows_whole(), "« Tout voir » le reste");
    let all = session.sheet().devices().iter();
    assert!(all.clone().all(|own| session.sees(&own.id, BARS)));
}

#[test]
fn ce_qui_est_cache_ne_se_choisit_ni_ne_s_attrape() {
    let mut session = near();
    let hidden = id(&session, "FW-1");
    let core = id(&session, "SW-Core");
    let gone: Vec<ObjectId> = session
        .document()
        .links()
        .iter()
        .map(|own| own.id.clone())
        .collect();
    let gone: Vec<ObjectId> = gone.into_iter().filter(|id| session.hides(id.as_str())).collect();
    assert_eq!(gone.len(), 11);
    session.select_only(gone.into_iter().chain([hidden.clone(), core.clone()]));
    assert_eq!(session.selection(), [core]);
    let place = session.place(&hidden).unwrap().center();
    assert_eq!(session.target_at(place), None);
    assert!(session.device_at(place).is_none());
    // Le cadre de sélection passe dessus sans le prendre.
    let all = Rect::square(Point::default(), 1e5);
    assert_eq!(session.devices_in(&all).len(), 4);
    assert!(session.notes_in(&all).is_empty());
}

#[test]
fn ctrl_a_ne_prend_que_ce_qui_se_voit() {
    let mut session = near();
    session.select_all();
    let mut chosen = names(&session, session.selection());
    chosen.sort();
    assert_eq!(chosen, SEEN, "ni zone, ni équipement caché");
    session.delete_selection().unwrap();
    assert_eq!(session.document().devices().len(), 9);
}

#[test]
fn le_clavier_et_le_lecteur_d_ecran_ne_trouvent_que_ce_qui_se_voit() {
    let mut session = whole();
    session.hold(&id(&session, "FW-1"));
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    assert_eq!(session.current(), Some(&id(&session, "SW-Etage2")));
    let mut found = HashSet::new();
    let first = session.in_sight(session.spots());
    found.extend(first.into_iter().map(|(spot, _)| spot.id));
    while let Some(spot) = session.spots().previous {
        session.hold(&spot.id);
    }
    while let Some(spot) = session.spots().next {
        found.insert(spot.id.clone());
        session.hold(&spot.id);
    }
    assert!(
        found.len() >= 7,
        "quatre équipements et trois câbles : {}",
        found.len()
    );
    assert!(found.iter().all(|id| !session.hides(id.as_str())));
    assert!(
        found.iter().all(|id| session.area(id).is_none()),
        "une zone ne se choisit pas"
    );
}

#[test]
fn choisir_un_voisin_ne_change_pas_le_centre() {
    let mut session = near();
    let (view, core) = (session.view(), id(&session, "SW-Core"));
    session.select(Some(core.clone()));
    assert_eq!(
        names(&session, &[session.neighbours().unwrap().centre.clone()]),
        ["SW-Etage2"]
    );
    assert_eq!(session.view(), view);
    // Le « + 4 », lui, passe à lui et le choisit.
    session.select(None);
    assert!(session.go_near(&core, BARS));
    let own = session.neighbours().unwrap();
    assert_eq!(own.line(), "SW-Core et 5 voisins, sur 13");
    assert_eq!(session.selection(), [core]);
}

#[test]
fn passer_a_un_voisin_garde_la_vue_d_avant() {
    let mut session = whole();
    let before = session.view();
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    session.go_near(&id(&session, "SW-Core"), BARS);
    session.turn_near(BARS).unwrap();
    assert_eq!(session.view(), before);
    assert!(!session.go_near(&id(&session, "SW-Core"), BARS), "rien à suivre");
}

#[test]
fn aller_a_un_equipement_cache_fait_sortir_sans_rendre_la_vue() {
    let goes: [fn(&mut Session, &ObjectId); 3] = [
        |session, id| session.reveal(id),
        |session, id| session.arrive(std::slice::from_ref(id), BARS),
        |session, id| {
            let links = session.document().links().iter();
            let own = links.clone().find(|own| own.a.device == *id).unwrap().id.clone();
            session.arrive_at_cable(&own, BARS);
        },
    ];
    for go in goes {
        let mut session = near();
        let before = whole().view();
        // Un équipement que l'on voit ne fait pas sortir.
        let core = id(&session, "SW-Core");
        session.reveal(&core);
        assert!(session.neighbours().is_some());
        let hidden = id(&session, "FW-1");
        go(&mut session, &hidden);
        assert!(session.neighbours().is_none());
        assert_eq!(session.selection().len(), 1);
        assert_ne!(session.view(), before);
    }
}

/// Une zone autour de SW-Etage2, une autour de FW-1, et une note.
fn drawn_on() -> (Session, [ObjectId; 3]) {
    let mut session = whole();
    let mut ids = Vec::new();
    for name in ["SW-Etage2", "FW-1"] {
        let at = session.document().device(&id(&session, name)).unwrap().position;
        let add = Command::Areas(AreaCommand::Add {
            kind: AreaKind::default(),
            shape: AreaShape::default(),
            name: name.to_owned(),
            at,
            size: Extent {
                width: 90.0,
                height: 90.0,
            },
        });
        ids.extend(session.play(&add).unwrap().unwrap().drawn);
    }
    let note = Command::Notes(NoteCommand::Add {
        kind: NoteKind::Note,
        text: "À revoir".to_owned(),
        at: at(0.0, 1000.0),
        size: Extent {
            width: 200.0,
            height: 40.0,
        },
    });
    ids.extend(session.play(&note).unwrap().unwrap().drawn);
    settle(&mut session);
    session.fit(BARS);
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    (session, ids.try_into().unwrap())
}

#[test]
fn les_zones_et_les_notes_d_un_voisinage() {
    let (mut session, [around, far, note]) = drawn_on();
    let seen = |session: &Session, id: &ObjectId| {
        let mut all = session.shown(1e9, 1e9, |_| true);
        all.any(|own| *own.item.object == *id.as_str())
    };
    let all = [&around, &far, &note].map(|id| seen(&session, id));
    assert_eq!(all, [true, false, false]);
    // Elle se voit, et ni le pointeur, ni le cadre, ni une touche ne la prennent.
    let place = session.place_of_area(session.area(&around).unwrap());
    let corner = Point::new(place.min.x, place.center().y);
    assert_eq!(session.target_at(corner), None);
    session.select_all();
    assert_eq!(session.selection().len(), 4);
    // Pendant un geste non plus, rien de caché ne se dessine.
    let core = id(&session, "SW-Core");
    assert!(session.start_drag(vec![core]).unwrap());
    session.drag_to(Point::new(5.0, 0.0)).unwrap();
    assert!(!seen(&session, &far) && !seen(&session, &note));
    assert!(session.late_notes().is_empty());
    assert!(
        session
            .late_frames()
            .iter()
            .all(|item| *item.object == *around.as_str())
    );
}

#[test]
fn chercher_une_zone_ou_une_note_fait_sortir() {
    let goes: [fn(&mut Session, &ObjectId); 2] = [Session::reveal_area, Session::reveal_note];
    for (go, rank) in [(goes[0], 0), (goes[0], 1), (goes[1], 2)] {
        let (mut session, ids) = drawn_on();
        go(&mut session, &ids[rank]);
        assert!(session.neighbours().is_none());
        assert_eq!(session.selection(), [ids[rank].clone()]);
    }
}

#[test]
fn changer_de_page_fait_sortir_et_rend_la_vue() {
    let mut session = whole();
    let add = PageCommand::Duplicate { page: 0 };
    session.play(&Command::Pages(add)).unwrap();
    session.go_to_page(0);
    settle(&mut session);
    session.fit(BARS);
    let before = session.view();
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    session.go_to_page(1);
    assert!(session.neighbours().is_none());
    session.go_to_page(0);
    assert!(session.neighbours().is_none());
    assert_eq!(session.view(), before);
    // Copier la page en montre une neuve, entière et vue du même endroit.
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    session
        .play(&Command::Pages(PageCommand::Duplicate { page: 0 }))
        .unwrap();
    assert!(session.neighbours().is_none());
    assert_eq!(session.view(), before);
}

#[test]
fn retirer_le_centre_fait_sortir_et_rend_la_vue() {
    let mut session = near();
    let before = whole().view();
    session.delete_selection().unwrap();
    assert!(session.neighbours().is_none());
    assert_eq!(session.view(), before);
}

#[test]
fn retirer_un_voisin_ou_son_cable_ne_fait_pas_sortir() {
    let mut session = near();
    session.select(Some(id(&session, "SW-Core")));
    session.delete_selection().unwrap();
    assert_eq!(
        session.neighbours().unwrap().line(),
        "SW-Etage2 et 2 voisins, sur 12"
    );
    session.undo().unwrap();
    settle(&mut session);
    assert_eq!(drawn(&session), SEEN);
    session.redo().unwrap();
    assert!(session.neighbours().is_some());
}

/// Un équipement emporte tous ses câbles, même ceux que l'on ne voit pas : le message le dit.
#[test]
fn retirer_un_voisin_dit_combien_de_cables_caches_partent() {
    let mut session = near();
    let removed = |session: &mut Session, name: &str| {
        session.select(Some(id(session, name)));
        let report = session.delete_selection().unwrap();
        let notice = crate::texts::removed(&report, session.version());
        session.with_unseen(notice).unwrap().to_string()
    };
    assert_eq!(removed(&mut session, "PC-201"), "PC-201 retiré, avec 1 câble.");
    assert_eq!(
        removed(&mut session, "SW-Core"),
        "SW-Core retiré, avec 5 câbles. 4 câbles étaient cachés."
    );
}

/// Un équipement déplacé ne s'aligne pas sur ce que l'on ne voit pas.
#[test]
fn rien_ne_s_aligne_sur_un_equipement_cache() {
    let mut session = near();
    let place = |name: &str| session.document().device(&id(&session, name)).unwrap().position;
    let (hidden, seen) = (place("Internet"), place("Tel-201"));
    let lands = |session: &Session, near: Position| {
        let magnets = crate::tools::magnet::Magnets::new(session, &HashSet::new());
        let wanted = Point::new(near.x + 3.0, near.y + 3.0);
        magnets.fall(wanted, 8.0).guides[1].is_some()
    };
    assert!(lands(&session, seen) && !lands(&session, hidden));
    session.leave_near();
    assert!(lands(&session, hidden));
}

#[test]
fn une_annulation_qui_touche_un_equipement_cache_fait_sortir() {
    let mut session = whole();
    moves(&mut session, "FW-1");
    moves(&mut session, "PC-201");
    settle(&mut session);
    let before = session.view();
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    session.undo().unwrap();
    assert!(session.neighbours().is_some(), "PC-201 se voit");
    session.undo().unwrap();
    assert!(session.neighbours().is_none());
    assert_eq!(session.view(), before);
}

#[test]
fn ce_que_l_on_ajoute_reste_visible_jusqu_a_la_sortie() {
    let mut session = near();
    let add = Command::Add {
        kind: "pc".to_owned(),
        at: at(900.0, 900.0),
    };
    let added = session.play(&add).unwrap().unwrap().added[0].id.clone();
    assert_eq!(session.selection(), std::slice::from_ref(&added));
    let note = Command::Notes(NoteCommand::Add {
        kind: NoteKind::Note,
        text: "À revoir".to_owned(),
        at: at(900.0, 1000.0),
        size: Extent {
            width: 200.0,
            height: 40.0,
        },
    });
    let note = session.play(&note).unwrap().unwrap().drawn[0].clone();
    settle(&mut session);
    assert!(!session.hides(added.as_str()) && !session.hides(note.as_str()));
    assert_eq!(drawn(&session).len(), 5);
    // Il reste là quand on passe à un voisin, et quand on annule puis rétablit.
    session.go_near(&id(&session, "SW-Core"), BARS);
    assert!(!session.hides(added.as_str()));
    session.undo().unwrap();
    session.undo().unwrap();
    session.redo().unwrap();
    assert!(session.neighbours().is_some() && !session.hides(added.as_str()));
    // Sorti puis revenu, il n'est qu'un équipement comme un autre.
    session.turn_near(BARS).unwrap();
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    assert!(session.hides(added.as_str()));
}

#[test]
fn relier_un_equipement_cache_fait_sortir_s_il_ne_devient_pas_voisin() {
    let plug = |device: ObjectId| Plug {
        device,
        port: PlugPort::Unnamed,
    };
    let joins = |from: &str| {
        let mut session = near();
        let connect = Command::Connect {
            a: plug(id(&session, from)),
            b: plug(id(&session, "SRV-Web")),
            medium: None,
        };
        session.play(&connect).unwrap().unwrap();
        session
    };
    let session = joins("SW-Etage2");
    assert_eq!(
        session.neighbours().unwrap().line(),
        "SW-Etage2 et 4 voisins, sur 13"
    );
    assert!(joins("PC-201").neighbours().is_none());
}

#[test]
fn une_zone_neuve_ne_se_choisit_que_si_elle_n_emporte_rien_de_cache() {
    let mut session = near();
    let hidden = session.document().device(&id(&session, "FW-1")).unwrap().position;
    let mut add = |at: Position| {
        let add = Command::Areas(AreaCommand::Add {
            kind: AreaKind::default(),
            shape: AreaShape::default(),
            name: "Neuve".to_owned(),
            at,
            size: Extent {
                width: 80.0,
                height: 80.0,
            },
        });
        let own = session.play(&add).unwrap().unwrap().drawn[0].clone();
        (session.selection().contains(&own), session.neighbours().is_some())
    };
    assert_eq!(add(at(2000.0, 2000.0)), (true, true));
    assert_eq!(add(hidden), (false, true));
}

#[test]
fn un_schema_en_lecture_seule_s_y_prete_aussi() {
    let document = samples::siege().unwrap();
    let mut session = Session::reopened(document, &Hints::default(), Kept::default(), Access::Write);
    session.freeze(true);
    session.select(Some(id(&session, "SW-Etage2")));
    assert_eq!(session.can_turn_near(), Ok(()));
    session.turn_near(BARS).unwrap();
    assert!(session.neighbours().is_some());
    assert_eq!(session.delete_selection(), Err(Refused::ReadOnly));
}

#[test]
fn il_ne_se_grise_jamais_quand_il_est_allume() {
    let mut session = whole();
    assert_eq!(session.can_turn_near(), Err(Why::NoDevice));
    assert_eq!(session.turn_near(BARS), Err(Why::NoDevice));
    session.select_all();
    assert_eq!(session.turn_near(BARS), Err(Why::Several));
    assert!(session.neighbours().is_none());
    let mut session = near();
    session.select(None);
    assert_eq!(session.can_turn_near(), Ok(()));
    assert_eq!(session.turn_near(BARS), Ok(()));
    assert!(session.neighbours().is_none());
}

#[test]
fn le_vlan_suivi_et_le_voisinage_vont_l_un_sans_l_autre() {
    let mut session = near();
    let vlan = session.vlans().iter().find(|own| own.cables > 0).unwrap().number;
    session.follow(Some(vlan));
    settle(&mut session);
    assert_eq!(drawn(&session), SEEN, "les voisins sont ceux de tous les câbles");
    session.turn_near(BARS).unwrap();
    assert_eq!(session.followed(), Some(vlan));
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    session.follow(None);
    settle(&mut session);
    assert!(session.neighbours().is_some());
}

#[test]
fn deplacer_un_voisin_laisse_le_reste_cache() {
    let mut session = near();
    let core = id(&session, "SW-Core");
    assert!(session.start_drag(vec![core]).unwrap());
    session.drag_to(Point::new(30.0, 30.0)).unwrap();
    let live = session.live().unwrap();
    let moving = live.moving().items.iter();
    assert!(
        moving.clone().any(|item| session.hides(&item.object)),
        "ses autres câbles suivent"
    );
    // Ils ne se prennent pas pour autant, et aucun texte caché ne se voit.
    assert!(session.carried().all(|(item, ..)| !session.hides(&item.object)));
    assert!(
        session.turn_near(BARS).is_ok() && session.neighbours().is_some(),
        "pas pendant un geste"
    );
    session.end_drag().unwrap();
    assert!(session.neighbours().is_some());
    settle(&mut session);
    assert_eq!(drawn(&session), SEEN);
}

#[test]
fn un_schema_relu_garde_son_voisinage_et_une_version_se_voit_en_entier() {
    let session = near();
    let mut other = whole();
    other.look_like(&session);
    assert_eq!(drawn(&other), SEEN);
    assert_eq!(other.view(), session.view());
    other.leave_near();
    assert_eq!(other.view(), whole().view());
    // Revenir à une version fait sortir, même si elle ne change rien de caché.
    let past = near();
    let mut session = near();
    moves(&mut session, "PC-201");
    session.go_back_to(&past).unwrap();
    assert!(session.neighbours().is_none());
}

#[test]
fn une_relation_neuve_entre_deux_voisins_se_voit() {
    let mut session = near();
    let relate = Command::Relate {
        a: id(&session, "PC-201"),
        b: id(&session, "Tel-201"),
        kind: RelationKind::Dependency,
        name: String::new(),
    };
    session.play(&relate).unwrap().unwrap();
    settle(&mut session);
    assert!(session.neighbours().is_some());
    assert_eq!(session.seen_relations().len(), 1);
}

/// Une zone nommée de cette taille autour de ce point, et une note.
fn zone(name: &str, at: Position, side: f64) -> Command {
    Command::Areas(AreaCommand::Add {
        kind: AreaKind::default(),
        shape: AreaShape::default(),
        name: name.to_owned(),
        at,
        size: Extent {
            width: side,
            height: side,
        },
    })
}

fn note(at: Position) -> Command {
    Command::Notes(NoteCommand::Add {
        kind: NoteKind::Note,
        text: "À revoir".to_owned(),
        at,
        size: Extent {
            width: 200.0,
            height: 40.0,
        },
    })
}

/// Ce que l'on vient d'ajouter ailleurs se dessine à part tant que le plan ne l'a pas : caché, il ne s'y dessine pas non plus.
#[test]
fn ce_que_le_plan_n_a_pas_encore_se_cache_aussi() {
    let mut session = whole();
    let add = Command::Add {
        kind: "pc".to_owned(),
        at: at(900.0, 900.0),
    };
    for command in [add, zone("Loin", at(2000.0, 2000.0), 90.0), note(at(0.0, 1000.0))] {
        session.play(&command).unwrap().unwrap();
    }
    let late = |session: &Session| {
        (
            session.arriving().count(),
            session.late_frames().len(),
            session.late_notes().len(),
        )
    };
    assert_eq!(late(&session), (1, 1, 1));
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    assert_eq!(late(&session), (0, 0, 0));
}

/// Un cadre tracé, un clic du lecteur d'écran et une place à chercher ne trouvent rien de caché.
#[test]
fn rien_de_cache_ne_se_trouve_par_sa_place() {
    let (session, [around, ..]) = drawn_on();
    let all = Rect::from_points(Point::new(-1e5, -1e5), Point::new(1e5, 1e5));
    assert_eq!(session.areas_in(&all), [around]);
    assert!(session.notes_in(&all).is_empty());
    for rank in 0..2 {
        assert!(session.objects(Target::Area(rank)).is_empty());
    }
    assert!(session.objects(Target::Note(0)).is_empty());
    let screen = Rect::from_points(Point::new(-1e5, -1e5), Point::new(1e5, 1e5));
    let icons = session.readable(&screen).filter(|(_, is_text)| !is_text);
    assert_eq!(icons.count(), 4);
}

/// Le titre coupé d'une zone cachée ne se montre pas en entier au survol.
#[test]
fn le_titre_d_une_zone_cachee_ne_se_lit_pas() {
    let mut session = whole();
    let hidden = session.document().device(&id(&session, "FW-1")).unwrap().position;
    let own = zone("Local technique du rez-de-chaussée, côté cour", hidden, 90.0);
    let own = session.play(&own).unwrap().unwrap().drawn[0].clone();
    settle(&mut session);
    session.zoom_to(1.0, Point::default());
    let view = session.view();
    let place = session.title_place(session.area(&own).unwrap()).unwrap();
    assert!(session.entire(Some(place.center())).is_some());
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    session.set_view(view);
    assert!(session.entire(Some(place.center())).is_none());
}

/// Une zone ajoutée qui n'entoure qu'une note cachée l'emporterait.
#[test]
fn une_zone_neuve_autour_d_une_note_cachee_ne_se_choisit_pas() {
    let mut session = whole();
    session.play(&note(at(0.0, 1000.0))).unwrap().unwrap();
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    session.play(&zone("Neuve", at(100.0, 1020.0), 400.0)).unwrap();
    assert!(session.neighbours().is_some() && session.selection().is_empty());
}

/// Une zone qui dépasse n'empêche pas de dire que tout le voisinage se voit : c'est lui que l'on cadre.
#[test]
fn une_grande_zone_ne_compte_pas_dans_le_cadrage() {
    let mut session = whole();
    let middle = session
        .document()
        .device(&id(&session, "SW-Etage2"))
        .unwrap()
        .position;
    session.play(&zone("Site", middle, 6000.0)).unwrap();
    settle(&mut session);
    session.select(Some(id(&session, "SW-Etage2")));
    session.turn_near(BARS).unwrap();
    assert!(session.view().zoom > 0.9);
    assert!(session.shows_all(BARS));
}

/// L'arc d'une relation vers un équipement caché ne se dessine pas, même quand son autre bout est choisi, et Tab ne s'y arrête pas.
#[test]
fn une_relation_cachee_ne_se_voit_pas() {
    for other in ["FW-1", "PC-201"] {
        let mut session = whole();
        let relate = Command::Relate {
            a: id(&session, "SW-Etage2"),
            b: id(&session, other),
            kind: RelationKind::Dependency,
            name: String::new(),
        };
        session.play(&relate).unwrap().unwrap();
        settle(&mut session);
        session.select(Some(id(&session, "SW-Etage2")));
        session.turn_near(BARS).unwrap();
        let is_seen = other == "PC-201";
        for chosen in ["SW-Etage2", "Tel-201"] {
            session.select(Some(id(&session, chosen)));
            assert_eq!(session.seen_relations().len(), usize::from(is_seen), "{other}");
        }
        session.select(Some(id(&session, "SW-Etage2")));
        assert_eq!(session.related_places().is_empty(), !is_seen, "{other}");
        assert_eq!(session.reaches(0), is_seen, "{other}");
    }
}

/// A et B, reliés, sur la première page ; B mène aussi à C, sur la seconde, par un câble et par une relation.
fn paged() -> Session {
    use kyf_model::{Device, Document, Link, Medium, Page, Relation};
    fn own(name: &str) -> ObjectId {
        ObjectId::new(name)
    }
    let pages = ["p1", "p2"].map(|name| Page {
        id: own(name),
        name: name.to_owned(),
    });
    let device = |name: &str, x: f64, page: &str| Device {
        page: Some(own(page)),
        ..Device::new(own(name), "switch", name, at(x, 0.0))
    };
    let devices = vec![
        device("A", 0.0, "p1"),
        device("B", 300.0, "p1"),
        device("C", 0.0, "p2"),
    ];
    let link = |a: &str, b: &str| Link::new(own(&format!("{a}{b}")), own(a), own(b), Medium::Copper);
    let links = vec![link("A", "B"), link("B", "C")];
    let relation = Relation::new(own("r"), RelationKind::Dependency, own("B"), own("C"));
    let document = Document::paged("", pages.into(), devices, links)
        .unwrap()
        .with_relations(vec![relation])
        .unwrap();
    let mut session = Session::new(document);
    session.resize(1200.0, 800.0);
    session.fit(BARS);
    session
}

/// D'un voisin, ni le renvoi de ses câbles ni celui de ses relations ne se montrent, même pendant qu'il bouge. Du centre, si.
#[test]
fn les_renvois_d_un_voisin_ne_se_montrent_pas() {
    for (centre, is_seen) in [("A", false), ("B", true)] {
        let mut session = paged();
        session.select(Some(ObjectId::new(centre)));
        session.turn_near(BARS).unwrap();
        session.select(Some(ObjectId::new("B")));
        assert_eq!(session.leading_relations().is_empty(), !is_seen, "{centre}");
        assert!(session.start_drag(vec![ObjectId::new("B")]).unwrap());
        session.drag_to(Point::new(20.0, 0.0)).unwrap();
        let exits = session
            .carried()
            .filter(|(_, own, _)| matches!(own, Target::Exit(_)));
        assert_eq!(exits.count(), usize::from(is_seen), "{centre}");
    }
}
