use super::*;
use kyf_model::{
    Device, End, Interface, Link, Medium, Note, NoteKind, Page, PortMode, PortVlans, Position, Presence,
    Vlan, VlanList,
};
use kyf_scene::Shape;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

/// Trois pages : deux switchs reliés sur la première, SW-Core et un poste sur la deuxième, rien sur la troisième, qui n'a pas de nom.
/// `address` : celle de SW-Core, que citent aussi un nom de page et une note.
fn document(address: &str) -> Document {
    let trunk = |tagged: &str| {
        Some(PortVlans {
            voice: None,
            mode: PortMode::Trunk,
            untagged: None,
            tagged: VlanList::parse(tagged),
        })
    };
    let port = |name: &str| Interface {
        vlans: trunk("30"),
        address: Some(address.to_owned()),
        ..Interface::new(id(name), format!("vers {address}"))
    };
    let device = |name: &str, x: f64, ports: &[&str]| Device {
        address: Some(address.to_owned()),
        interfaces: ports.iter().map(|name| port(name)).collect(),
        ..Device::new(id(name), "switch", name, Position { x, y: 0.0 })
    };
    let mut core = device("SW-Core", 0.0, &["c1", "c2"]);
    core.page = Some(id("p1"));
    core.elsewhere = vec![Presence {
        page: id("p2"),
        position: Position { x: 50.0, y: 90.0 },
    }];
    let mut floor = device("SW-Etage1", 400.0, &["e1"]);
    floor.page = Some(id("p1"));
    let mut desk = device("PC-101", 300.0, &["d1"]);
    desk.page = Some(id("p2"));
    let end = |device: &str, port: &str| End {
        device: id(device),
        interface: Some(id(port)),
    };
    let links = vec![
        Link::new(
            id("l1"),
            end("SW-Core", "c1"),
            end("SW-Etage1", "e1"),
            Medium::Copper,
        ),
        Link {
            page: Some(id("p2")),
            ..Link::new(
                id("l2"),
                end("SW-Core", "c2"),
                end("PC-101", "d1"),
                Medium::Copper,
            )
        },
    ];
    let pages = [
        ("p1", "Vue d'ensemble"),
        ("p2", &*format!("Étage de {address}")),
        ("p3", " "),
    ];
    let pages = pages.map(|(own, name)| Page {
        id: id(own),
        name: name.to_owned(),
    });
    let vlan = Vlan {
        details: None,
        id: id("v30"),
        number: VlanId::new(30).unwrap(),
        name: "Téléphonie".to_owned(),
        color: None,
    };
    let text = format!("Passerelle : {address}\nCarte 02:00:5e:10:00:01");
    let note = Note::new(id("n1"), NoteKind::Text, text, Position { x: 0.0, y: 200.0 });
    Document::paged("Essai", pages.into(), vec![core, floor, desk], links)
        .unwrap()
        .with_vlans(vec![vlan])
        .unwrap()
        .with_notes(vec![note])
        .unwrap()
}

/// Ce schéma, ouvert sur sa première page.
fn opened(whole: Document) -> Session {
    let mut session = Session::new(whole);
    session.resize(900.0, 600.0);
    session
}

/// Fait tous les calculs, comme l'autre fil. Rend ce qui s'est perdu.
fn work(deck: &mut Deck) -> Vec<Lost> {
    let mut lost = Vec::new();
    while let Some(draft) = deck.draft() {
        let ticket = draft.ticket();
        lost.extend(deck.receive(ticket, draft.compute()));
        deck.turn();
    }
    deck.turn();
    lost
}

fn names(deck: &Deck) -> Vec<&str> {
    let devices = deck.session().sheet().devices().iter();
    devices.map(|device| &*device.name).collect()
}

/// Tout ce que le plan écrit, à tous les zooms, et ce qu'une bulle en montrerait. Les renvois aussi.
fn written(session: &Session) -> Vec<String> {
    let items = session.scene().items.iter();
    let exits = items.clone().filter_map(|item| match &item.shape {
        Shape::Exit(exit) => Some(format!("{exit:?}")),
        _ => None,
    });
    let hints = (0..exits.clone().count()).filter_map(|rank| session.exit_hint(rank));
    let exits: Vec<String> = exits.chain(hints).collect();
    let labels = items.filter_map(|item| match &item.shape {
        Shape::Label(label) => Some(label),
        _ => None,
    });
    labels
        .flat_map(|label| {
            [
                Some(format!("{label:?}")),
                label.full.as_deref().map(str::to_owned),
            ]
        })
        .flatten()
        .chain(exits)
        .collect()
}

