//! Les VLAN que le schéma déclare : plusieurs d'un coup, leur nom, leur couleur, et ceux que l'on retire.

use crate::{done, id, idle, office, refused, vlan};
use kyf_edit::{Command, Refusal, VlanChange};
use kyf_model::{Color, Document, MAX_SHORT_TEXT, MAX_SUBNETS, MAX_VLANS, Vlan, VlanDetails, VlanId};

use std::sync::Arc;

const RED: Option<Color> = Some(Color([200, 0, 0]));
const GREY: Option<Color> = Some(Color([90, 90, 90]));

fn number(number: u16) -> VlanId {
    vlan(number).unwrap()
}

fn all(numbers: &[u16]) -> Command {
    Command::DeclareVlans {
        vlans: numbers.iter().map(|own| (number(*own), RED)).collect(),
    }
}

fn rename(own: u16, name: &str) -> Command {
    Command::SetVlan {
        number: number(own),
        change: VlanChange::Name(name.to_owned()),
    }
}

fn recolor(own: u16, color: Option<Color>) -> Command {
    Command::SetVlan {
        number: number(own),
        change: VlanChange::Color(color),
    }
}

fn range(own: u16, subnets: &[&str]) -> Command {
    Command::SetVlan {
        number: number(own),
        change: VlanChange::Subnets(subnets.iter().map(|text| (*text).to_owned()).collect()),
    }
}

fn subnets(document: &Document, own: u16) -> Vec<String> {
    let vlan = document.vlans().iter().find(|vlan| vlan.number == number(own));
    let details = vlan.unwrap().details.as_ref();
    details.map(|own| own.subnets.clone()).unwrap_or_default()
}

fn remove(own: u16) -> Command {
    Command::RemoveVlan { number: number(own) }
}

fn said(document: &Document) -> Vec<(u16, &str, Option<Color>)> {
    let all = document.vlans().iter();
    all.map(|vlan| (vlan.number.number(), &*vlan.name, vlan.color))
        .collect()
}

