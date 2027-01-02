mod failure;
mod ignored;
mod negotiation;
mod texts;
mod vlan;

use super::*;
use crate::samples::{Template, bundles, generated, siege, template};
use kyf_model::{
    Interface, Link, Medium, Patch, PortMode, PortNature, PortVlans, Position, Relation, RelationKind,
    VlanId, VlanList,
};
use std::collections::HashSet;
use std::time::Instant;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

/// Un équipement dont le nom est aussi l'identifiant.
fn device(kind: &str, name: &str) -> Device {
    Device::new(id(name), kind, name, Position::default())
}

fn reviewed(devices: Vec<Device>, links: Vec<Link>) -> Vec<Finding> {
    checked(Document::new("Essai", devices, links).unwrap())
}

fn checked(document: Document) -> Vec<Finding> {
    whole(document).findings
}

/// La revue, et ce qui est vrai de toutes.
fn whole(document: Document) -> Review {
    let document = Arc::new(document);
    let found = review(&document);
    assert_eq!(review(&document), found, "deux fois la même");
    let Review {
        findings, outages, ..
    } = &found;
    let has_outage = findings.iter().any(|finding| finding.rule == Rule::SinglePoint);
    assert!(!has_outage || *outages == Outages::Checked);
    let ids: HashSet<&str> = findings.iter().map(|finding| finding.id.as_str()).collect();
    assert_eq!(ids.len(), findings.len(), "un identifiant deux fois");
    let is_sorted = findings.is_sorted_by_key(|finding| (finding.rule.topic(), finding.rule));
    assert!(is_sorted);
    for finding in findings {
        assert!(!finding.devices.is_empty(), "{finding:?}");
        let mut placed: Vec<&ObjectId> = finding.places.iter().map(|(device, _)| device).collect();
        placed.dedup();
        let is_address = finding.rule == Rule::SameAddress;
        assert!(
            placed.is_empty() != is_address && (!is_address || placed.into_iter().eq(&finding.devices)),
            "{finding:?}"
        );
        let is_pair = matches!(finding.rule, Rule::VlanMismatch | Rule::Negotiation);
        assert!(finding.between.is_empty() || is_pair);
        assert_eq!(finding.bundles.len() == 2, finding.rule == Rule::Negotiation);
        let ranks: Vec<_> = finding.devices.iter().map(|id| document.rank(id)).collect();
        assert!(
            ranks.iter().all(Option::is_some) && ranks.is_sorted_by(|a, b| a < b),
            "{finding:?}"
        );
        let links: HashSet<&ObjectId> = document.links().iter().map(|link| &link.id).collect();
        assert!(finding.links.iter().all(|id| links.contains(id)), "{finding:?}");
        assert!(!finding.title.ends_with('.') && finding.reason.ends_with('.'));
    }
    found
}

fn titles(findings: &[Finding]) -> Vec<&str> {
    findings.iter().map(|finding| finding.title.as_str()).collect()
}

/// Le même document, un équipement changé.
fn changed(document: &Document, name: &str, change: impl Fn(&mut Device)) -> Document {
    let rank = document.devices().iter().position(|device| device.name == name);
    let rank = rank.unwrap();
    let before = document.devices()[rank].clone();
    let mut after = before.clone();
    change(&mut after);
    let patch = Patch {
        devices: vec![kyf_model::Change::replaced(rank, before, after)],
        ..Patch::default()
    };
    document.apply(&patch).unwrap()
}

/// La planche 2D : le réseau du siège, où PC-201 a pris l'adresse de PC-101, et où SW-Etage2 a perdu le VLAN 30.
fn planche() -> Document {
    let document = changed(&siege().unwrap(), "PC-201", |device| {
        device.interfaces[0].address = Some("10.0.10.101/24".to_owned());
    });
    changed(&document, "SW-Etage2", |device| {
        let port = device.interfaces.iter_mut().find(|port| port.name == "1/25");
        port.unwrap().vlans.as_mut().unwrap().tagged = VlanList::parse("10,99");
    })
}

