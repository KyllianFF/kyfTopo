//! Le débit, la forme et les VLAN d'un câble.

use crate::{done, id, idle, ids, list, office, port, refused, set_link_vlans, speed, trunk, vlan};
use kyf_edit::{Command, LinkSetting, Refusal, Side, VlanSetting};
use kyf_model::{CableShape, Medium, PortMode};

fn set(objects: &str, setting: LinkSetting) -> Command {
    Command::SetLink {
        objects: ids(objects),
        setting,
    }
}

#[test]
fn un_cable_a_son_debit_ou_celui_de_ses_ports() {
    let start = office();
    let next = done(&start, &set("l1 a l3", LinkSetting::Speed(speed(40_000))));
    let speeds: Vec<_> = next.links().iter().map(|link| link.speed).collect();
    assert_eq!(speeds[..3], [speed(40_000), None, speed(40_000)]);
    assert_eq!(done(&next, &set("l1 l3", LinkSetting::Speed(None))), start);
    // Le support ne l'emporte pas.
    let fiber = done(&next, &set("l1", LinkSetting::Medium(Medium::SingleModeFiber)));
    assert_eq!(fiber.links()[0].speed, speed(40_000));
}

#[test]
fn un_cable_prend_sa_forme_ou_suit_le_schema() {
    let start = office();
    assert_eq!(start.cabling().shape, CableShape::Straight);
    // La même que celle du schéma, mais à lui.
    let own = done(
        &start,
        &set("l1", LinkSetting::OwnShape(Some(CableShape::Straight))),
    );
    assert_eq!(own.links()[0].shape, Some(CableShape::Straight));
    let next = done(&own, &set("l1", LinkSetting::OwnShape(Some(CableShape::Curved))));
    assert_eq!(done(&next, &set("l1", LinkSetting::OwnShape(None))), start);
}

#[test]
fn les_vlan_d_un_cable_s_ecrivent_aux_deux_bouts() {
    let start = office();
    // Un bout dans un agrégat qui a les siens, l'autre sur son port : deux équipements, un seul pas.
    let next = done(&start, &set_link_vlans("l1", VlanSetting::Tagged(list("10,99"))));
    assert_eq!(next.aggregates()[0].vlans, trunk("10,99"));
    assert_eq!(port(&next, "b", "p1").vlans, trunk("10,99"));
    assert_eq!(next.devices()[0], start.devices()[0]);
    // Plusieurs câbles à la fois, un port en commun.
    let next = done(&start, &set_link_vlans("l4 l5 a", VlanSetting::Untagged(vlan(7))));
    for (device, name) in [("a", "p4"), ("b", "p4"), ("c", "p4")] {
        let own = port(&next, device, name).vlans.clone().unwrap();
        assert_eq!((own.mode, own.untagged), (PortMode::Access, vlan(7)));
    }
    idle(&start, &set_link_vlans("a b", VlanSetting::Untagged(vlan(7))));
}

#[test]
fn un_bout_sans_port_refuse_et_rien_ne_s_ecrit() {
    let start = office();
    let refuse = |objects| refused(&start, &set_link_vlans(objects, VlanSetting::Untagged(vlan(7))));
    let destination = Refusal::NoPort {
        side: Side::Destination,
    };
    assert_eq!(refuse("nu"), destination);
    assert_eq!(refuse("l4 nu"), destination);
    // Un port que l'équipement n'a plus.
    assert_eq!(refuse("perdu"), Refusal::NoPort { side: Side::Source });
    assert_eq!(refuse("z"), Refusal::UnknownObject(id("z")));
    let codes = [
        Refusal::AddressTooLong,
        Refusal::AddressTaken { port: None },
        Refusal::EmptyPortName,
        Refusal::PortNameTooLong,
        destination,
    ];
    let codes = codes.map(|refusal| refusal.code());
    assert_eq!(codes, ["EDT-020", "EDT-021", "EDT-022", "EDT-023", "EDT-024"]);
}