/// On présente la page que l'on regarde, telle qu'on la voit, et un renvoi mène à une autre. L'autre garde les routes de l'écran.
#[test]
fn on_part_de_la_page_que_l_on_regarde() {
    let mut session = opened(document("10.0.99.1/24"));
    assert!(session.go_to_page(1));
    let mut deck = Deck::new(&session);
    assert_eq!((deck.page(), names(&deck)), (1, vec!["SW-Core", "PC-101"]));
    assert!(Arc::ptr_eq(session.plan(), deck.session().plan()));
    assert!(deck.has(Step::Previous) && deck.has(Step::Next));
    // SW-Core mène à la première page, d'où l'on revient par l'autre bout.
    assert_eq!(deck.session().page_past(0), Some(0));
    deck.go_to(0);
    work(&mut deck);
    assert_eq!((deck.page(), deck.session().page()), (0, 0));
    assert_eq!(deck.session().page_past(0), Some(1));
    assert_eq!(deck.session().page_past(1), None);
    session.go_to_page(0);
    assert_eq!(deck.session().scene(), session.scene());
}

/// Une seule page courante : celle que l'on voit, que l'on exporte, que l'on présente et où l'on suit un VLAN. Annuler y ramène partout.
#[test]
fn tout_parle_de_la_meme_page() {
    let check = |session: &Session, page: usize| {
        let saving = session.saving();
        let mut deck = Deck::new(session);
        work(&mut deck);
        let own = [session.page(), saving.page(), deck.page(), deck.session().page()];
        assert_eq!(own, [page; 4]);
        assert_eq!(**deck.session().sheet(), **session.sheet());
        assert_eq!(saving.sheet, *session.sheet());
        assert_eq!(deck.session().followed(), session.followed());
        assert_eq!(session.followed(), VlanId::new(30));
    };
    let mut session = opened(document("10.0.99.1/24"));
    session.follow(VlanId::new(30));
    session.go_to_page(1);
    check(&session, 1);
    let order = crate::Command::Rename {
        device: id("PC-101"),
        name: "PC-102".to_owned(),
    };
    session.play(&order).unwrap().unwrap();
    session.go_to_page(0);
    check(&session, 0);
    assert!(session.undo().unwrap());
    check(&session, 1);
    session.go_to_page(0);
    assert!(session.redo().unwrap());
    check(&session, 1);
}

#[test]
fn les_pages_se_suivent_et_la_derniere_est_la_derniere() {
    let session = opened(document("10.0.99.1/24"));
    let mut deck = Deck::new(&session);
    assert_eq!(
        (deck.count(), deck.page(), &*deck.name()),
        (3, 0, "Vue d'ensemble")
    );
    assert!(!deck.has(Step::Previous) && deck.has(Step::Next));
    deck.step(Step::Previous);
    work(&mut deck);
    assert_eq!(deck.page(), 0);
    deck.step(Step::Next);
    // Tant que l'autre n'est pas prête, celle-ci reste.
    assert_eq!((deck.page(), names(&deck)), (0, vec!["SW-Core", "SW-Etage1"]));
    work(&mut deck);
    assert_eq!((deck.page(), names(&deck)), (1, vec!["SW-Core", "PC-101"]));
    let places: Vec<f64> = deck
        .session()
        .sheet()
        .devices()
        .iter()
        .map(|own| own.position.y)
        .collect();
    assert_eq!(places, [90.0, 0.0]);
    // Deux pas d'un coup : on compte depuis la page demandée, pas depuis celle qui se voit encore.
    deck.step(Step::First);
    deck.step(Step::Next);
    deck.step(Step::Next);
    work(&mut deck);
    assert_eq!((deck.page(), &*deck.name()), (2, "Page 3"));
    assert!(names(&deck).is_empty() && !deck.has(Step::Next) && !deck.has(Step::Last));
    deck.step(Step::Next);
    work(&mut deck);
    assert_eq!(deck.page(), 2);
    deck.step(Step::First);
    assert!(deck.draft().is_none() && deck.turn().is_some(), "déjà prête");
    deck.go_to(12);
    work(&mut deck);
    assert_eq!(deck.page(), 0);
    assert!(deck.is_settled());
}

/// La première image est celle que l'on regardait : le même plan, sans calcul, et rien n'y change le schéma ouvert.
#[test]
fn presenter_ne_touche_pas_au_schema_ouvert() {
    let mut session = opened(document("10.0.99.1/24"));
    let first = session.document().devices()[0].id.clone();
    session.select(Some(first));
    session.zoom_to(1.7, kyf_scene::Point::new(20.0, 30.0));
    let (version, view, chosen) = (session.version(), session.view(), session.selection().to_vec());
    let mut deck = Deck::new(&session);
    assert!(Arc::ptr_eq(session.plan(), deck.session().plan()));
    assert!(deck.session().selection().is_empty());
    for _ in 0..2 {
        // Même la session que l'on présente refuse tout.
        let own = deck.session_mut();
        let id = own.document().devices()[0].id.clone();
        own.select(Some(id.clone()));
        let name = "Autre".to_owned();
        assert!(own.play(&crate::Command::Rename { device: id, name }).is_err());
        assert!(own.delete_selection().is_err());
        own.select(None);
        own.zoom_step(true);
        deck.step(Step::Next);
        work(&mut deck);
    }
    assert_eq!((session.version(), session.view()), (version, view));
    assert_eq!(session.selection(), chosen);
}

