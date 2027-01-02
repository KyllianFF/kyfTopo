use super::super::ignored::*;
use super::*;
use crate::session::Session;
use kyf_edit::Command;
use kyf_model::{Cited, Ignored, MAX_IGNORED};

/// Joue une commande comme la fenêtre, et rend le schéma.
fn played(document: &Document, command: &Command) -> Document {
    let mut session = Session::new(document.clone());
    session.play(command).unwrap();
    session.document().clone()
}

/// Le même, avec ce point-là ignoré.
fn hidden(document: &Document, rule: Rule) -> Document {
    let found = whole(document.clone());
    let own = found.findings.iter().find(|finding| finding.rule == rule);
    played(document, &ignore(document, own.unwrap()))
}

fn counts(document: &Document) -> (usize, usize) {
    let found = whole(document.clone());
    (found.findings.len(), found.ignored.len())
}

/// Il quitte la liste, reste dans le groupe, et les autres gardent leur ordre.
#[test]
fn un_point_ignore_quitte_la_liste_et_se_reprend() {
    let before = planche();
    let all = whole(before.clone());
    assert!(all.ignored.is_empty());
    for finding in &all.findings {
        let after = played(&before, &ignore(&before, finding));
        let found = whole(after.clone());
        assert_eq!(found.ignored, std::slice::from_ref(finding));
        let others: Vec<&Finding> = all.findings.iter().filter(|own| *own != finding).collect();
        assert_eq!(found.findings.iter().collect::<Vec<_>>(), others);
        // Sans recalculer, c'est pareil.
        assert_eq!(all.sorted_out(&after).as_ref(), Some(&found));
        assert_eq!(found.sorted_out(&after), None);
        let back = played(&after, &resume(&after, &found.ignored[0]));
        assert_eq!(whole(back.clone()), all);
        assert!(back.ignored().is_empty());
    }
}

/// Renommer, déplacer ou ranger n'y change rien. Ce que la règle a lu, si : le point revient.
#[test]
fn un_point_ignore_revient_quand_il_n_est_plus_le_meme() {
    let vlan = hidden(&planche(), Rule::VlanMismatch);
    let moved = changed(&vlan, "SW-Etage2", |device| {
        device.name = "Autre".to_owned();
        device.position.x += 200.0;
    });
    assert_eq!(counts(&moved), (2, 1));
    let port = |document: &Document, list: &str| {
        changed(document, "SW-Etage2", |device| {
            let port = device.interfaces.iter_mut().find(|port| port.name == "1/25");
            port.unwrap().vlans.as_mut().unwrap().tagged = VlanList::parse(list);
        })
    };
    assert_eq!(counts(&port(&vlan, "99")), (3, 0));
    // Remis comme avant, c'est celui que l'on avait ignoré.
    assert_eq!(counts(&port(&port(&vlan, "99"), "10,99")), (2, 1));

    let address = hidden(&planche(), Rule::SameAddress);
    let both = |document: &Document, text: &str| {
        let mut document = document.clone();
        for name in ["PC-101", "PC-201"] {
            document = changed(&document, name, |device| {
                device.interfaces[0].address = Some(text.to_owned());
            });
        }
        document
    };
    assert_eq!(counts(&address), (2, 1));
    // Le masque écrit autrement : la même adresse.
    assert_eq!(counts(&both(&address, "10.0.10.101 255.255.255.0")), (2, 1));
    assert_eq!(counts(&both(&address, "10.0.10.77/24")), (3, 0));
}

/// Une panne qui coupe plus d'équipements n'est plus celle que l'on avait acceptée. Une qui en coupe moins l'est encore.
#[test]
fn une_panne_ignoree_revient_quand_elle_s_aggrave() {
    let before = hidden(&planche(), Rule::SinglePoint);
    assert_eq!(counts(&before), (2, 1));
    let own = before.ignored()[0].clone();
    assert_eq!(own.rule, "panne:9");
    for (noted, expected) in [(8, (3, 0)), (9, (2, 1)), (10, (2, 1))] {
        let own = Ignored {
            rule: format!("panne:{noted}"),
            ..own.clone()
        };
        assert_eq!(
            counts(&before.clone().with_ignored(vec![own]).unwrap()),
            expected,
            "{noted}"
        );
    }
}

