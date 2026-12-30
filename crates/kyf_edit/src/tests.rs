use super::*;
use kyf_model::{Aggregate, Device, End, Interface, Landing, Link, MAX_COORDINATE, Medium};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn ids(texts: &str) -> Vec<ObjectId> {
    texts.split_whitespace().map(id).collect()
}

fn at(x: f64, y: f64) -> Position {
    Position { x, y }
}

/// Trois équipements en ligne. `ab` a un point de passage, `bc` un palier, et `b` réunit ses deux interfaces.
fn document() -> Document {
    let devices = ["a", "b", "c"].iter().enumerate().map(|(rank, name)| Device {
        interfaces: ["i1", "i2"].map(|port| Interface::new(id(port), port)).to_vec(),
        ..Device::new(
            id(name),
            "switch",
            name.to_uppercase(),
            at(100.0 * rank as f64, 0.0),
        )
    });
    let end = |device: &str, port: &str| End {
        device: id(device),
        interface: Some(id(port)),
    };
    let mut ab = Link::new(id("ab"), end("a", "i1"), end("b", "i1"), Medium::Copper);
    ab.waypoints = vec![at(50.0, 47.3)];
    ab.bend = Some(12.0);
    let mut bc = Link::new(id("bc"), end("b", "i2"), end("c", "i1"), Medium::Copper);
    bc.landing = Some(Landing::Vertical(150.0));
    let aggregate = Aggregate::new(id("po"), id("b"), "Po1", ids("i1 i2"));
    Document::new("Essai", devices.collect(), vec![ab, bc])
        .unwrap()
        .with_aggregates(vec![aggregate])
        .unwrap()
}

fn shift(objects: &str, x: f64, y: f64) -> Command {
    Command::Move {
        objects: ids(objects),
        by: at(x, y),
    }
}

fn delete(objects: &str) -> Command {
    Command::Delete {
        objects: ids(objects),
    }
}

fn planned(document: &Document, command: &Command) -> Transaction {
    plan(document, command, &mut Ids::seeded(1)).unwrap()
}

fn done(document: &Document, command: &Command) -> Document {
    document.apply(&planned(document, command).patch).unwrap()
}

#[test]
fn un_seul_bout_deplace_laisse_le_trace() {
    let start = document();
    let next = done(&start, &shift("a", 20.0, -40.0));
    assert_eq!(next.devices()[0].position, at(20.0, -40.0));
    assert_eq!(next.devices()[1..], start.devices()[1..]);
    assert_eq!(next.links(), start.links());
}

#[test]
fn les_deux_bouts_deplaces_emportent_le_trace() {
    let next = done(&document(), &shift("c b a", 20.0, -7.3));
    assert_eq!(next.links()[0].waypoints, [at(70.0, 40.0)]);
    assert_eq!(next.links()[0].bend, Some(12.0));
    // Un segment vertical ne suit que de côté.
    assert_eq!(next.links()[1].landing, Some(Landing::Vertical(170.0)));
}

#[test]
fn une_place_decalee_tombe_juste() {
    let mut place = document();
    for by in [47.3, -7.3, 0.1, 0.2, -40.3] {
        place = done(&place, &shift("a", by, by));
    }
    assert_eq!(place, document());
    assert!(place.devices()[0].position.x.is_sign_positive());
}

#[test]
fn au_bord_du_plan_le_groupe_s_arrete_d_un_bloc() {
    let start = document();
    let far = done(&start, &shift("a b c", 1e9, f64::MIN));
    let places: Vec<f64> = far.devices().iter().map(|device| device.position.x).collect();
    assert_eq!(
        places,
        [MAX_COORDINATE - 200.0, MAX_COORDINATE - 100.0, MAX_COORDINATE]
    );
    assert_eq!(far.devices()[0].position.y, -MAX_COORDINATE);
    assert_eq!(
        far.links()[0].waypoints,
        [at(MAX_COORDINATE - 150.0, -MAX_COORDINATE + 47.3)]
    );
    // Il n'y a plus de place : rien ne change.
    assert!(planned(&far, &shift("a b c", 20.0, 0.0)).patch.is_empty());
    let left = reach(&start, &ids("a c"), at(1e9, 20.0));
    assert_eq!(left, Ok(at(MAX_COORDINATE - 200.0, 20.0)));
}

