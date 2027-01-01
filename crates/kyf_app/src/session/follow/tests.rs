use super::*;
use crate::exporting::mask::Hidden;
use crate::exporting::{Backdrop, Format, Sight, Subject, Wish, make};
use crate::following::known;
use crate::samples;
use kyf_edit::{Command, VlanSetting};
use kyf_format::{Access, Kept};
use kyf_model::{
    Aggregate, Device, Document, End, Interface, LabelSettings, Link, Medium, ObjectId, Page, PortMode,
    PortVlans, Position, Presence, VlanList,
};
use kyf_scene::Shape;

fn vlan(number: u16) -> VlanId {
    VlanId::new(number).unwrap()
}

fn settle(session: &mut Session) {
    while let Some(draft) = session.draft() {
        assert!(session.receive(draft.compute()));
    }
}

/// Les textes posés sur les câbles.
fn cables(session: &Session) -> Vec<String> {
    let items = session.scene().items.iter();
    let labels = items.filter_map(|item| match &item.shape {
        Shape::Label(label) if label.frame.is_some() => Some(label.lines[0].text().to_owned()),
        _ => None,
    });
    labels.collect()
}

/// Le premier VLAN que quelques câbles portent, et pas tous.
fn some(session: &Session) -> VlanId {
    let most = session.document().links().len();
    let known = known(session.document(), session.document());
    let one = known.iter().find(|one| one.cables > 0 && one.cables < most);
    one.unwrap().number
}

#[test]
fn suivre_un_vlan_n_ecrit_rien_et_ne_bouge_rien() {
    let mut session = Session::new(samples::siege().unwrap());
    let (version, before) = (session.version(), session.saving().bytes(None).unwrap());
    let (document, scene) = (session.document().clone(), session.scene().clone());
    let own = some(&session);
    session.follow(Some(own));
    assert!(
        session.plan().following().is_none(),
        "le plan suit un instant plus tard"
    );
    settle(&mut session);
    assert_eq!(session.plan().following().unwrap().vlan.number, own);
    assert!(session.scene() != &scene);
    // Rien d'écrit, rien à annuler, et les traits et les icônes restent où ils sont.
    assert_eq!(session.version(), version);
    assert!(!session.can_undo() && !session.is_changed());
    assert!(session.saving().bytes(None).unwrap() == before);
    assert!(*session.document() == document);
    let drawn = |scene: &kyf_scene::Scene| {
        let items = scene.items.iter();
        let items = items.filter(|item| !matches!(item.shape, Shape::Label(_)));
        items.cloned().collect::<Vec<_>>()
    };
    assert!(drawn(session.scene()) == drawn(&scene));
    // Seul le VLAN suivi s'écrit sur les câbles.
    let said = cables(&session);
    let number = own.to_string();
    assert!(!said.is_empty());
    assert!(
        said.iter()
            .all(|text| text.contains(&number) && !text.contains(" · ")),
        "{said:?}"
    );
    // En revenir rend le premier plan, au détail près.
    session.follow(None);
    settle(&mut session);
    assert!(session.scene() == &scene && session.plan().pale().is_empty());
}

#[test]
fn ce_ou_il_ne_passe_pas_palit_sauf_ce_qui_ressort() {
    let mut session = Session::new(samples::siege().unwrap());
    session.resize(1280.0, 800.0);
    let own = some(&session);
    session.follow(Some(own));
    settle(&mut session);
    let passing = session.following().unwrap().clone();
    let plan = Arc::clone(session.plan());
    let all: Vec<Target> = (0..session.document().devices().len())
        .map(Target::Device)
        .collect();
    let pale: Vec<Target> = all
        .iter()
        .copied()
        .filter(|one| session.is_pale(Some(*one)))
        .collect();
    assert_eq!(all.len() - pale.len(), passing.devices);
    assert!(!session.is_pale(None));
    // Ce que l'on choisit ressort ; ses câbles où le VLAN ne passe pas, non.
    let alone = pale.iter().find_map(|one| {
        let Target::Device(rank) = one else { return None };
        let id = &session.document().devices()[*rank].id;
        let links = session.document().links().iter();
        let link = links
            .clone()
            .find(|link| link.a.device == *id || link.b.device == *id)?;
        Some((id.clone(), *one, plan.target(link.id.as_str())?))
    });
    let (id, device, cable) = alone.unwrap();
    session.select(Some(id.clone()));
    assert!(!session.is_pale(Some(device)) && session.is_pale(Some(cable)));
    session.select(Some(session.objects(cable)[0].clone()));
    assert!(!session.is_pale(Some(cable)));
    // Les éléments de la scène disent la même chose, sans le survol ni le choix.
    let items = plan.pale();
    assert_eq!(items.len(), plan.scene().items.len());
    assert!(items.iter().any(|is| *is) && items.iter().any(|is| !is));
}

