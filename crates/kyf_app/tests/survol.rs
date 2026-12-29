//! Ce que le survol et le choix montrent des étiquettes, et la recherche par adresse.

use kyf_app::focus::Target;
use kyf_app::model::Document;
use kyf_app::samples;
use kyf_app::session::Session;
use kyf_scene::label::{Label, Owner};
use kyf_scene::{Point, Rect, Shape, View};

fn open(document: Document) -> Session {
    let mut session = Session::new(document);
    session.resize(2_000.0, 1_600.0);
    session
}

fn look(session: &mut Session, zoom: f64, origin: Point) {
    session.set_view(View { zoom, origin });
}

/// Les étiquettes écrites, avec ce dont elles parlent et leur place à l'écran.
fn written(session: &Session) -> Vec<(Label, Target, Rect)> {
    let view = session.view();
    let shown = session.shown(0.0, 0.0, |_| false);
    shown
        .filter_map(|shown| match &shown.item.shape {
            Shape::Label(label) => Some((label.clone(), shown.target?, view.label(label)?.place)),
            _ => None,
        })
        .collect()
}

fn revealed(session: &Session) -> Vec<(String, Target)> {
    let text = |label: &Label| {
        let lines: Vec<&str> = label.lines.iter().map(|line| line.text()).collect();
        lines.join(" | ")
    };
    let read = session.revealed().filter_map(|(item, target)| match &item.shape {
        Shape::Label(label) => Some((text(label), target)),
        _ => None,
    });
    read.collect()
}

#[test]
fn survoler_une_etiquette_survole_ce_dont_elle_parle() {
    for document in [samples::siege().unwrap(), samples::bundles().unwrap()] {
        let mut session = open(document);
        look(&mut session, 1.0, Point::new(-400.0, -400.0));
        let labels = written(&session);
        assert!(labels.iter().any(|(label, ..)| label.owner == Owner::Cable));
        for (label, target, place) in labels {
            session.hover_at(Some(place.center()));
            assert_eq!(session.hovered(), Some(target), "{label:?}");
            assert!(session.focus().fades() && session.focus().keeps(target));
        }
    }
}

#[test]
fn chaque_cadre_d_une_pile_ne_montre_que_ses_cables() {
    let mut session = open(samples::bundles().unwrap());
    look(&mut session, 1.0, Point::new(-400.0, -400.0));
    let frame = |text: &str| {
        let labels = written(&session);
        let own = labels
            .iter()
            .find(|(label, ..)| label.lines[0].text().starts_with(text));
        own.unwrap().2.center()
    };
    // « 1/1 — 1/25, 1/2 — 1/26 : Access · U 10 » parle de deux des quatre câbles.
    let (both, last) = (frame("1/1 — 1/25, 1/2"), frame("1/4 — 1/28"));
    session.hover_at(Some(both));
    assert_eq!(session.focus().cables().count(), 2);
    session.hover_at(Some(last));
    assert_eq!(session.focus().cables().count(), 1);
}

#[test]
fn le_survol_revele_ce_qui_attend_et_efface_ce_qu_il_couvre() {
    let mut session = open(samples::generated(500).unwrap());
    let (mut names, mut covered) = (0, 0);
    for rank in (0..500).step_by(3) {
        let id = session.document().devices()[rank].id.clone();
        for zoom in [0.4, 0.6, 1.0] {
            session.zoom_to(zoom, Point::default());
            session.reveal(&id);
            session.select(None);
            assert_eq!(session.revealed().count(), 0);
            session.hover_at(Some(Point::new(1_000.0, 800.0)));
            assert_eq!(session.hovered(), Some(Target::Device(rank)));
            assert!(session.revealed().count() <= 64);
            // Tout ce qui ressort a son nom : il était écrit, ou il l'est maintenant.
            let named = |rank: usize| {
                let target = Target::Device(rank);
                written(&session).iter().any(|(_, other, _)| *other == target)
                    || revealed(&session).iter().any(|(_, other)| *other == target)
            };
            assert!(named(rank), "{rank} à {zoom}");
            names += revealed(&session).len();
            // Une étiquette couverte ne reste pas dessous, et ce n'est jamais le nom d'un équipement.
            let view = session.view();
            let added: Vec<Rect> = session
                .revealed()
                .filter_map(|(item, _)| match &item.shape {
                    Shape::Label(label) => Some(view.label(label)?.place),
                    _ => None,
                })
                .collect();
            for shown in session.shown(0.0, 0.0, |_| false) {
                let Shape::Label(label) = &shown.item.shape else {
                    continue;
                };
                let place = view.label(label).unwrap().place;
                let hit = added.iter().any(|added| added.intersects(&place));
                assert_eq!(hit, shown.covered, "{:?} à {zoom}", shown.item.object);
                let own = revealed(&session)
                    .iter()
                    .any(|(_, target)| Some(*target) == shown.target);
                assert!(
                    !hit || label.owner == Owner::Cable || own,
                    "{:?}",
                    shown.item.object
                );
                covered += usize::from(hit);
            }
            session.hover_at(None);
            assert_eq!(session.revealed().count(), 0);
        }
    }
    println!("{names} étiquettes révélées, {covered} effacées");
    assert!(names > 100 && covered > 10);
}

