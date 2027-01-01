//! Réunir des ports en agrégat, le régler, le défaire.

use crate::{done, id, idle, ids, list, office, port, refused, trunk, vlan};
use kyf_edit::{
    BundleEnd, Command, Ids, PortBlock, Refusal, VlanSetting, bundle_ends, bundle_ports, far_end,
    free_bundle_name, member_choices, plan, vlan_owner,
};
use kyf_model::{
    Aggregate, Device, Document, End, Interface, Lacp, Link, MAX_MEMBERS, MAX_SHORT_TEXT, Medium, ObjectId,
    PortKind, PortMode, PortNature, PortVlans, Position,
};
use std::collections::HashSet;

/// Deux switchs reliés par trois câbles, de ports 1/9, 1/10 et 1/11 à 2/9, 2/10 et 2/11 ; un quatrième va vers un autre.
fn pair() -> Document {
    let device = |name: &str, slot: u8| Device {
        interfaces: (8..=12)
            .map(|rank| Interface::new(id(&format!("p{rank}")), format!("{slot}/{rank}")))
            .collect(),
        ..Device::new(id(name), "switch", name, Position { x: 0.0, y: 0.0 })
    };
    let end = |device: &str, port: &str| End {
        device: id(device),
        interface: (!port.is_empty()).then(|| id(port)),
    };
    let links = vec![
        Link::new(id("l10"), end("a", "p10"), end("b", "p10"), Medium::Copper),
        Link::new(id("l9"), end("b", "p9"), end("a", "p9"), Medium::Copper),
        Link::new(id("l11"), end("a", "p11"), end("b", "p11"), Medium::Copper),
        Link::new(id("autre"), end("a", "p12"), end("c", "p12"), Medium::Copper),
        Link::new(id("nu"), end("a", "p8"), end("b", ""), Medium::Copper),
    ];
    Document::new(
        "Paire",
        vec![device("a", 1), device("b", 2), device("c", 3)],
        links,
    )
    .unwrap()
}

/// Ce document, avec ces VLAN sur ces ports.
fn with_vlans(document: &Document, all: &[(&str, &str, Option<PortVlans>)]) -> Document {
    let mut devices = document.devices().to_vec();
    for (device, port, vlans) in all {
        let device = devices.iter_mut().find(|one| one.id == id(device)).unwrap();
        let port = device.interfaces.iter_mut().find(|one| one.id == id(port));
        port.unwrap().vlans.clone_from(vlans);
    }
    let bare = Document::new("Paire", devices, document.links().to_vec()).unwrap();
    bare.with_aggregates(document.aggregates().to_vec()).unwrap()
}

fn ends(document: &Document, links: &str) -> Result<[BundleEnd; 2], Refusal> {
    let links = ids(links);
    bundle_ends(document, &links.iter().collect())
}

fn end(device: &str, ports: &str, name: &str) -> BundleEnd {
    BundleEnd {
        device: id(device),
        ports: ids(ports),
        name: name.to_owned(),
    }
}

fn bundle(ends: impl Into<Vec<BundleEnd>>) -> Command {
    Command::Bundle {
        ends: ends.into(),
        lacp: Some(Lacp::Active),
    }
}

/// Le document d'après. Annuler rend tout, au bit près.
fn made(document: &Document, command: &Command) -> Document {
    let patch = plan(document, command, &mut Ids::seeded(1)).unwrap().patch;
    let next = document.apply(&patch).unwrap();
    assert_eq!(next.apply(&patch.reversed()).unwrap(), *document);
    next
}

fn members(bundle: &str, ports: &str) -> Command {
    Command::SetMembers {
        bundle: id(bundle),
        ports: ids(ports),
    }
}

fn rename(bundle: &str, name: &str) -> Command {
    Command::RenameBundle {
        bundle: id(bundle),
        name: name.to_owned(),
    }
}

fn named<'a>(document: &'a Document, device: &str) -> &'a Aggregate {
    let mut all = document.aggregates().iter();
    all.find(|one| one.device == id(device)).unwrap()
}