#[test]
fn il_se_suit_aussi_en_lecture_seule() {
    let memory = kyf_layout::Hints::default();
    let document = samples::siege().unwrap();
    let mut session = Session::reopened(document, &memory, Kept::default(), Access::Write);
    session.freeze(true);
    let own = some(&session);
    session.follow(Some(own));
    settle(&mut session);
    assert_eq!(session.followed(), Some(own));
    assert!(session.plan().following().is_some());
}

#[test]
fn tout_reste_modifiable_et_un_vlan_disparu_rend_la_vue_physique() {
    let mut session = Session::new(samples::siege().unwrap());
    let number = vlan(3_777);
    session.follow(Some(number));
    assert_eq!(session.followed(), None, "le schéma ne l'a pas");
    // Un câble le porte, puis on le suit.
    let objects = vec![session.document().links()[0].id.clone()];
    let setting = VlanSetting::Access(Some(number));
    session.play(&Command::SetLinkVlans { objects, setting }).unwrap();
    session.follow(Some(number));
    settle(&mut session);
    assert!(session.following().unwrap().vlan.cables > 0);
    // Déplacer un équipement garde la vue.
    let objects: Vec<ObjectId> = vec![session.document().devices()[0].id.clone()];
    let by = Position { x: 40.0, y: 0.0 };
    session.play(&Command::Move { objects, by }).unwrap();
    settle(&mut session);
    assert!(session.followed().is_some() && session.plan().following().is_some());
    session.undo().unwrap();
    assert!(session.followed().is_some());
    // Annuler le réglage le fait disparaître.
    session.undo().unwrap();
    assert_eq!(session.followed(), None);
    settle(&mut session);
    assert!(session.plan().following().is_none());
}

#[test]
fn un_plan_perime_ne_remplace_pas_celui_que_l_on_suit() {
    let mut session = Session::new(samples::siege().unwrap());
    let known = known(session.document(), session.document());
    let mut carried = known.iter().filter(|one| one.cables > 0).map(|one| one.number);
    let (first, second) = (carried.next().unwrap(), carried.next().unwrap());
    session.follow(Some(first));
    let late = session.draft().unwrap();
    session.follow(Some(second));
    assert!(!session.receive(late.compute()));
    settle(&mut session);
    assert_eq!(session.plan().following().unwrap().vlan.number, second);
    let again = {
        session.follow(None);
        session.follow(Some(second));
        session.draft()
    };
    assert!(again.is_none(), "il est déjà à l'écran");
}

#[test]
fn le_meme_schema_relu_garde_la_vue() {
    let mut session = Session::new(samples::siege().unwrap());
    let own = some(&session);
    session.follow(Some(own));
    let mut other = Session::new(session.document().clone());
    other.look_like(&session);
    assert_eq!(other.followed(), Some(own));
}

