//! Le nom, le débit, la coupure et les VLAN des ports.

use crate::{done, id, idle, list, office, port, refused, set_ports, speed, trunk, vlan};
use kyf_edit::{Command, PortSetting, Refusal, VlanSetting, vlan_owner, vlans_after};
use kyf_model::{Document, MAX_DETAIL, MAX_SHORT_TEXT, PortMode, PortVlans};

fn rename(port: &str, name: &str) -> Command {
    Command::RenamePort {
        device: id("b"),
        port: id(port),
        name: name.to_owned(),
    }
}

fn vlans(ports: &str, setting: VlanSetting) -> Command {
    set_ports("b", ports, PortSetting::Vlans(setting))
}

#[test]
fn un_port_change_de_nom() {
    let start = office();
    let next = done(&start, &rename("p1", " Gi\u{202e}1/0/1\n"));
    assert_eq!(port(&next, "b", "p1").name, "Gi1/0/1");
    // Un nom déjà pris est accepté, comme pour un équipement.
    done(&start, &rename("p1", "p2"));
    idle(&start, &rename("p1", " p1 "));
    for blank in ["", "\u{202e} "] {
        assert_eq!(refused(&start, &rename("p1", blank)), Refusal::EmptyPortName);
    }
    done(&start, &rename("p1", &"é".repeat(MAX_SHORT_TEXT)));
    assert_eq!(
        refused(&start, &rename("p1", &"é".repeat(MAX_SHORT_TEXT + 1))),
        Refusal::PortNameTooLong
    );
    assert!(matches!(
        refused(&start, &rename("p9", "x")),
        Refusal::UnknownPort { .. }
    ));
}

/// La description s'écrit et s'efface ; ce que le port note d'autre reste.
#[test]
fn la_description_d_un_port_laisse_le_reste() {
    let start = office();
    let note = |text: &str| set_ports("b", "p1", PortSetting::Description(text.to_owned()));
    let after = done(&start, &note(" Vers la\nbaie "));
    let own = port(&after, "b", "p1").details.as_deref().cloned().unwrap();
    assert_eq!(own.description, "Vers la baie");
    assert_eq!(done(&after, &note("")), start);
    idle(&start, &note(" "));
    done(&start, &note(&"é".repeat(MAX_DETAIL)));
    let most = Refusal::DetailTooLong { most: MAX_DETAIL };
    assert_eq!(refused(&start, &note(&"é".repeat(MAX_DETAIL + 1))), most);

    let mut devices = after.devices().to_vec();
    let device = devices.iter_mut().find(|device| device.id == id("b")).unwrap();
    let mut all = device.interfaces.iter_mut();
    let same = all.find(|port| port.id == id("p1")).unwrap();
    let mut more = own;
    more.macs = vec!["02:00:5e:10:00:01".to_owned()];
    same.details = kyf_model::noted(more);
    let known = Document::new("", devices, start.links().to_vec()).unwrap();
    let after = done(&known, &note(""));
    let own = port(&after, "b", "p1").details.as_deref().cloned().unwrap();
    assert!(own.description.is_empty() && own.macs.len() == 1);
}

#[test]
fn plusieurs_ports_se_reglent_d_un_seul_pas_et_gardent_leurs_cables() {
    let start = office();
    let off = done(&start, &set_ports("b", "p3 p1 p1", PortSetting::Disabled(true)));
    let cut = ["p1", "p2", "p3", "p4"].map(|name| port(&off, "b", name).disabled);
    assert_eq!(cut, [true, false, true, false]);
    assert_eq!(off.links(), start.links());
    assert_eq!(
        done(&off, &set_ports("b", "p1 p2 p3", PortSetting::Disabled(false))),
        start
    );
    let fast = done(
        &start,
        &set_ports("b", "p1 p2", PortSetting::Speed(speed(10_000))),
    );
    assert_eq!(port(&fast, "b", "p2").speed, speed(10_000));
    assert_eq!(
        done(&fast, &set_ports("b", "p1 p2", PortSetting::Speed(None))),
        start
    );
    idle(&start, &set_ports("b", "", PortSetting::Disabled(true)));
    // Un port inconnu : aucun des autres ne change.
    assert_eq!(
        refused(&start, &set_ports("b", "p1 p9", PortSetting::Disabled(true))),
        Refusal::UnknownPort {
            device: id("b"),
            port: id("p9")
        }
    );
}

#[test]
fn chaque_reglage_de_vlan_ne_touche_que_ce_qu_il_dit() {
    let start = office();
    let own = |document: &kyf_model::Document| port(document, "b", "p1").vlans.clone();
    let access = done(&start, &vlans("p1", VlanSetting::Untagged(vlan(10))));
    assert_eq!(
        own(&access),
        Some(PortVlans {
            untagged: vlan(10),
            ..PortVlans::default()
        })
    );
    // Des VLAN tagués ne comptent pas en accès : le port passe en trunk.
    let tagged = done(&access, &vlans("p1", VlanSetting::Tagged(list("20,30-40"))));
    let both = PortVlans {
        mode: PortMode::Trunk,
        untagged: vlan(10),
        tagged: list("20,30-40"),
        voice: None,
    };
    assert_eq!(own(&tagged), Some(both.clone()));
    // La liste attend le retour du trunk.
    let back = done(&tagged, &vlans("p1", VlanSetting::Mode(PortMode::Access)));
    assert_eq!(own(&back).unwrap().tagged, both.tagged);
    assert_eq!(
        done(&back, &vlans("p1", VlanSetting::Mode(PortMode::Trunk))),
        tagged
    );
    let moved = done(&tagged, &vlans("p1", VlanSetting::Access(vlan(99))));
    assert_eq!(
        own(&moved),
        Some(PortVlans {
            mode: PortMode::Access,
            untagged: vlan(99),
            ..both.clone()
        })
    );
    let other = done(&back, &vlans("p1", VlanSetting::Trunk(list("7"))));
    assert_eq!(own(&other).unwrap().untagged, vlan(10));
    assert_eq!(own(&other).unwrap().tagged, list("7"));
    // Un trunk vidé reste un trunk, un hybride reste hybride.
    let empty = done(&tagged, &vlans("p1", VlanSetting::Tagged(None)));
    assert_eq!(own(&empty).unwrap().mode, PortMode::Trunk);
    let hybrid = done(&tagged, &vlans("p1", VlanSetting::Mode(PortMode::Hybrid)));
    let hybrid = done(&hybrid, &vlans("p1", VlanSetting::Tagged(list("5"))));
    assert_eq!(own(&hybrid).unwrap().mode, PortMode::Hybrid);
    assert_eq!(done(&hybrid, &vlans("p1", VlanSetting::Unset)), start);
    // Vider un port sans VLAN ne lui en donne pas.
    for nothing in [
        VlanSetting::Unset,
        VlanSetting::Untagged(None),
        VlanSetting::Tagged(None),
    ] {
        idle(&start, &vlans("p1 p2", nothing));
    }
}