#[test]
fn deux_cables_se_reunissent_aux_deux_bouts_d_un_seul_pas() {
    let start = pair();
    // L'ordre du choix et le sens d'un câble ne comptent pas ; 1/9 vient avant 1/10.
    let found = ends(&start, "l11 l10 l9").unwrap();
    let wanted = [end("a", "p9 p10 p11", "Po1"), end("b", "p9 p10 p11", "Po1")];
    assert_eq!(found, wanted);
    let planned = plan(&start, &bundle(found), &mut Ids::seeded(1)).unwrap();
    assert_eq!(planned.report.aggregates, ["Po1", "Po1"]);
    let next = start.apply(&planned.patch).unwrap();
    assert_eq!(next.aggregates().len(), 2);
    assert_eq!(named(&next, "a").members, ids("p9 p10 p11"));
    assert_eq!(named(&next, "b").members, ids("p9 p10 p11"));
    assert_eq!(next.links(), start.links());
    assert_eq!(next.apply(&planned.patch.reversed()).unwrap(), start);
    // Le nom suivant saute celui qui est pris, même écrit autrement.
    assert_eq!(free_bundle_name(&next, &id("a")), "Po2");
    let next = made(&next, &rename(named(&next, "a").id.as_str(), "PO2"));
    assert_eq!(free_bundle_name(&next, &id("a")), "Po1");
    assert_eq!(free_bundle_name(&next, &id("c")), "Po1");
}

#[test]
fn des_cables_qui_ne_vont_pas_ensemble_disent_pourquoi() {
    let start = pair();
    assert_eq!(ends(&start, "l9").unwrap_err(), Refusal::TooFewMembers);
    assert_eq!(ends(&start, "l9 autre").unwrap_err(), Refusal::LinksApart);
    assert!(matches!(ends(&start, "l9 nu"), Err(Refusal::NoPort { .. })));
    // Dans `office`, Po1 est déjà sur `a` : ses câbles ne se réunissent pas deux fois.
    let office = office();
    let both = bundle(ends(&office, "l1 l2").unwrap());
    let inside = Refusal::InBundle {
        port: "p1".to_owned(),
        bundle: "Po1".to_owned(),
        device: "a".to_owned(),
    };
    assert_eq!(refused(&office, &both), inside);
    // Deux bouts sur le même équipement ne se prennent pas deux fois le même port.
    let twice = bundle([end("a", "p9 p10", "Po1"), end("a", "p10 p11", "Po2")]);
    assert!(matches!(refused(&start, &twice), Refusal::InBundle { .. }));
}

#[test]
fn un_agregat_prend_les_vlan_du_premier_port_qui_en_a() {
    let other = Some(PortVlans {
        voice: None,
        mode: PortMode::Access,
        untagged: vlan(20),
        tagged: None,
    });
    let start = with_vlans(
        &pair(),
        &[
            ("a", "p10", trunk("10,40")),
            ("a", "p11", other),
            ("b", "p9", trunk("99")),
        ],
    );
    let next = made(&start, &bundle(ends(&start, "l9 l10 l11").unwrap()));
    assert_eq!(named(&next, "a").vlans, trunk("10,40"));
    assert_eq!(named(&next, "b").vlans, trunk("99"));
    // Les siens ne restent pas dessous, sans effet.
    for name in ["p9", "p10", "p11"] {
        assert_eq!(
            (&port(&next, "a", name).vlans, &port(&next, "b", name).vlans),
            (&None, &None)
        );
    }
    // Ils se règlent ensuite sur l'agrégat.
    let setting = Command::SetLinkVlans {
        objects: ids("l10"),
        setting: VlanSetting::Tagged(list("7")),
    };
    let set = done(&next, &setting);
    assert_eq!(named(&set, "a").vlans, trunk("7"));
    assert_eq!(named(&set, "b").vlans, trunk("7"));
}

#[test]
fn defaire_ecrit_les_vlan_de_l_agregat_sur_ses_ports() {
    let vlans = [("p9", "a"), ("p10", "a"), ("p9", "b"), ("p10", "b")];
    let all = vlans.map(|(port, device)| (device, port, trunk("10,40")));
    let start = with_vlans(&pair(), &all);
    let next = made(&start, &bundle(ends(&start, "l9 l10").unwrap()));
    let one = named(&next, "a").id.clone();
    let planned = plan(&next, &Command::Unbundle { bundle: one }, &mut Ids::seeded(1)).unwrap();
    assert_eq!(planned.report.aggregates, ["Po1"]);
    let half = next.apply(&planned.patch).unwrap();
    assert_eq!(half.apply(&planned.patch.reversed()).unwrap(), next);
    // L'autre bout garde le sien.
    assert_eq!(half.aggregates(), [named(&next, "b").clone()]);
    let other = named(&half, "b").id.clone();
    let bare = made(&half, &Command::Unbundle { bundle: other });
    assert_eq!(
        bare, start,
        "réunir puis défaire ne change rien entre deux ports pareils"
    );
    let office = office();
    let one = made(&office, &Command::Unbundle { bundle: id("po1") });
    assert_eq!(port(&one, "a", "p2").vlans, trunk("10,20"));
    let gone = Command::Unbundle { bundle: id("perdu") };
    assert_eq!(refused(&office, &gone), Refusal::UnknownObject(id("perdu")));
}

