//! Ce que le survol et le choix montrent des étiquettes, et la recherche par adresse.

use kyf_app::focus::Target;
use kyf_app::model::Document;
use kyf_app::samples::{self, Template};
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

/// Le côté et la place du nom de l'équipement choisi, s'il est seul.
fn chosen_name(session: &Session) -> Option<(kyf_scene::label::Side, kyf_scene::Rect)> {
    session
        .selected()
        .and_then(|device| session.name_place(&device.id))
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
            let (now, _) = chosen_name(&session).unwrap();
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

/// Un tirage au hasard toujours pareil.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (self.next() % 1_000_000) as f64 / 1e6 * (high - low)
    }

    fn rank(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
}

/// Le siège, les faisceaux, tous les modèles et des réseaux inventés, avec leur nom.
fn every_document() -> Vec<(String, Document)> {
    let wide = samples::generated(50).ok();
    // Le même réseau, tassé : les noms s'y gênent partout.
    let tight = wide.as_ref().and_then(|wide| {
        let devices = wide.devices().iter().cloned().map(|mut device| {
            device.position.x *= 0.4;
            device.position.y *= 0.5;
            device
        });
        Document::new("Tassé", devices.collect(), wide.links().to_vec()).ok()
    });
    let templates = Template::ALL.map(|template| samples::template(template).ok());
    let all: Vec<(String, Document)> = [samples::siege().ok(), samples::bundles().ok(), wide, tight]
        .into_iter()
        .chain([samples::generated(500).ok()])
        .chain(templates)
        .flatten()
        .map(|document| (document.title().to_owned(), document))
        .collect();
    assert_eq!(all.len(), 10);
    all
}

#[test]
fn un_pointeur_immobile_survole_toujours_la_meme_chose() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let mut hovered = 0;
    for (name, document) in every_document() {
        let places: Vec<Point> = document
            .devices()
            .iter()
            .map(|device| Point::new(device.position.x, device.position.y))
            .collect();
        let mut session = Session::new(document);
        session.resize(1_440.0, 900.0);
        for turn in 0..8_000 {
            let zoom = dice.between(0.3, 2.2);
            let middle = dice.rank(places.len());
            let center = places[middle];
            // Parfois rien n'est survolé ni choisi avant, parfois si : le pointeur arrive d'ailleurs. Un câble choisi part de
            // l'équipement du milieu : son étiquette révélée est à portée.
            let document = session.document();
            let device = document.devices()[dice.rank(places.len())].id.clone();
            let near = &document.devices()[middle].id;
            let mut links = document.links().iter();
            let cable = links.find(|link| link.a.device == *near || link.b.device == *near);
            let cable = cable.filter(|_| turn % 4 >= 2).map(|link| link.id.clone());
            // Rien, un équipement, un câble, ou les deux.
            session.select_only((turn % 2 == 0).then_some(device).into_iter().chain(cable));
            look(
                &mut session,
                zoom,
                Point::new(center.x - 720.0 / zoom, center.y - 450.0 / zoom),
            );
            let mut near = || {
                Point::new(
                    720.0 + dice.between(-250.0, 250.0),
                    450.0 + dice.between(-150.0, 150.0),
                )
            };
            let (before, point) = (near(), near());
            session.hover_at(None);
            let chosen = chosen_name(&session);
            session.hover_at((turn % 3 > 0).then_some(before));
            session.hover_at(Some(point));
            let first = session.hovered();
            for _ in 0..4 {
                session.hover_at(Some(point));
                assert_eq!(
                    session.hovered(),
                    first,
                    "{name} à {zoom}, centre {center:?}, {point:?}"
                );
            }
            // Le nom de ce qui est choisi ne bouge pas non plus sous le survol.
            assert_eq!(
                chosen_name(&session),
                chosen,
                "{name} à {zoom}, centre {center:?}, {point:?}"
            );
            hovered += usize::from(first.is_some());
        }
    }
    assert!(hovered > 10_000, "{hovered}");
}

#[test]
fn survoler_un_voisin_ne_deplace_pas_le_nom_de_ce_qui_est_choisi() {
    let mut moved = 0;
    let mut tried = 0;
    for (name, document) in every_document() {
        let links = document.links().to_vec();
        let mut session = Session::new(document);
        session.resize(1_440.0, 900.0);
        for link in links {
            for zoom in [0.34, 0.4, 0.5, 0.6, 0.8] {
                session.select(None);
                session.hover_at(None);
                session.set_view(View {
                    zoom,
                    ..View::default()
                });
                session.select(Some(link.a.device.clone()));
                let chosen = chosen_name(&session);
                let other = session.document().device(&link.b.device).unwrap().position;
                let point = session.view().to_screen(Point::new(other.x, other.y));
                session.hover_at(Some(point));
                tried += 1;
                if chosen_name(&session) != chosen {
                    moved += 1;
                    println!("{name} à {zoom} : {:?}", link.id);
                }
            }
        }
    }
    assert!(tried > 3_000);
    assert_eq!(moved, 0, "sur {tried}");
}
