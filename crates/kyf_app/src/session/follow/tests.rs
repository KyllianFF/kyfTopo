use super::*;
use crate::exporting::mask::Hidden;
use crate::exporting::{Backdrop, Format, Sight, Subject, Wish, make};
use crate::following::known;
use crate::samples;
use kyf_edit::{Command, VlanSetting};
use kyf_format::{Access, Kept};
use kyf_model::{
    Aggregate, Document, End, Interface, LabelSettings, Link, Medium, ObjectId, Page, PortVlans, Position,
    Presence,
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