#[test]
fn le_choix_ne_revele_que_le_nom_et_ne_le_deplace_pas() {
    let mut session = open(samples::generated(500).unwrap());
    let mut count = 0;
    for rank in 0..500 {
        let id = session.document().devices()[rank].id.clone();
        session.zoom_to(1.0, Point::default());
        session.reveal(&id);
        let middle = Point::new(1_000.0, 800.0);
        let mut side = None;
        // Un zoom continu, vers l'arrière puis vers l'avant.
        for step in (0..=40).chain((0..=40).rev()) {
            session.zoom_to(1.0 - 0.016 * f64::from(step), middle);
            let found = revealed(&session);
            assert!(found.len() <= 1, "{found:?}");
            assert!(found.iter().all(|(_, target)| *target == Target::Device(rank)));
            count += found.len();
            let (now, _) = session.name_place().unwrap();
            assert!(
                side.is_none_or(|side| side == now),
                "{rank} : {side:?} puis {now:?}"
            );
            side = Some(now);
        }
    }
    assert!(count > 0);
}

#[test]
fn le_texte_entier_d_une_liste_coupee_se_lit_au_survol() {
    let mut session = open(samples::bundles().unwrap());
    look(&mut session, 1.0, Point::new(-400.0, -400.0));
    let labels = written(&session);
    let (label, target, place) = labels.iter().find(|(label, ..)| label.full.is_some()).unwrap();
    assert!(
        session.entire(Some(place.center())).is_none(),
        "rien n'est survolé"
    );
    session.hover_at(Some(place.center()));
    let (over, text) = session.entire(Some(place.center())).unwrap();
    assert_eq!((over, text), (*place, label.full.as_deref().unwrap()));
    assert!(
        text.contains("10-88") || text.contains("86") && text.contains("88"),
        "{text}"
    );
    // Aussi depuis le câble lui-même.
    let Target::Cable(cable) = *target else {
        panic!("{target:?}")
    };
    let id = &session.document().links()[cable].a.device;
    let from = session.document().device(id).unwrap().position;
    let beside = session.view().to_screen(Point::new(from.x + 60.0, from.y - 3.0));
    session.hover_at(Some(beside));
    assert_eq!(session.hovered(), Some(*target));
    assert!(session.entire(Some(beside)).is_some());
    // Une étiquette entière n'a pas de bulle.
    let (.., whole) = labels.iter().find(|(label, ..)| label.full.is_none()).unwrap();
    session.hover_at(Some(whole.center()));
    assert!(session.entire(Some(whole.center())).is_none());
}

#[test]
fn la_recherche_trouve_aussi_une_adresse() {
    let session = open(samples::siege().unwrap());
    let found = |text: &str| -> Vec<(String, Option<String>)> {
        let found = session.search(text, usize::MAX).into_iter();
        found
            .map(|found| (found.device.name.clone(), found.address.map(str::to_owned)))
            .collect()
    };
    for device in session.document().devices() {
        let Some(address) = device.shown_address() else {
            continue;
        };
        let all = found(address);
        assert_eq!(all[0], (device.name.clone(), Some(address.to_owned())));
    }
    assert!(!found("10.0").is_empty());
    // Un nom passe devant une adresse, et ne sort pas deux fois.
    let one = found("1");
    let first_address = one.iter().position(|(_, address)| address.is_some()).unwrap();
    assert!(first_address > 0 && one[first_address..].iter().all(|(_, address)| address.is_some()));
    let mut names: Vec<&String> = one.iter().map(|(name, _)| name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), one.len());
    assert!(found("203.0.113.250").is_empty());
}