/// L'un des deux équipements supprimé : rien ne se montre, rien n'empêche, et l'annuler rend le point ignoré.
#[test]
fn un_objet_supprime_ne_laisse_rien_a_voir() {
    let before = hidden(&planche(), Rule::SameAddress);
    let gone = before.devices().iter().find(|device| device.name == "PC-201");
    let gone = gone.unwrap().id.clone();
    let mut session = Session::new(before.clone());
    let delete = Command::Delete { objects: vec![gone] };
    session.play(&delete).unwrap();
    assert!(whole(session.document().clone()).ignored.is_empty());
    session.undo().unwrap();
    assert_eq!(counts(session.document()), (2, 1));
    session.redo().unwrap();
    // Le prochain point ignoré emporte la ligne qui ne sert plus.
    let next = hidden(session.document(), Rule::VlanMismatch);
    assert_eq!(next.ignored().len(), 1);
    assert!(next.ignored()[0].rule.starts_with("vlan:"));
}

/// Une règle d'une version plus récente reste, même si ses objets sont inconnus.
#[test]
fn une_regle_inconnue_reste_telle_quelle() {
    let newer = Ignored {
        rule: "regle-de-demain".to_owned(),
        objects: vec![Cited {
            object: id("inconnu"),
            port: None,
        }],
    };
    let start = planche().with_ignored(vec![newer.clone()]).unwrap();
    assert_eq!(counts(&start), (3, 0));
    let next = hidden(&start, Rule::SameAddress);
    assert_eq!((next.ignored().len(), &next.ignored()[0]), (2, &newer));
    let found = whole(next.clone());
    assert_eq!(
        played(&next, &resume(&next, &found.ignored[0])).ignored(),
        [newer]
    );
}

/// Ce qui s'écrit ne dit ni nom ni adresse, et un point ignoré deux fois n'a qu'une ligne.
#[test]
fn ce_qui_s_ecrit_ne_dit_rien_du_reseau() {
    let mut document = planche();
    for rule in [Rule::SinglePoint, Rule::VlanMismatch, Rule::SameAddress] {
        document = hidden(&document, rule);
    }
    assert_eq!((document.ignored().len(), counts(&document)), (3, (0, 3)));
    for own in document.ignored() {
        let (name, mark) = own.rule.split_once(':').unwrap();
        assert!(
            ["panne", "vlan", "adresse"].contains(&name) && !mark.contains('.'),
            "{own:?}"
        );
        assert_eq!(bare(&own.rule), name);
        assert!(is_known(name));
        // Sans son empreinte, il revient.
        let cut = Ignored {
            rule: name.to_owned(),
            ..own.clone()
        };
        assert_eq!(
            whole(document.clone().with_ignored(vec![cut]).unwrap()).ignored,
            []
        );
    }
    let found = whole(document.clone());
    let again = played(&document, &ignore(&document, &found.ignored[0]));
    assert_eq!(again.ignored().len(), 3);
}

/// Un agrégat en face de ports seuls a deux points : chacun s'ignore à part.
#[test]
fn deux_points_d_un_meme_agregat_s_ignorent_a_part() {
    let own = |vlans: &str| {
        Some(PortVlans {
            mode: PortMode::Trunk,
            tagged: VlanList::parse(vlans),
            ..PortVlans::default()
        })
    };
    let port = |rank: usize, vlans| Interface {
        vlans,
        ..Interface::new(id(&format!("p{rank}")), format!("1/{rank}"))
    };
    let (mut a, mut b) = (device("switch", "A"), device("switch", "B"));
    a.interfaces = vec![port(0, None), port(1, None)];
    b.interfaces = vec![port(0, own("20")), port(1, own("30"))];
    let end = |device: &str, rank: usize| kyf_model::End {
        device: id(device),
        interface: Some(id(&format!("p{rank}"))),
    };
    let links = (0..2).map(|rank| {
        let name = id(&format!("l{rank}"));
        Link::new(name, end("A", rank), end("B", rank), Medium::Copper)
    });
    let bundle = kyf_model::Aggregate {
        vlans: own("10"),
        ..kyf_model::Aggregate::new(id("g"), id("A"), "Po1", vec![id("p0"), id("p1")])
    };
    let mut document = Document::new("Essai", vec![a, b], links.collect())
        .and_then(|own| own.with_aggregates(vec![bundle]))
        .unwrap();
    assert_eq!(counts(&document), (2, 0));
    document = hidden(&document, Rule::VlanMismatch);
    assert_eq!(counts(&document), (1, 1));
    document = hidden(&document, Rule::VlanMismatch);
    assert_eq!(counts(&document), (0, 2));
}