#[test]
fn la_revue_dit_ce_que_dit_la_planche() {
    let document = planche();
    let findings = checked(document.clone());
    let said: Vec<[&str; 4]> = findings
        .iter()
        .map(|finding| {
            let topic = finding.rule.topic().name();
            [topic, &*finding.title, &*finding.between, &*finding.reason]
        })
        .collect();
    assert_eq!(
        said,
        [
            [
                "Sécurité",
                "« SW-Core » est un point unique de panne",
                "",
                "Sur ce schéma, sa panne coupe 9 équipements d'Internet. Pour l'éviter : un second cœur relié aux mêmes voisins, et la bascule réglée entre les deux.",
            ],
            [
                "Cohérence",
                "Câble « 1/5 — 1/25 » : VLAN différents aux extrémités",
                "Entre SW-Core et SW-Etage2.",
                "Tagués 10,30,99 d'un côté, 10,99 de l'autre : le VLAN 30 ne passe pas.",
            ],
            [
                "Cohérence",
                "Adresse 10.0.10.101 utilisée par PC-101 et PC-201",
                "",
                "Deux équipements avec la même adresse se gênent, sauf si elle est partagée exprès (VRRP, cluster, anycast).",
            ],
        ]
    );
    let names = |finding: &Finding| -> Vec<String> {
        let ids = finding.devices.iter();
        ids.map(|id| document.device(id).unwrap().name.clone()).collect()
    };
    assert_eq!(names(&findings[0]), ["SW-Core"]);
    assert_eq!(names(&findings[1]), ["SW-Core", "SW-Etage2"]);
    assert_eq!(names(&findings[2]), ["PC-101", "PC-201"]);
    let links: Vec<usize> = findings.iter().map(|finding| finding.links.len()).collect();
    assert_eq!(links, [0, 1, 0]);
}

/// Des réseaux sains : aucun doublon, aucun VLAN perdu, et une seule sorte de point.
#[test]
fn les_exemples_n_ont_que_de_vrais_points() {
    assert_eq!(
        titles(&checked(siege().unwrap())),
        ["« SW-Core » est un point unique de panne"]
    );
    for one in Template::ALL {
        let found = checked(template(one).unwrap());
        let expected: &[&str] = match one {
            Template::DataCenter => &["« Cœur » est un point unique de panne"],
            _ => &[],
        };
        assert_eq!(titles(&found), expected, "{one:?}");
    }
    assert!(checked(bundles().unwrap()).is_empty());
    for count in [50, 500, 2_000] {
        let found = checked(generated(count).unwrap());
        let others = found.iter().filter(|finding| finding.rule != Rule::SinglePoint);
        assert_eq!(others.count(), 0, "{count}");
        eprintln!("{count} équipements : {} points uniques de panne", found.len());
    }
}

/// Renommer, déplacer ou réécrire une adresse ne change pas l'identifiant, et il ne dit rien de privé.
#[test]
fn un_identifiant_ne_suit_que_les_objets() {
    let ids = |document: &Document| -> Vec<String> {
        let findings = checked(document.clone());
        findings.into_iter().map(|finding| finding.id).collect()
    };
    let before = planche();
    let mut after = before.clone();
    let names: Vec<String> = before
        .devices()
        .iter()
        .map(|device| device.name.clone())
        .collect();
    for (rank, name) in names.iter().enumerate() {
        after = changed(&after, name, |device| {
            device.name = format!("Autre {rank}");
            device.position.x += 40.0;
            for port in &mut device.interfaces {
                if port.address.as_deref() == Some("10.0.10.101/24") {
                    port.address = Some("10.0.10.77/24".to_owned());
                }
            }
        });
    }
    assert_eq!(ids(&before), ids(&after));
    for id in ids(&before) {
        assert!(
            !id.contains("10.0.") && names.iter().all(|name| !id.contains(name)),
            "{id}"
        );
    }
}

#[test]
fn beaucoup_d_equipements_se_comptent() {
    let with = |count: usize| {
        let devices = (1..=count).map(|rank| {
            let mut own = device("pc", &format!("PC-{rank}"));
            own.address = Some("10.0.0.1".to_owned());
            own
        });
        reviewed(devices.collect(), Vec::new())
    };
    let title = |count| with(count)[0].title.clone();
    assert_eq!(title(2), "Adresse 10.0.0.1 utilisée par PC-1 et PC-2");
    assert_eq!(title(3), "Adresse 10.0.0.1 utilisée par PC-1, PC-2 et PC-3");
    assert_eq!(title(4), "Adresse 10.0.0.1 utilisée par PC-1, PC-2 et 2 autres");
    assert_eq!(
        title(1_202),
        "Adresse 10.0.0.1 utilisée par PC-1, PC-2 et 1\u{202f}200 autres"
    );
    assert_eq!(with(4)[0].devices.len(), 4);
    // L'identifiant reste court, et change quand un équipement s'ajoute.
    let id = |count| with(count)[0].id.clone();
    assert_eq!(id(3), "adresse:PC-1+PC-2+PC-3");
    assert!(id(1_202).len() < 200 && id(1_202) != id(1_203));
    // Un nom vide, ou sur deux lignes, se lit quand même.
    let mut devices = vec![device("pc", "a"), device("pc", "b")];
    for (device, name) in devices.iter_mut().zip(["", "PC\n2"]) {
        device.name = name.to_owned();
        device.address = Some("10.0.0.1".to_owned());
    }
    let title = &reviewed(devices, Vec::new())[0].title;
    assert_eq!(title, "Adresse 10.0.0.1 utilisée par Équipement sans nom et PC 2");
}