/// Un fichier peut laisser des VLAN sous un agrégat qui n'en a pas : ils restent à leurs ports, qu'ils entrent, sortent, ou que l'agrégat
/// se défasse.
#[test]
fn sous_un_agregat_sans_vlan_chaque_port_garde_les_siens() {
    let own = [("p8", "8"), ("p9", "9"), ("p10", "10,40"), ("p11", "77")];
    let own = own.map(|(port, list)| ("a", port, trunk(list)));
    let bare = vec![Aggregate::new(id("po"), id("a"), "Po1", ids("p8 p9 p10"))];
    let start = with_vlans(&pair(), &own).with_aggregates(bare).unwrap();
    let kept = |document: &Document| {
        for (device, name, vlans) in &own {
            assert_eq!(port(document, device, name).vlans, *vlans, "{name}");
        }
    };
    let more = made(&start, &members("po", "p8 p9 p10 p11"));
    assert_eq!(more.aggregates()[0].vlans, None);
    kept(&more);
    let less = made(&more, &members("po", "p9 p11"));
    kept(&less);
    kept(&made(&less, &Command::Unbundle { bundle: id("po") }));
    kept(&made(&start, &Command::Unbundle { bundle: id("po") }));
}

#[test]
fn un_port_de_deux_agregats_garde_les_vlan_de_celui_qu_il_suit() {
    let office = office();
    let mut second = Aggregate::new(id("po3"), id("a"), "Po3", ids("p2 p4"));
    second.vlans = trunk("77");
    let all = office.aggregates().iter().cloned().chain([second]).collect();
    let start = office.with_aggregates(all).unwrap();
    let next = made(&start, &Command::Unbundle { bundle: id("po3") });
    assert_eq!(port(&next, "a", "p2").vlans, None);
    assert_eq!(port(&next, "a", "p4").vlans, trunk("77"));
    assert_eq!(vlan_owner(&next, &id("a"), &id("p2")).unwrap().id, id("po1"));
}

#[test]
fn les_ports_d_un_agregat_changent_et_un_port_qui_sort_garde_ses_vlan() {
    // Sans le câble en trop sur p4.
    let cut = Command::Delete {
        objects: ids("perdu"),
    };
    let start = with_vlans(&made(&office(), &cut), &[("a", "p4", trunk("77"))]);
    let more = done(&start, &members("po1", "p4 p2 p1"));
    let po1 = &more.aggregates()[0];
    assert_eq!(
        (po1.members.clone(), &po1.vlans),
        (ids("p1 p2 p4"), &trunk("10,20"))
    );
    assert_eq!(port(&more, "a", "p4").vlans, None);
    let less = done(&more, &members("po1", "p2 p4"));
    assert_eq!(less.aggregates()[0].members, ids("p2 p4"));
    assert_eq!(port(&less, "a", "p1").vlans, trunk("10,20"));
    idle(&start, &members("po1", "p2 p1 p2"));
    // Un agrégat d'un seul port, venu d'un fichier, reste tel quel tant qu'on n'y touche pas.
    idle(&start, &members("po2", "p3"));
    assert_eq!(refused(&start, &members("po1", "p1")), Refusal::TooFewMembers);
    assert!(matches!(
        refused(&start, &members("po1", "p1 p2 p3")),
        Refusal::InBundle { port, bundle, .. } if port == "p3" && bundle == "Po2"
    ));
    assert!(matches!(
        refused(&start, &members("po1", "p1 p2 p9")),
        Refusal::UnknownPort { .. }
    ));
}