#[test]
fn aucune_adresse_ne_reste_sur_aucune_page() {
    for address in ["10.0.99.1/24", "2001:db8:77::1/64"] {
        let session = opened(document(address));
        let mut deck = Deck::new(&session);
        let bare = address.split('/').next().unwrap();
        assert!(written(deck.session()).iter().any(|text| text.contains(bare)));
        let view = deck.session().view();
        deck.mask(true);
        assert!(!deck.is_masked(), "demandé, mais pas encore fait");
        assert_eq!(work(&mut deck), []);
        assert!(deck.is_masked());
        assert_eq!(deck.session().view(), view);
        for page in 0..3 {
            deck.go_to(page);
            work(&mut deck);
            assert!(deck.is_masked());
            let whole = format!("{:?}", deck.shown.whole);
            let all = written(deck.session()).into_iter().chain([deck.name(), whole]);
            for text in all {
                assert!(!text.contains(bare) && !text.contains("02:00:5e"), "{text}");
            }
            let document = deck.session().sheet();
            assert!(document.devices().iter().all(|device| device.address.is_none()));
        }
        deck.go_to(1);
        work(&mut deck);
        assert_eq!(deck.name(), "Étage de adresse masquée");
        let note = &deck.shown.whole.notes()[0].text;
        assert_eq!(note, "Passerelle : adresse masquée\nCarte adresse masquée");
        deck.mask(false);
        work(&mut deck);
        assert!(!deck.is_masked() && deck.name().contains(bare));
    }
}

/// Les routes restent où elles étaient : cacher les adresses n'efface que du texte.
#[test]
fn cacher_les_adresses_ne_bouge_aucun_cable() {
    let session = Session::new(crate::samples::siege().unwrap());
    let mut deck = Deck::new(&session);
    let cables = |deck: &Deck| {
        let items = deck.session().scene().items.iter();
        let cables = items.filter(|item| matches!(item.shape, Shape::Path { .. }));
        cables.map(|item| format!("{:?}", item.shape)).collect::<Vec<_>>()
    };
    let before = cables(&deck);
    deck.mask(true);
    work(&mut deck);
    assert!(deck.is_masked() && !before.is_empty());
    assert_eq!(cables(&deck), before);
}

#[test]
fn le_vlan_suivi_reste_d_une_page_a_l_autre() {
    let mut session = opened(document("10.0.99.1/24"));
    session.follow(VlanId::new(30));
    let draft = session.draft().unwrap();
    session.receive(draft.compute());
    let mut deck = Deck::new(&session);
    for page in 0..2 {
        deck.go_to(page);
        work(&mut deck);
        let own = deck.session().following().unwrap();
        // Un câble de la page, et celui d'un renvoi.
        assert_eq!((own.vlan.number.number(), own.vlan.cables), (30, 2));
        assert!(deck.session().plan().following().is_some());
    }
    deck.mask(true);
    work(&mut deck);
    assert_eq!(deck.session().followed(), VlanId::new(30));
}

/// Un plan en retard d'un geste se montre d'abord tel qu'il est à l'écran, puis à jour.
#[test]
fn un_changement_arrive_pendant_que_l_on_presente() {
    let mut session = opened(document("10.0.99.1/24"));
    let mut deck = Deck::new(&session);
    deck.mask(true);
    deck.step(Step::Next);
    work(&mut deck);
    // Le fichier est relu : la deuxième page est passée en premier.
    let whole = document("10.0.99.1/24");
    let mut pages = whole.pages().to_vec();
    pages.swap(0, 1);
    let (devices, links) = (whole.devices().to_vec(), whole.links().to_vec());
    session = opened(Document::paged("Relu", pages, devices, links).unwrap());
    deck.follow(&session);
    assert!(deck.is_masked() && !deck.is_settled());
    work(&mut deck);
    assert_eq!((deck.page(), names(&deck)), (0, vec!["SW-Core", "PC-101"]));
    assert!(deck.is_masked() && deck.is_settled());
    // Il n'a plus qu'une page : la dernière qui existe.
    deck.step(Step::Last);
    work(&mut deck);
    session = Session::new(crate::samples::siege().unwrap());
    deck.follow(&session);
    work(&mut deck);
    assert_eq!((deck.page(), deck.count()), (0, 1));
}