/// L'adresse de gestion ou un port, dans l'ordre du document : l'écran sait quoi ouvrir.
#[test]
fn une_adresse_en_double_dit_ou_elle_est_ecrite() {
    let port = |own: &str, address: &str| Interface {
        address: Some(address.to_owned()),
        ..Interface::new(id(own), own)
    };
    let mut devices = ["A", "B", "C", "D"].map(|name| device("serveur", name));
    devices[0].interfaces = vec![port("a1", "10.0.0.9"), port("a2", "10.0.0.1/24")];
    devices[1].address = Some("10.0.0.1".to_owned());
    devices[2].address = Some("10.0.0.1".to_owned());
    devices[2].interfaces = vec![port("c1", "10.0.0.1")];
    devices[3].address = Some("10.0.0.2".to_owned());
    let found = reviewed(devices.into(), Vec::new());
    assert_eq!(found.len(), 1, "{found:?}");
    let places = [("A", Some("a2")), ("B", None), ("C", None), ("C", Some("c1"))];
    assert_eq!(
        found[0].places,
        places.map(|(device, port)| (id(device), port.map(id)))
    );
    assert_eq!(found[0].devices, ["A", "B", "C"].map(id));
}

#[test]
fn un_schema_vide_n_a_rien_a_revoir() {
    let found = whole(Document::new("Vide", Vec::new(), Vec::new()).unwrap());
    assert!(found.findings.is_empty());
    assert_eq!(found.outages, Outages::NoInternet);
    assert_eq!(
        Topic::ALL.map(Topic::name),
        ["Sécurité", "Cohérence", "Lisibilité"]
    );
}

/// Les temps, à 2 000 équipements puis au pire cas permis. Ils sont écrits, et bornés très largement.
#[test]
fn la_revue_est_rapide() {
    // Vingt mille équipements en file, vingt mille câbles, cinq cent mille ports, tous avec des VLAN et une adresse.
    let count = 20_000_usize;
    let tagged = ["10,20,30", "10,20,40"].map(VlanList::parse);
    let devices = (0..count).map(|rank| {
        let kind = if rank == 0 { "internet" } else { "switch" };
        let mut own = device(kind, &rank.to_string());
        let ports = (0..25_usize).map(|port| Interface {
            vlans: Some(PortVlans {
                mode: PortMode::Trunk,
                untagged: None,
                tagged: tagged[port % 2].clone(),
                voice: None,
            }),
            address: Some(format!("10.{}.{}.{port}/8", rank / 250, rank % 250)),
            ..Interface::new(id(&port.to_string()), port.to_string())
        });
        own.interfaces = ports.collect();
        own
    });
    let end = |device: usize, port: usize| kyf_model::End {
        device: id(&device.to_string()),
        interface: Some(id(&port.to_string())),
    };
    let links = (1..count).map(|rank| {
        // Une file, puis une branche à chaque dixième.
        let above = if rank % 10 == 0 { rank - 5 } else { rank - 1 };
        Link::new(
            id(&format!("l{rank}")),
            end(above, 1),
            end(rank, 0),
            Medium::Copper,
        )
    });
    let worst = Document::new("Pire cas", devices.collect(), links.collect()).unwrap();
    for (name, document) in [
        ("2 000 équipements", generated(2_000).unwrap()),
        ("pire cas", worst),
    ] {
        let document = Arc::new(document);
        let clock = Instant::now();
        let addresses = AddressBook::new(&document);
        let read = clock.elapsed();
        let clashes = addresses.clashes().len();
        let compared = clock.elapsed() - read;
        let clock = Instant::now();
        let cables = super::vlan::find(&document).len();
        let vlans = clock.elapsed();
        let points = super::failure::find(&document).0.len();
        let failures = clock.elapsed() - vlans;
        let clock = Instant::now();
        let all = review(&document).findings.len();
        let whole = clock.elapsed();
        eprintln!(
            "{name} : tout {whole:?} pour {all} points ; adresses {read:?} + {compared:?} ({clashes}), VLAN {vlans:?} ({cables}), pannes {failures:?} ({points})"
        );
        assert_eq!(all, clashes + cables + points);
        assert!(whole.as_secs() < 30, "{name}");
    }
}

/// Un autre fil peut la calculer.
#[test]
fn la_revue_passe_d_un_fil_a_l_autre() {
    let document = Arc::new(planche());
    let other = Arc::clone(&document);
    let there = std::thread::spawn(move || review(&other)).join().unwrap();
    assert_eq!(there, review(&document));
}