/// On regarde la première page. Un VLAN que seule une autre porte est dans la liste, et se suit : rien ici. Celui d'un câble qui la quitte
/// s'y compte : son renvoi le dit.
#[test]
fn un_vlan_d_une_autre_page_est_dans_la_liste_et_se_suit() {
    let mut devices = samples::siege().unwrap().devices()[..4].to_vec();
    // Assez loin pour que l'image écrive sur le câble.
    devices[1].position.x = devices[0].position.x + 900.0;
    let mut links = Vec::new();
    for (rank, (a, b, number)) in [(0, 1, 20), (1, 2, 50), (2, 3, 70)].into_iter().enumerate() {
        let port = ObjectId::new(format!("essai-{rank}"));
        let [a, b] = [a, b].map(|device: usize| {
            let vlans = PortVlans {
                untagged: VlanId::new(number),
                ..PortVlans::default()
            };
            devices[device].interfaces.push(Interface {
                vlans: Some(vlans),
                ..Interface::new(port.clone(), "essai")
            });
            End {
                device: devices[device].id.clone(),
                interface: Some(port.clone()),
            }
        });
        let id = ObjectId::new(format!("l{rank}"));
        links.push(Link::new(id, a, b, Medium::Copper));
    }
    let pages = ["p1", "p2", "p3"].map(|name| Page {
        id: ObjectId::new(name),
        name: name.to_owned(),
    });
    devices[1].elsewhere = vec![Presence {
        page: pages[1].id.clone(),
        position: Position { x: 0.0, y: 0.0 },
    }];
    devices[2].page = Some(pages[1].id.clone());
    devices[3].page = Some(pages[2].id.clone());
    // Le nom de l'agrégat ressemble à une adresse : le plan ne l'écrit que dans la vue physique.
    let mut group = Aggregate::new(
        ObjectId::new("po"),
        devices[0].id.clone(),
        "10.77.13.9",
        vec![ObjectId::new("essai-0")],
    );
    group.vlans = Some(PortVlans {
        untagged: VlanId::new(20),
        ..PortVlans::default()
    });
    let document = Document::paged("Plan", pages.to_vec(), devices, links)
        .unwrap()
        .with_aggregates(vec![group])
        .unwrap()
        .with_labels(LabelSettings {
            compact: true,
            ..LabelSettings::default()
        });
    let bytes = Session::new(document).saving().bytes(None).unwrap();
    let mut session = crate::files::open(&bytes).unwrap().session;
    assert_eq!(session.plan().document().links().len(), 1);
    let found: Vec<_> = session
        .vlans()
        .iter()
        .map(|one| (one.number.number(), one.cables))
        .collect();
    assert_eq!(found, [(20, 1), (50, 1), (70, 0)]);
    session.follow(Some(vlan(70)));
    settle(&mut session);
    let passing = session.following().unwrap();
    assert_eq!(passing.summary(false), "Rien sur cette page");
    assert!(session.plan().pale().iter().all(|is| *is));
    // L'image aussi le suit, masquée ou non.
    let addresses = [false, true].map(|is_hidden| {
        let wish = Wish {
            format: Format::Svg,
            backdrop: Backdrop::Light,
            hidden: Hidden {
                names: is_hidden,
                addresses: is_hidden,
            },
            following: Some(vlan(70)),
        };
        let subject = Subject {
            saving: session.saving(),
            name: "essai".to_owned(),
        };
        let made = make(&subject, wish, Sight::default(), &|| false).unwrap();
        let svg = String::from_utf8(made.bytes.to_vec()).unwrap();
        assert!(svg.contains("-pale"), "{is_hidden}");
        made.addresses
    });
    assert_eq!(addresses[0], addresses[1], "ce qu'elle montrerait sans masque");
    assert!(!session.vlans().is_empty());
    session.follow(Some(vlan(60)));
    assert_eq!(session.followed(), None, "aucune page ne l'a");
}

/// Quatre switchs sur trois pages. Le câble du 20 part de la première page, celui du 30 de la deuxième et
/// n'y est noté que d'un côté.
fn chained() -> Document {
    let pages = ["p1", "p2", "p3"].map(|name| Page {
        id: ObjectId::new(name),
        name: format!("Étage {name}"),
    });
    let mut devices: Vec<Device> = ["SW-A", "SW-B", "SW-C", "SW-D"]
        .iter()
        .enumerate()
        .map(|(rank, name)| {
            let place = Position {
                x: 500.0 * rank as f64,
                y: 0.0,
            };
            Device::new(ObjectId::new(*name), "switch", *name, place)
        })
        .collect();
    // A et D sur la première page, B sur la deuxième, C sur la troisième.
    devices[1].page = Some(pages[1].id.clone());
    devices[2].page = Some(pages[2].id.clone());
    let noted = |list: &str| PortVlans {
        mode: PortMode::Trunk,
        tagged: VlanList::parse(list),
        ..PortVlans::default()
    };
    let cables = [(0, "20", 1, "20"), (1, "20,30", 2, "20"), (0, "20", 3, "20")];
    let mut links = Vec::new();
    for (rank, (a, sent, b, taken)) in cables.into_iter().enumerate() {
        let [a, b] = [(a, sent, "x"), (b, taken, "y")].map(|(device, list, side)| {
            let device: &mut Device = &mut devices[device];
            let port = ObjectId::new(format!("{side}{rank}"));
            device.interfaces.push(Interface {
                vlans: Some(noted(list)),
                ..Interface::new(port.clone(), "essai")
            });
            End {
                device: device.id.clone(),
                interface: Some(port),
            }
        });
        links.push(Link::new(ObjectId::new(format!("l{rank}")), a, b, Medium::Copper));
    }
    Document::paged("Chaîne", pages.to_vec(), devices, links).unwrap()
}

/// Ce que dit chaque renvoi de la page, et s'il pâlit.
fn exits(session: &Session) -> Vec<(Option<String>, bool)> {
    let items = session.scene().items.iter();
    let exits = items.filter_map(|item| match &item.shape {
        Shape::Exit(exit) => Some(exit.tag.as_ref().map(|tag| tag.whole.text().to_owned())),
        _ => None,
    });
    let is_pale = |rank: usize| session.is_pale(Some(Target::Exit(rank)));
    exits
        .enumerate()
        .map(|(rank, tag)| (tag, is_pale(rank)))
        .collect()
}