/// Un pas à annuler, et rien en lecture seule.
#[test]
fn ignorer_s_annule_et_respecte_la_lecture_seule() {
    let start = planche();
    let found = whole(start.clone());
    let command = ignore(&start, &found.findings[1]);
    let mut session = Session::new(start.clone());
    session.play(&command).unwrap().unwrap();
    assert!(session.is_changed());
    session.undo().unwrap();
    assert_eq!(*session.document(), start);
    session.redo().unwrap();
    assert_eq!(session.document().ignored().len(), 1);
    session.undo().unwrap();
    session.freeze(true);
    assert!(session.play(&command).is_err());
    assert!(session.document().ignored().is_empty());
}

/// Le fichier en garde 200 : au-delà, un refus clair, et rien ne change.
#[test]
fn un_schema_garde_deux_cents_points_ignores() {
    let other = |rank: usize| Ignored {
        rule: format!("demain-{rank}"),
        objects: Vec::new(),
    };
    let full = planche()
        .with_ignored((0..MAX_IGNORED).map(other).collect())
        .unwrap();
    let found = whole(full.clone());
    let mut session = Session::new(full.clone());
    let refused = session.play(&ignore(&full, &found.findings[0])).unwrap_err();
    assert_eq!(
        crate::texts::refused(&refused).to_string(),
        "Un schéma garde 200 points ignorés au plus. Rétablissez-en un d'abord."
    );
    assert_eq!(*session.document(), full);
}

/// Écrit puis relu, le point est encore ignoré.
#[test]
fn un_point_ignore_reste_dans_le_fichier() {
    let before = hidden(&planche(), Rule::SameAddress);
    let bytes = kyf_format::write(&before, &Default::default(), &kyf_format::Routes::new(), None).unwrap();
    let read = kyf_format::read(&bytes).unwrap().document;
    assert_eq!((read.ignored(), counts(&read)), (before.ignored(), (2, 1)));
}

fn trunk(list: &str) -> Option<PortVlans> {
    Some(PortVlans {
        mode: PortMode::Trunk,
        tagged: VlanList::parse(list),
        ..PortVlans::default()
    })
}

/// Un switch dont chaque interface a ces VLAN : `p0`, `p1`…
fn switch(name: &str, vlans: &[Option<PortVlans>]) -> Device {
    let ports = vlans.iter().enumerate().map(|(rank, own)| Interface {
        vlans: own.clone(),
        ..Interface::new(id(&format!("p{rank}")), format!("1/{rank}"))
    });
    Device {
        interfaces: ports.collect(),
        ..device("switch", name)
    }
}

fn wire(name: &str, [a, b]: [(&str, usize); 2]) -> Link {
    let end = |(device, rank): (&str, usize)| kyf_model::End {
        device: id(device),
        interface: Some(id(&format!("p{rank}"))),
    };
    Link::new(id(name), end(a), end(b), Medium::Copper)
}

/// Le même câble, mais plus entre les mêmes bouts, ou plus dans le même sens : ce n'est pas le point que l'on avait accepté.
#[test]
fn un_cable_rebranche_ou_aux_vlan_echanges_revient() {
    let between = |lists: [&str; 3], ends| {
        let names = ["A", "B", "C"].into_iter().zip(lists);
        let devices = names.map(|(name, list)| switch(name, &[trunk(list), trunk(list)]));
        Document::new("Essai", devices.collect(), vec![wire("l", ends)]).unwrap()
    };
    let lists = ["10", "20", "20"];
    let start = hidden(&between(lists, [("A", 0), ("B", 0)]), Rule::VlanMismatch);
    let then = |lists, ends| {
        let own = start.ignored().to_vec();
        counts(&between(lists, ends).with_ignored(own).unwrap())
    };
    assert_eq!(then(lists, [("A", 0), ("B", 0)]), (0, 1));
    // Tiré en sens contraire, c'est le même.
    assert_eq!(then(lists, [("B", 0), ("A", 0)]), (0, 1));
    assert_eq!(then(lists, [("A", 0), ("C", 0)]), (1, 0));
    assert_eq!(then(lists, [("A", 0), ("B", 1)]), (1, 0));
    assert_eq!(then(["20", "10", "20"], [("A", 0), ("B", 0)]), (1, 0));
}

