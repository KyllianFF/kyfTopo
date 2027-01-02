//! Le VLAN voix d'un port d'accès, et les points de la revue que l'on ignore.

use crate::{done, id, idle, list, office, port, refused, set_ports, trunk, vlan};
use kyf_edit::{Command, PortSetting, Refusal, VlanChoice, VlanSetting};
use kyf_model::{Ignored, MAX_IGNORED, PortMode, PortVlans, VlanId};

fn vlans(ports: &str, setting: VlanSetting) -> Command {
    set_ports("b", ports, PortSetting::Vlans(setting))
}

fn access(untagged: u16, voice: Option<u16>) -> Option<PortVlans> {
    Some(PortVlans {
        mode: PortMode::Access,
        untagged: VlanId::new(untagged),
        tagged: None,
        voice: voice.and_then(VlanId::new),
    })
}

/// Il s'ajoute au VLAN du port, et survit au trunk sans y compter.
#[test]
fn le_vlan_voix_s_ajoute_a_celui_du_port() {
    let start = done(&office(), &vlans("p1", VlanSetting::Access(vlan(10))));
    let next = done(&start, &vlans("p1", VlanSetting::Voice(vlan(30))));
    assert_eq!(port(&next, "b", "p1").vlans, access(10, Some(30)));
    let own = port(
        &done(&next, &vlans("p1", VlanSetting::Trunk(list("20")))),
        "b",
        "p1",
    )
    .vlans
    .clone();
    assert_eq!(own.as_ref().and_then(|own| own.voice), vlan(30));
    assert_eq!(done(&next, &vlans("p1", VlanSetting::Voice(None))), start);
    // Rien à retirer : rien ne s'écrit, pas même un réglage vide.
    idle(&office(), &vlans("p1", VlanSetting::Voice(None)));
}

/// Douze ports d'un coup : un champ laissé vide ne change rien.
#[test]
fn plusieurs_ports_prennent_l_un_ou_l_autre_ou_les_deux() {
    let start = done(&office(), &vlans("p1", VlanSetting::Trunk(list("20"))));
    let with = |untagged, voice| vlans("p1 p2", VlanSetting::AccessWith { untagged, voice });
    let both = done(&start, &with(VlanChoice::Is(vlan(10)), VlanChoice::Is(vlan(30))));
    assert_eq!(port(&both, "b", "p2").vlans, access(10, Some(30)));
    let first = port(&both, "b", "p1").vlans.clone().unwrap();
    assert_eq!((first.mode, first.voice), (PortMode::Access, vlan(30)));
    let other = done(&both, &with(VlanChoice::Is(vlan(40)), VlanChoice::Kept));
    assert_eq!(port(&other, "b", "p2").vlans, access(40, Some(30)));
    let none = done(&other, &with(VlanChoice::Kept, VlanChoice::Is(None)));
    assert_eq!(port(&none, "b", "p2").vlans, access(40, None));
}

/// Régler la voix seule ne change le mode d'aucun port, et « Aucun » n'écrit rien là où il n'y a rien.
#[test]
fn la_voix_seule_garde_le_mode_de_chaque_port() {
    let start = done(&office(), &vlans("p1", VlanSetting::Trunk(list("20"))));
    let only = |voice| {
        let setting = VlanSetting::AccessWith {
            untagged: VlanChoice::Kept,
            voice: VlanChoice::Is(voice),
        };
        vlans("p1 p2", setting)
    };
    let next = done(&start, &only(vlan(30)));
    let first = port(&next, "b", "p1").vlans.clone().unwrap();
    assert_eq!(
        (first.mode, first.tagged, first.voice),
        (PortMode::Trunk, list("20"), vlan(30))
    );
    let second = port(&next, "b", "p2").vlans.clone().unwrap();
    assert_eq!((second.mode, second.voice), (PortMode::Access, vlan(30)));
    let back = done(&next, &only(None));
    assert_eq!(port(&back, "b", "p1"), port(&start, "b", "p1"));
    idle(&start, &only(None));
}

/// Depuis un câble, un seul bout le prend. Un port d'agrégat l'écrit dans l'agrégat.
#[test]
fn un_cable_ecrit_la_voix_du_cote_demande() {
    let start = office();
    let voice = |ends: &[(&str, &str)], voice| Command::SetVoice {
        ends: ends.iter().map(|(device, port)| (id(device), id(port))).collect(),
        voice,
    };
    let next = done(&start, &voice(&[("b", "p1")], vlan(30)));
    assert_eq!(port(&next, "b", "p1").vlans.as_ref().unwrap().voice, vlan(30));
    assert_eq!(next.device(&id("a")), start.device(&id("a")));
    let next = done(&start, &voice(&[("a", "p1"), ("b", "p1")], vlan(30)));
    assert_eq!(next.aggregates()[0].vlans.as_ref().unwrap().voice, vlan(30));
    assert_eq!(next.device(&id("a")), start.device(&id("a")));
    assert!(matches!(
        refused(&start, &voice(&[("b", "p9")], vlan(30))),
        Refusal::UnknownPort { .. }
    ));
    assert_eq!(trunk("10").unwrap().voice, None);
}

/// La liste se remplace d'un seul pas, et rien d'autre ne change.
#[test]
fn les_points_ignores_sont_un_pas_comme_un_autre() {
    let start = office();
    let all = |count: usize| {
        let own = |rank: usize| Ignored {
            rule: format!("regle-{rank}"),
            objects: Vec::new(),
        };
        Command::SetIgnored((0..count).map(own).collect())
    };
    idle(&start, &all(0));
    let next = done(&start, &all(2));
    assert_eq!(next.ignored().len(), 2);
    assert_eq!(done(&next, &all(0)), start);
    done(&start, &all(MAX_IGNORED));
    let refusal = refused(&start, &all(MAX_IGNORED + 1));
    assert_eq!((&refusal, refusal.code()), (&Refusal::TooManyIgnored, "EDT-050"));
}