#[test]
fn un_cable_seul_ou_aucun_choix_ne_bouge_pas() {
    for command in [
        shift("ab", 20.0, 0.0),
        shift("", 20.0, 0.0),
        shift("a", 0.0, 0.0),
        delete(""),
    ] {
        assert_eq!(planned(&document(), &command), Transaction::default());
    }
}

#[test]
fn un_equipement_part_avec_ses_cables_et_ses_agregats() {
    let start = document();
    // Le câble choisi avec son équipement ne compte qu'une fois.
    let transaction = planned(&start, &delete("ab b"));
    let next = start.apply(&transaction.patch).unwrap();
    assert_eq!(next.devices().len(), 2);
    assert!(next.links().is_empty() && next.aggregates().is_empty());
    let pair = |a: &str, b: &str| [a.to_owned(), b.to_owned()];
    let expected = Report {
        devices: vec!["B".to_owned()],
        links: vec![pair("A", "B"), pair("B", "C")],
        aggregates: vec!["Po1".to_owned()],
        ..Report::default()
    };
    assert_eq!(transaction.report, expected);
    assert_eq!(next.apply(&transaction.patch.reversed()).unwrap(), start);
}

/// Le même document, avec ces équipements verrouillés.
fn locked(names: &str) -> Document {
    let start = document();
    let names = ids(names);
    let devices = start.devices().iter().cloned().map(|device| Device {
        locked: names.contains(&device.id),
        ..device
    });
    Document::new("Essai", devices.collect(), start.links().to_vec())
        .unwrap()
        .with_aggregates(start.aggregates().to_vec())
        .unwrap()
}

#[test]
fn un_equipement_verrouille_ne_bouge_pas() {
    let start = locked("b");
    let next = done(&start, &shift("a b c", 20.0, 0.0));
    let places: Vec<f64> = next.devices().iter().map(|device| device.position.x).collect();
    assert_eq!(places, [20.0, 100.0, 220.0]);
    // Un seul bout a bougé : les tracés restent.
    assert_eq!(next.links(), start.links());
    assert!(planned(&start, &shift("b", 20.0, 0.0)).patch.is_empty());
    // Sa place ne retient pas non plus les autres au bord du plan.
    let left = reach(&start, &ids("a b"), at(1e9, 0.0));
    assert_eq!(left, Ok(at(MAX_COORDINATE, 0.0)));
}

#[test]
fn un_equipement_verrouille_ne_part_pas() {
    let start = locked("a");
    let alone = planned(&start, &delete("a"));
    assert!(alone.patch.is_empty());
    assert_eq!(alone.report.locked, ["A"]);
    // Il garde ses câbles, sauf ceux de ce qui part.
    let transaction = planned(&start, &delete("c a"));
    let next = start.apply(&transaction.patch).unwrap();
    assert_eq!(next.devices(), &start.devices()[..2]);
    assert_eq!(next.links(), &start.links()[..1]);
    assert_eq!(transaction.report.devices, ["C"]);
    assert_eq!(transaction.report.locked, ["A"]);
    assert_eq!(next.aggregates(), start.aggregates());
    // Ses câbles choisis partent.
    assert_eq!(done(&start, &delete("a ab")).links(), &start.links()[1..]);
}

#[test]
fn un_cable_part_seul() {
    let start = document();
    let transaction = planned(&start, &delete("ab"));
    let next = start.apply(&transaction.patch).unwrap();
    assert_eq!(next.devices(), start.devices());
    assert_eq!(next.aggregates(), start.aggregates());
    assert_eq!(next.links(), &start.links()[1..]);
    assert_eq!(
        (transaction.report.devices.len(), transaction.report.links.len()),
        (0, 1)
    );
}