/// Le cadrage suit une autre page ou un autre schéma, jamais le masquage ni le même schéma relu.
#[test]
fn ce_qui_arrive_dit_s_il_faut_cadrer() {
    let next = |deck: &mut Deck| {
        loop {
            if let Some(turn) = deck.turn() {
                break (turn.is_other_page, turn.is_other_schema);
            }
            let draft = deck.draft().unwrap();
            let ticket = draft.ticket();
            assert_eq!(deck.receive(ticket, draft.compute()), None);
        }
    };
    let mut deck = Deck::new(&opened(document("198.51.100.7")));
    deck.mask(true);
    assert_eq!(next(&mut deck), (false, false));
    deck.step(Step::Next);
    assert_eq!(next(&mut deck), (true, false));
    deck.follow(&opened(document("198.51.100.7")));
    assert_eq!(next(&mut deck), (false, false), "relu, le même");
    // Deux changements avant la première image : le second seul ne suffit pas à l'oublier.
    deck.follow(&opened(document("198.51.100.8")));
    deck.follow(&opened(document("198.51.100.8")));
    assert_eq!(next(&mut deck), (false, true));
    deck.mask(false);
    assert_eq!(next(&mut deck), (false, false));
    // La même page, passée en premier, n'en est pas une autre.
    let whole = document("198.51.100.8");
    let mut pages = whole.pages().to_vec();
    pages.swap(0, 1);
    let (devices, links) = (whole.devices().to_vec(), whole.links().to_vec());
    let moved = Document::paged("Essai", pages.clone(), devices.clone(), links.clone()).unwrap();
    deck.follow(&opened(moved));
    assert_eq!(next(&mut deck), (false, true));
    assert_eq!(deck.page(), 0);
    // Celle que l'on voyait n'existe plus : celle qui prend sa place en est une autre, même à son rang.
    pages[0].id = id("p9");
    let move_to = |own: &ObjectId| if *own == id("p2") { id("p9") } else { own.clone() };
    let mut devices = devices;
    for device in &mut devices {
        device.page = device.page.as_ref().map(move_to);
        for place in &mut device.elsewhere {
            place.page = move_to(&place.page);
        }
    }
    let mut links = links;
    for link in &mut links {
        link.page = link.page.as_ref().map(move_to);
    }
    deck.follow(&opened(Document::paged("Essai", pages, devices, links).unwrap()));
    assert_eq!(next(&mut deck), (true, true));
}

/// Un calcul qui échoue laisse ce que l'on voit, et le dit : le bouton ne ment pas.
#[test]
fn ce_qui_echoue_se_dit_et_ne_recommence_pas() {
    let session = opened(document("10.0.99.1/24"));
    let mut deck = Deck::new(&session);
    deck.mask(true);
    let ticket = deck.draft().unwrap().ticket();
    assert_eq!(deck.receive(ticket, None), Some(Lost::Mask));
    assert!(deck.turn().is_none() && !deck.is_masked());
    deck.step(Step::Next);
    let ticket = deck.draft().unwrap().ticket();
    assert_eq!(deck.receive(ticket, None), Some(Lost::Page));
    assert_eq!(deck.page(), 0);
    assert!(deck.draft().is_none(), "la même page échouerait encore");
}

/// Le statut de plusieurs équipements se règle d'un seul pas depuis une page, et se voit sur toutes les leurs, présentées ou non.
#[test]
fn un_statut_se_voit_sur_chaque_page() {
    let marks = |session: &Session| {
        let items = session.scene().items.iter();
        let marked = items.filter(|item| matches!(&item.shape, Shape::Icon { mark: Some(_), .. }));
        let own = marked.map(|item| item.object.to_string());
        own.collect::<Vec<String>>()
    };
    let redraw = |session: &mut Session| {
        if let Some(draft) = session.draft() {
            assert!(session.receive(draft.compute()));
        }
    };
    let mut session = opened(document("10.0.99.1/24"));
    session.go_to_page(1);
    let before = session.document().clone();
    let order = crate::Command::SetDetail {
        objects: ["SW-Core", "PC-101"].map(id).into(),
        detail: crate::details::Detail::Status(kyf_model::Status::Down),
    };
    session.play(&order).unwrap().unwrap();
    assert_eq!(session.page(), 1);
    for (page, names) in [(1, &["SW-Core", "PC-101"][..]), (0, &["SW-Core"])] {
        session.go_to_page(page);
        redraw(&mut session);
        assert_eq!(marks(&session), names);
        let mut deck = Deck::new(&session);
        assert_eq!(marks(deck.session()), names);
        deck.go_to(1 - page);
        work(&mut deck);
        assert_eq!(marks(deck.session()).len(), 3 - names.len());
    }
    // Un seul pas, qui ramène à la page où il a été fait.
    assert!(session.undo().unwrap());
    redraw(&mut session);
    assert_eq!((session.page(), session.document()), (1, &before));
    assert!(marks(&session).is_empty());
}