#[test]
fn un_nom_d_agregat_est_unique_sur_son_equipement() {
    let start = office();
    let next = done(&start, &rename("po1", "  Po\u{202e} 7 "));
    assert_eq!(next.aggregates()[0].name, "Po 7");
    assert_eq!(
        refused(&start, &rename("po1", "\u{200b}")),
        Refusal::EmptyBundleName
    );
    let long = "n".repeat(MAX_SHORT_TEXT + 1);
    assert_eq!(refused(&start, &rename("po1", &long)), Refusal::BundleNameTooLong);
    let taken = Refusal::BundleNameTaken {
        device: "a".to_owned(),
        name: "PO2".to_owned(),
    };
    assert_eq!(refused(&start, &rename("po1", "PO2")), taken);
    // Le sien, autrement écrit, et celui d'un autre équipement vont bien.
    done(&start, &rename("po1", "PO1"));
    made(&start, &bundle([end("b", "p1 p2", "Po1")]));
    let same = bundle([end("a", "p9 p10", "Po1"), end("a", "p8 p11", "po1")]);
    assert!(matches!(refused(&pair(), &same), Refusal::BundleNameTaken { .. }));
}

#[test]
fn les_ports_choisis_se_reunissent_seuls_ou_avec_l_autre_bout() {
    let start = pair();
    let own = |ports: &str| {
        let ports: HashSet<ObjectId> = ids(ports).into_iter().collect();
        bundle_ports(&start, &id("a"), &ports).unwrap()
    };
    let two = own("p10 p9");
    assert_eq!(two, end("a", "p9 p10", "Po1"));
    assert_eq!(far_end(&start, &two), Some(end("b", "p9 p10", "Po1")));
    // Vers deux équipements, vers un bout sans port, ou libre : ce bout-ci seulement.
    for ports in ["p9 p12", "p9 p8"] {
        assert_eq!(far_end(&start, &own(ports)), None, "{ports}");
        let next = made(&start, &bundle([own(ports)]));
        assert_eq!(next.aggregates().len(), 1);
    }
    let office = office();
    assert_eq!(
        far_end(&office, &end("b", "p1 p4", "Po1")),
        None,
        "deux câbles sur p4"
    );
    assert_eq!(far_end(&office, &end("c", "p2 p3", "Po1")), None, "aucun câble");
}

#[test]
fn un_port_sans_prise_ou_partage_n_entre_pas() {
    let why = |change: &dyn Fn(&mut Interface)| {
        let mut devices = pair().devices().to_vec();
        change(&mut devices[0].interfaces[2]);
        let start = Document::new("Paire", devices, pair().links().to_vec()).unwrap();
        plan(&start, &bundle([end("a", "p9 p10", "Po1")]), &mut Ids::seeded(1)).err()
    };
    let blocked = |block| {
        Some(Refusal::NotBundled {
            port: "1/10".to_owned(),
            block,
        })
    };
    assert_eq!(why(&|_| {}), None);
    assert_eq!(why(&|port| port.disabled = true), None);
    assert_eq!(why(&|port| port.nature = PortNature::Virtual), None);
    assert_eq!(
        why(&|port| port.kind = PortKind::Radio),
        blocked(PortBlock::Radio)
    );
    for nature in [PortNature::Vlan, PortNature::Loopback, PortNature::SubInterface] {
        assert_eq!(why(&|port| port.nature = nature), blocked(PortBlock::Logical));
    }
    // Ses autres câbles en prendraient les VLAN.
    let shared = bundle([end("b", "p3 p4", "Po1")]);
    assert_eq!(
        refused(&office(), &shared),
        Refusal::NotBundled {
            port: "p4".to_owned(),
            block: PortBlock::Taken
        }
    );
    assert_eq!(
        refused(&pair(), &bundle([end("a", "p9 p9", "Po1")])),
        Refusal::TooFewMembers
    );
}

#[test]
fn un_agregat_a_soixante_quatre_ports_au_plus() {
    let names: Vec<String> = (0..=MAX_MEMBERS).map(|rank| format!("p{rank}")).collect();
    let device = Device {
        interfaces: names
            .iter()
            .map(|name| Interface::new(id(name), &**name))
            .collect(),
        ..Device::new(id("a"), "switch", "a", Position { x: 0.0, y: 0.0 })
    };
    let start = Document::new("Grand", vec![device], Vec::new()).unwrap();
    let all = names.join(" ");
    assert_eq!(
        refused(&start, &bundle([end("a", &all, "Po1")])),
        Refusal::TooManyMembers
    );
    let most = names[..MAX_MEMBERS].join(" ");
    let next = made(&start, &bundle([end("a", &most, "Po1")]));
    let one = next.aggregates()[0].id.clone();
    assert_eq!(
        refused(&next, &members(one.as_str(), &all)),
        Refusal::TooManyMembers
    );
}