#[test]
fn une_commande_impossible_est_refusee_en_entier() {
    let start = document();
    let refused = |command: Command| plan(&start, &command, &mut Ids::seeded(1)).unwrap_err();
    assert_eq!(refused(delete("a z y")), Refusal::UnknownObject(id("z")));
    // Un agrégat ne se choisit pas : il suit son équipement.
    assert_eq!(refused(shift("a po", 20.0, 0.0)).code(), "EDT-001");
    for by in [f64::NAN, f64::INFINITY] {
        assert_eq!(refused(shift("a", 0.0, by)).code(), "EDT-002");
    }
}

#[test]
fn les_identifiants_tires_sont_libres() {
    let mut taken = Ids::taken(&document());
    assert_eq!(taken, ids("a b c ab bc po").into_iter().collect());
    let first = Ids::seeded(7).draw("d", &mut taken);
    assert_eq!(first.as_str().len(), "d_".len() + 13);
    assert!(first.as_str().starts_with("d_"));
    // Le même tirage évite ce qu'il a déjà donné.
    let second = Ids::seeded(7).draw("d", &mut taken);
    assert_ne!(first, second);
    assert_eq!(taken.len(), 8);
    let one = |mut ids: Ids| ids.draw("l", &mut HashSet::new());
    assert_ne!(one(Ids::random()), one(Ids::random()));
}

/// Un document, son historique et sa sélection, comme les tiendra une session.
struct Desk {
    document: Document,
    history: History,
    selection: Vec<ObjectId>,
}

impl Desk {
    fn new(history: History) -> Self {
        Self {
            document: document(),
            history,
            selection: ids("a"),
        }
    }

    /// Décale `a` vers la droite ; dans un geste, s'il est donné.
    fn push(&mut self, by: f64, gesture: Option<u64>) {
        let patch = planned(&self.document, &shift("a", by, 0.0)).patch;
        self.document = self.document.apply(&patch).unwrap();
        let (before, after) = (self.selection.clone(), self.selection.clone());
        match gesture {
            Some(gesture) => {
                self.history.push_joined(gesture, patch, before, after);
            }
            None => self.history.push(patch, before, after),
        }
    }

    fn undo(&mut self) -> bool {
        let restored = self.history.undo(&self.document).unwrap();
        self.keep(restored)
    }

    fn redo(&mut self) -> bool {
        let restored = self.history.redo(&self.document).unwrap();
        self.keep(restored)
    }

    fn keep(&mut self, restored: Option<Restored>) -> bool {
        let found = restored.is_some();
        if let Some(restored) = restored {
            self.document = restored.document;
            self.selection = restored.selection;
        }
        found
    }

    fn place(&self) -> f64 {
        self.document.devices()[0].position.x
    }
}

#[test]
fn deux_cents_pas_s_annulent_puis_se_retablissent() {
    let mut desk = Desk::new(History::default());
    for _ in 0..=MAX_STEPS {
        desk.push(20.0, None);
    }
    let last = desk.document.clone();
    assert_eq!((0..=MAX_STEPS).filter(|_| desk.undo()).count(), MAX_STEPS);
    assert_eq!(desk.place(), 20.0);
    assert!(!desk.history.can_undo() && desk.history.can_redo());
    while desk.redo() {}
    assert_eq!(desk.document, last);
}

#[test]
fn une_nouvelle_action_oublie_ce_qui_etait_annule() {
    let mut desk = Desk::new(History::default());
    desk.push(20.0, None);
    desk.undo();
    // Sans effet : « Rétablir » reste.
    desk.push(0.0, None);
    desk.push(0.0, Some(1));
    assert!(desk.history.can_redo() && !desk.history.can_undo());
    desk.push(40.0, None);
    assert!(!desk.history.can_redo());
    desk.undo();
    assert_eq!(desk.place(), 0.0);
}

#[test]
fn une_fleche_tenue_fait_un_seul_pas() {
    let mut desk = Desk::new(History::default());
    for _ in 0..10 {
        desk.push(20.0, Some(1));
    }
    desk.history.close();
    desk.push(20.0, Some(1));
    assert_eq!(desk.place(), 220.0);
    assert!(desk.undo());
    assert_eq!(desk.place(), 200.0);
    // Annuler termine le geste : la répétition suivante n'agrandit pas un pas plus ancien.
    desk.push(1.0, Some(1));
    assert!(desk.undo() && desk.undo());
    assert_eq!(desk.place(), 0.0);
    assert!(!desk.undo());
}