fn with(vlans: impl IntoIterator<Item = (u16, &'static str)>) -> Document {
    let vlans = vlans.into_iter().enumerate().map(|(rank, (own, name))| Vlan {
        details: None,
        id: id(&format!("vlan{rank}")),
        number: number(own),
        name: name.to_owned(),
        color: RED,
    });
    office().with_vlans(vlans.collect()).unwrap()
}

/// Rien d'autre ne change que la liste : ni un port, ni un câble, ni un agrégat.
fn only_vlans(before: &Document, after: &Document) {
    let same = after.clone().with_vlans(before.vlans().to_vec()).unwrap();
    assert_eq!(&same, before);
}

#[test]
fn plusieurs_vlan_se_declarent_d_un_seul_pas() {
    let start = with([(20, "Serveurs")]);
    // Le 20 garde son nom, et le 10, cité deux fois, ne s'ajoute qu'une fois.
    let next = done(&start, &all(&[10, 20, 10, 4094]));
    assert_eq!(
        said(&next),
        [(20, "Serveurs", RED), (10, "", RED), (4094, "", RED)]
    );
    only_vlans(&start, &next);
    idle(&next, &all(&[10, 20]));
    idle(&next, &all(&[]));
}

#[test]
fn un_vlan_change_de_nom_ou_de_couleur_et_garde_le_reste() {
    let start = with([(10, "Bureaux"), (20, "Serveurs")]);
    let next = done(&start, &rename(20, " Serveurs\u{202e}\n physiques "));
    assert_eq!(said(&next)[1], (20, "Serveurs physiques", RED));
    only_vlans(&start, &next);
    let next = done(&next, &recolor(20, GREY));
    assert_eq!(said(&next)[1], (20, "Serveurs physiques", GREY));
    assert_eq!(said(&done(&next, &rename(20, "")))[1].1, "");
    assert_eq!(said(&done(&next, &recolor(20, None)))[1].2, None);
    idle(&next, &recolor(20, GREY));
    idle(&next, &rename(20, "Serveurs physiques"));
    done(&start, &rename(10, &"é".repeat(MAX_SHORT_TEXT)));
    assert_eq!(
        refused(&start, &rename(10, &"é".repeat(MAX_SHORT_TEXT + 1))),
        Refusal::VlanNameTooLong
    );
    for command in [rename(30, "Téléphonie"), recolor(30, GREY)] {
        let refusal = refused(&start, &command);
        assert_eq!(
            (&refusal, refusal.code()),
            (&Refusal::UnknownVlan(number(30)), "EDT-039")
        );
    }
}

/// Ce qui s'écrit se garde tel quel, même illisible : seuls les signes cachés et les vides s'en vont.
#[test]
fn les_sous_reseaux_d_un_vlan_s_ecrivent_et_se_vident() {
    let start = with([(10, "Bureaux"), (20, "Serveurs")]);
    let next = done(
        &start,
        &range(20, &[" 10.0.20.5/24", "", "2001:db8:20::/64\u{202e}", "DHCP"]),
    );
    assert_eq!(subnets(&next, 20), ["10.0.20.5/24", "2001:db8:20::/64", "DHCP"]);
    assert_eq!(said(&next), said(&start));
    only_vlans(&start, &next);
    idle(&next, &range(20, &["10.0.20.5/24", "2001:db8:20::/64", "DHCP"]));
    idle(&start, &range(20, &[]));
    assert_eq!(done(&next, &range(20, &[])), start);
    // Les bornes du format.
    let many = vec!["10.0.0.0/8"; MAX_SUBNETS + 1];
    done(&start, &range(10, &many[1..]));
    let long = "1".repeat(MAX_SHORT_TEXT + 1);
    done(&start, &range(10, &[&long[1..]]));
    for (command, wanted, code) in [
        (range(10, &many), Refusal::TooManySubnets, "EDT-058"),
        (range(10, &[&long]), Refusal::SubnetTooLong, "EDT-059"),
        (
            range(30, &["10.0.0.0/8"]),
            Refusal::UnknownVlan(number(30)),
            "EDT-039",
        ),
    ] {
        let refusal = refused(&start, &command);
        assert_eq!((&refusal, refusal.code()), (&wanted, code));
    }
}

/// Le retirer de la liste n'ôte rien à ce qui le porte.
#[test]
fn un_vlan_retire_reste_sur_les_cables() {
    let start = with([(10, "Bureaux"), (20, "Serveurs")]);
    let next = done(&start, &remove(10));
    assert_eq!(said(&next), [(20, "Serveurs", RED)]);
    only_vlans(&start, &next);
    assert_eq!(next.aggregates(), start.aggregates(), "Po1 porte encore le 10");
    idle(&next, &remove(10));
}

/// Un fichier peut déclarer deux fois le même numéro. Le premier compte : il change seul, et les deux partent ensemble.
#[test]
fn un_numero_declare_deux_fois_part_en_une_fois() {
    let start = with([(10, "Premier"), (10, "Second"), (20, "Autre")]);
    let next = done(&start, &rename(10, "Bureaux"));
    assert_eq!(said(&next)[..2], [(10, "Bureaux", RED), (10, "Second", RED)]);
    assert_eq!(said(&done(&start, &remove(10))), [(20, "Autre", RED)]);
}

#[test]
fn un_schema_ne_declare_pas_plus_de_vlan_qu_il_n_en_existe() {
    let most = u16::try_from(MAX_VLANS).unwrap();
    let full = with((1..most).chain([1]).map(|own| (own, "")));
    let refusal = refused(&full, &all(&[most]));
    assert_eq!((&refusal, refusal.code()), (&Refusal::TooManyVlans, "EDT-040"));
    idle(&full, &all(&[1, 2]));
    let next = done(&full, &remove(1));
    assert_eq!(done(&next, &all(&[1, most])).vlans().len(), MAX_VLANS);
}

/// Un nom, une couleur ou un retrait ne touche ni à la description du schéma, ni aux détails d'un VLAN.
#[test]
fn regler_ou_retirer_un_vlan_garde_la_description_et_les_details() {
    let mut vlans = with([(10, "Bureaux"), (20, "Serveurs")]).vlans().to_vec();
    for (vlan, subnet) in vlans.iter_mut().zip(["10.0.10.0/24", "10.0.20.0/24"]) {
        vlan.details = Some(Arc::new(VlanDetails {
            usage: "data".to_owned(),
            subnets: vec![subnet.to_owned()],
            ..VlanDetails::default()
        }));
    }
    let start = office().with_vlans(vlans).unwrap();
    let start = start.with_description("Siège, deux étages").unwrap();
    let all = [rename(20, "Calcul"), recolor(20, GREY), remove(10), all(&[30])];
    let next = done(&start, &range(20, &[]));
    assert_eq!(next.vlans()[1].details.as_ref().unwrap().usage, "data");
    for command in all {
        let next = done(&start, &command);
        assert_eq!(next.description(), "Siège, deux étages", "{command:?}");
        let (old, new) = (
            &start.vlans()[1],
            &next.vlans().iter().find(|own| own.number == number(20)),
        );
        assert_eq!(new.unwrap().details, old.details, "{command:?}");
    }
}