#[test]
fn les_vlan_d_un_port_en_agregat_se_reglent_sur_l_agregat() {
    let start = office();
    let set = |ports: &str| {
        let setting = VlanSetting::Tagged(list("50"));
        set_ports("a", ports, PortSetting::Vlans(setting))
    };
    let owner = |port: &str| vlan_owner(&start, &id("a"), &id(port)).map(|one| &*one.name);
    assert_eq!(["p1", "p3", "p4"].map(owner), [Some("Po1"), Some("Po2"), None]);
    // Deux ports du même agrégat, et un autre à part.
    let next = done(&start, &set("p1 p2 p4"));
    assert_eq!(next.aggregates()[0].vlans, trunk("50"));
    assert_eq!(port(&next, "a", "p1").vlans, None);
    assert_eq!(port(&next, "a", "p4").vlans, trunk("50"));
    // Un agrégat qui n'en a jamais eu en prend ; le port n'en reçoit pas.
    let next = done(&start, &set("p3"));
    assert_eq!(next.aggregates()[1].vlans, trunk("50"));
    assert_eq!(next.devices(), start.devices());
    // Mis à « Aucun », puis retapé : toujours sur lui.
    let none = done(
        &start,
        &set_ports("a", "p1", PortSetting::Vlans(VlanSetting::Unset)),
    );
    assert_eq!(none.aggregates()[0].vlans, None);
    assert_eq!(none.devices(), start.devices());
    assert_eq!(done(&none, &set("p1")).aggregates()[0].vlans, trunk("50"));
    // Le reste d'un port reste à lui.
    let off = done(&start, &set_ports("a", "p1", PortSetting::Disabled(true)));
    assert_eq!(off.aggregates(), start.aggregates());
}

/// Un VLAN tagué de plus garde tout le reste, même l'écriture d'une liste ; et il ne s'écrit pas deux fois.
#[test]
fn un_vlan_tague_s_ajoute_sans_rien_retirer() {
    let start = office();
    let own = |document: &kyf_model::Document| port(document, "b", "p1").vlans.clone().unwrap();
    let also = |number| vlans("p1", VlanSetting::AlsoTagged(vlan(number).unwrap()));
    let access = done(&start, &vlans("p1", VlanSetting::Access(vlan(10))));
    let tagged = done(&access, &also(99));
    assert_eq!(own(&tagged).mode, PortMode::Trunk);
    assert_eq!(
        (own(&tagged).untagged, own(&tagged).tagged),
        (vlan(10), list("99"))
    );
    // Non tagué, il y passe déjà.
    idle(&tagged, &also(10));
    let some = done(&start, &vlans("p1", VlanSetting::Tagged(list("10-20,30,40"))));
    idle(&some, &also(15));
    let more = done(&some, &also(25));
    assert_eq!(own(&more).tagged.unwrap().to_string(), "10-20,25,30,40");
    assert_eq!(
        own(&done(&some, &also(4094))).tagged.unwrap().to_string(),
        "10-20,30,40,4094"
    );
    // Un port en accès garde sa liste : elle compte de nouveau, et le VLAN déjà dedans suffit.
    let back = done(&some, &vlans("p1", VlanSetting::Access(vlan(7))));
    let again = own(&done(&back, &also(30)));
    assert_eq!((again.mode, again.untagged), (PortMode::Trunk, vlan(7)));
    assert_eq!(again.tagged.unwrap().to_string(), "10-20,30,40");
}

/// Une liste pleine le reste : rien ne s'en efface pour faire de la place.
#[test]
fn une_liste_pleine_ne_perd_rien() {
    let full: Vec<String> = (1..=kyf_model::MAX_VLAN_RANGES)
        .map(|rank| (rank * 2).to_string())
        .collect();
    let start = done(
        &office(),
        &vlans("p1", VlanSetting::Tagged(list(&full.join(",")))),
    );
    idle(&start, &vlans("p1", VlanSetting::AlsoTagged(vlan(4001).unwrap())));
}

/// Sans liste, un trunk porte peut-être tout : un VLAN de plus ne le réduit pas à lui seul.
#[test]
fn un_trunk_sans_liste_ne_se_reduit_pas() {
    for mode in [PortMode::Trunk, PortMode::Hybrid] {
        let before = PortVlans {
            mode,
            ..PortVlans::default()
        };
        let after = vlans_after(Some(&before), &VlanSetting::AlsoTagged(vlan(99).unwrap()));
        assert_eq!(after, Some(before));
    }
}