/// Le nombre se voit avant le reste : le menu d'un clic droit le demande à chaque image.
#[test]
fn trop_de_cables_se_disent_sans_les_trier() {
    let names: Vec<String> = (0..=MAX_MEMBERS).map(|rank| format!("p{rank}")).collect();
    let device = |name: &str| Device::new(id(name), "switch", name, Position { x: 0.0, y: 0.0 });
    // Leurs ports manquent : ce n'est pas la première chose à dire.
    let end = |device: &str| End {
        device: id(device),
        interface: None,
    };
    let links = names
        .iter()
        .map(|name| Link::new(id(name), end("a"), end("b"), Medium::Copper));
    let start = Document::new("Grand", vec![device("a"), device("b")], links.collect()).unwrap();
    assert_eq!(
        ends(&start, &names.join(" ")).unwrap_err(),
        Refusal::TooManyMembers
    );
    assert!(matches!(
        ends(&start, &names[1..].join(" ")),
        Err(Refusal::NoPort { .. })
    ));
}

/// La liste qui change les ports d'un agrégat dit ce que dirait la commande.
#[test]
fn chaque_port_dit_s_il_peut_entrer_ou_sortir() {
    let start = office();
    for bundle in ["po1", "po2"] {
        let own = start
            .aggregates()
            .iter()
            .find(|one| one.id == id(bundle))
            .unwrap();
        let all = member_choices(&start, &id(bundle)).unwrap();
        assert_eq!(all.len(), 4);
        for choice in all {
            assert_eq!(choice.is_in, own.members.contains(&choice.id));
            let mut ports = own.members.clone();
            if choice.is_in {
                ports.retain(|port| *port != choice.id);
            } else {
                ports.push(choice.id.clone());
            }
            let command = Command::SetMembers {
                bundle: id(bundle),
                ports,
            };
            let refusal = plan(&start, &command, &mut Ids::seeded(1)).err();
            assert_eq!(choice.block, refusal, "{bundle} {}", choice.name);
        }
    }
}

fn negotiate(bundle: &ObjectId, lacp: Option<Lacp>) -> Command {
    Command::SetLacp {
        bundle: bundle.clone(),
        lacp,
    }
}

#[test]
fn la_negociation_vaut_aux_deux_bouts_puis_se_regle_a_chacun() {
    let start = pair();
    let own = |document: &Document| ["a", "b"].map(|device| named(document, device).lacp);
    for lacp in [None, Some(Lacp::Active), Some(Lacp::Static)] {
        let found = ends(&start, "l9 l10").unwrap();
        let next = made(
            &start,
            &Command::Bundle {
                ends: found.into(),
                lacp,
            },
        );
        assert_eq!(own(&next), [lacp; 2]);
        let one = named(&next, "a").id.clone();
        let after = made(&next, &negotiate(&one, Some(Lacp::Passive)));
        assert_eq!(own(&after), [Some(Lacp::Passive), lacp]);
        idle(&after, &negotiate(&one, Some(Lacp::Passive)));
        let after = made(&after, &negotiate(&one, None));
        assert_eq!(own(&after), [None, lacp]);
    }
    assert!(matches!(
        refused(&start, &negotiate(&id("absent"), None)),
        Refusal::UnknownObject(_)
    ));
}

/// Changer son nom ou ses ports ne touche pas à sa négociation.
#[test]
fn un_agregat_renomme_ou_agrandi_garde_sa_negociation() {
    let next = made(&pair(), &bundle([end("a", "p9 p10", "Po1")]));
    let one = named(&next, "a").id.clone();
    let next = made(&next, &rename(one.as_str(), "Po7"));
    let next = made(&next, &members(one.as_str(), "p9 p10 p11"));
    let own = named(&next, "a");
    assert_eq!((&*own.name, own.members.len()), ("Po7", 3));
    assert_eq!(own.lacp, Some(Lacp::Active));
}