/// Le VLAN suivi le reste d'une page à l'autre, et chaque page le montre dès qu'elle paraît : ses renvois aussi.
#[test]
fn aller_a_une_autre_page_suit_le_meme_vlan() {
    let mut session = Session::new(chained());
    session.resize(1280.0, 800.0);
    let physical = session.scene().clone();
    let says = |text: &str, is_pale: bool| (Some(text.to_owned()), is_pale);
    session.follow(Some(vlan(30)));
    settle(&mut session);
    assert_eq!(session.following().unwrap().summary(false), "Rien sur cette page");
    // Le renvoi de la première page n'a que le 20 : il pâlit, et n'écrit rien.
    assert_eq!(exits(&session), [(None, true)]);
    assert!(session.plan().pale().iter().all(|is| *is));
    for turn in 0..2 {
        assert!(session.go_to_page(1));
        assert!(
            session.draft().is_none(),
            "tour {turn} : la page se montre déjà ainsi"
        );
        assert_eq!(session.followed(), Some(vlan(30)));
        assert_eq!(
            session.following().unwrap().summary(false),
            "1 câble, 1 d'un seul côté"
        );
        let found = exits(&session);
        assert_eq!(found, [(None, true), says("T 30, côté SW-B seulement", false)]);
        assert!(!session.is_pale(Some(Target::Device(0))));
        // Les éléments de la scène disent la même chose : c'est ce que lit une image.
        let pale = session.plan().pale();
        let items = session.scene().items.iter().zip(&pale);
        let items = items.filter(|(item, _)| matches!(item.shape, Shape::Exit(_)));
        assert_eq!(items.map(|(_, is)| *is).collect::<Vec<_>>(), [true, false]);
        assert!(session.go_to_page(0));
        assert!(session.draft().is_none());
    }
    // Un autre VLAN, choisi ailleurs : aucune page déjà vue ne garde celui d'avant.
    session.go_to_page(1);
    session.follow(Some(vlan(20)));
    settle(&mut session);
    session.go_to_page(0);
    assert!(session.draft().is_none());
    assert_eq!(session.plan().following().unwrap().vlan.number, vlan(20));
    assert_eq!(exits(&session), [says("T 20", false)]);
    // Revenu à la vue physique, de même.
    session.follow(None);
    settle(&mut session);
    assert!(session.scene() == &physical);
    session.go_to_page(1);
    assert!(session.draft().is_none() && session.plan().following().is_none());
    assert!(session.plan().pale().is_empty());
}

/// Une grande page garde son ancien plan à l'écran : il en demande un autre si le VLAN a changé entre-temps.
#[test]
fn une_grande_page_refait_son_plan_pour_le_vlan_suivi() {
    let mut document = chained();
    let mut devices = document.devices().to_vec();
    devices.extend((0..1_001).map(|rank| {
        let place = Position {
            x: 120.0 * f64::from(rank % 40),
            y: 400.0 + 120.0 * f64::from(rank / 40),
        };
        Device::new(ObjectId::new(format!("n{rank}")), "poste-travail", "PC", place)
    }));
    let (pages, links) = (document.pages().to_vec(), document.links().to_vec());
    document = Document::paged("Grand", pages, devices, links).unwrap();
    let mut session = Session::new(document);
    session.go_to_page(1);
    session.follow(Some(vlan(20)));
    settle(&mut session);
    session.go_to_page(0);
    assert!(session.plan().following().is_none(), "l'ancien, en attendant");
    let draft = session.draft().unwrap();
    assert!(session.receive(draft.compute()));
    assert_eq!(session.plan().following().unwrap().vlan.number, vlan(20));
    assert!(session.draft().is_none());
}

/// Annuler mène à une autre page : le VLAN y est suivi aussi, ou plus du tout s'il n'est plus nulle part.
#[test]
fn annuler_sur_une_autre_page_garde_le_vlan_suivi() {
    let mut session = Session::new(chained());
    let objects = vec![ObjectId::new("SW-A")];
    let by = Position { x: 40.0, y: 0.0 };
    session.play(&Command::Move { objects, by }).unwrap();
    session.go_to_page(1);
    session.follow(Some(vlan(30)));
    settle(&mut session);
    session.undo().unwrap();
    settle(&mut session);
    assert_eq!((session.page(), session.followed()), (0, Some(vlan(30))));
    assert_eq!(session.plan().following().unwrap().vlan.number, vlan(30));
    assert_eq!(exits(&session), [(None, true)]);
    // Son dernier câble s'en va avec son équipement.
    session.go_to_page(1);
    let objects = vec![ObjectId::new("SW-B")];
    session.play(&Command::Delete { objects }).unwrap();
    assert_eq!(session.followed(), None);
    session.undo().unwrap();
    assert_eq!(session.followed(), None, "annuler ne le remet pas");
}