/// Un agrégat de A, face à des ports seuls de B.
fn facing(own: &str, ports: [&str; 2]) -> Document {
    let devices = vec![switch("A", &[None, None]), switch("B", &ports.map(trunk))];
    let links = (0..2).map(|rank| wire(&format!("l{rank}"), [("A", rank), ("B", rank)]));
    let bundle = kyf_model::Aggregate {
        vlans: trunk(own),
        ..kyf_model::Aggregate::new(id("g"), id("A"), "Po1", vec![id("p0"), id("p1")])
    };
    Document::new("Essai", devices, links.collect())
        .and_then(|own| own.with_aggregates(vec![bundle]))
        .unwrap()
}

/// Corriger l'un de ses points ne touche pas à l'autre.
#[test]
fn corriger_un_point_d_un_agregat_laisse_l_autre_ignore() {
    let start = facing("10", ["20", "30"]);
    for (rank, fixed) in [(1, ["10", "30"]), (0, ["20", "10"])] {
        let found = whole(start.clone()).findings;
        let own = played(&start, &ignore(&start, &found[rank])).ignored().to_vec();
        let after = facing("10", fixed).with_ignored(own).unwrap();
        assert_eq!(counts(&after), (0, 1), "{rank}");
        assert_eq!(whole(after).ignored[0].id, found[rank].id);
    }
}

/// Deux câbles font un seul point si la phrase est la même. Elle abrège les longues listes : ce qu'elle tait compte aussi.
#[test]
fn ce_qu_une_longue_liste_abrege_fait_revenir_le_point() {
    let long = "20,30,40,50,60,70,80,90,100";
    let start = hidden(&facing("10", [long, long]), Rule::VlanMismatch);
    assert_eq!(counts(&start), (0, 1));
    let other = facing("10", [long, "20,30,40,50,60,70,80,90,200"]);
    let after = other.with_ignored(start.ignored().to_vec()).unwrap();
    assert_eq!(counts(&after), (1, 0));
}

/// Aucune panne ne coupe plus d'équipements que le schéma n'en a : un tel nombre ne vient pas d'ici, et tairait toutes les suivantes.
#[test]
fn une_panne_impossible_ne_tait_rien() {
    let before = hidden(&planche(), Rule::SinglePoint);
    let most = before.devices().len();
    for (noted, expected) in [
        (most.to_string(), (2, 1)),
        ((most + 1).to_string(), (3, 0)),
        (u64::MAX.to_string(), (3, 0)),
    ] {
        let own = Ignored {
            rule: format!("panne:{noted}"),
            ..before.ignored()[0].clone()
        };
        let after = before.clone().with_ignored(vec![own]).unwrap();
        assert_eq!(counts(&after), expected, "{noted}");
    }
}

/// La fenêtre les range à chaque modification : 10 000 points et 200 lignes ne la figent pas.
#[test]
fn beaucoup_de_points_se_rangent_vite() {
    let devices = (0..20_000).map(|rank| {
        let mut own = device("pc", &format!("PC-{rank}"));
        let pair = rank / 2;
        own.address = Some(format!("10.{}.{}.1/8", pair / 250, pair % 250));
        own
    });
    let document = Document::new("Essai", devices.collect(), Vec::new()).unwrap();
    let found = review(&Arc::new(document.clone()));
    assert_eq!(found.findings.len(), 10_000);
    let lines = found.findings.iter().rev().take(200);
    let document = document
        .with_ignored(lines.map(|own| own.point.clone()).collect())
        .unwrap();
    let sorted = found.sorted_out(&document).unwrap();
    assert_eq!(sorted.ignored.len(), 200);
    let start = Instant::now();
    assert!(sorted.sorted_out(&document).is_none());
    let passed = start.elapsed();
    eprintln!("ranger 10 000 points : {passed:?}");
    // Large : l'essai n'est pas optimisé. Un parcours de la liste pour chaque point en demandait dix fois plus.
    assert!(passed < std::time::Duration::from_millis(400), "{passed:?}");
}