#[test]
fn un_autre_geste_ou_une_autre_selection_fait_un_autre_pas() {
    let mut desk = Desk::new(History::default());
    desk.push(20.0, Some(1));
    desk.push(20.0, Some(2));
    desk.selection = ids("b a");
    desk.push(20.0, Some(2));
    assert!(desk.undo());
    assert_eq!(desk.selection, ids("b a"));
    assert!(desk.undo());
    assert_eq!(desk.selection, ids("a"));
    assert!(desk.undo() && !desk.undo());
}

#[test]
fn un_geste_revenu_au_depart_ne_laisse_aucun_pas() {
    let mut desk = Desk::new(History::default());
    desk.push(20.0, None);
    desk.push(20.0, Some(1));
    desk.push(-20.0, Some(1));
    // Le même geste repart : il ne doit pas grossir le pas d'avant, qui n'est pas à lui.
    desk.push(5.0, Some(1));
    assert!(desk.undo());
    assert_eq!(desk.place(), 20.0);
    assert!(desk.undo() && !desk.undo());
    assert_eq!(desk.place(), 0.0);
}

#[test]
fn les_pas_les_plus_lourds_chassent_les_plus_anciens() {
    let mut alone = Desk::new(History::default());
    alone.push(20.0, None);
    let one = alone.history.weight();
    assert!(one > 0);
    // Un pas trop lourd à lui seul reste ; avec de la place pour trois et demi, il en reste trois.
    for (room, expected) in [(1, 1), (one * 7 / 2, 3)] {
        let mut desk = Desk::new(History::with_limits(MAX_STEPS, room));
        for _ in 0..9 {
            desk.push(20.0, None);
        }
        assert!(desk.history.weight() <= room.max(one));
        assert_eq!((0..9).filter(|_| desk.undo()).count(), expected);
    }
}

#[test]
fn un_historique_sur_le_mauvais_document_ne_change_rien() {
    let mut desk = Desk::new(History::default());
    desk.push(20.0, None);
    let good = std::mem::replace(&mut desk.document, document());
    assert_eq!(desk.history.undo(&desk.document).unwrap_err().code(), "MDL-008");
    assert!(desk.history.can_undo() && !desk.history.can_redo());
    desk.document = good;
    assert!(desk.undo());
    assert_eq!(desk.document, document());
}

/// Un mot gardé par chaque pas.
#[derive(Debug, Default, PartialEq)]
struct Word(&'static str);

impl Extra for Word {
    fn weight(&self) -> usize {
        self.0.len()
    }
}

#[test]
fn chaque_pas_garde_ce_qu_on_lui_confie() {
    let mut document = document();
    let mut history: History<Word> = History::default();
    let mut push = |history: &mut History<Word>, by: f64, gesture: u64| {
        let patch = planned(&document, &shift("a", by, 0.0)).patch;
        document = document.apply(&patch).unwrap();
        history.push_joined(gesture, patch, Vec::new(), Vec::new())
    };
    let write = |history: &mut History<Word>, word| {
        history.revise(|last, _| last.unwrap().0 = word);
    };
    history.revise(|last, next| assert!(last.is_none() && next.is_none()));
    push(&mut history, 20.0, 1);
    let bare = history.weight();
    write(&mut history, "un");
    assert_eq!(history.weight(), bare + 2);
    // Le même geste garde son mot ; un autre a le sien.
    push(&mut history, 20.0, 1);
    push(&mut history, 20.0, 2);
    assert_eq!(history.around(), (Some(&Word("")), None));
    write(&mut history, "deux");
    // Le geste revenu à son départ rend le sien.
    assert_eq!(push(&mut history, -20.0, 2), Some(Word("deux")));
    assert_eq!(history.around(), (Some(&Word("un")), None));
    assert_eq!(history.weight(), bare + 2);
    history.undo(&document).unwrap().unwrap();
    assert_eq!(history.around(), (None, Some(&Word("un"))));
    history.revise(|last, next| {
        assert!(last.is_none());
        next.unwrap().0 = "";
    });
    assert_eq!(history.weight(), bare);
}
