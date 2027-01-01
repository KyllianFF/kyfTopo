//! Le VLAN de voix d'un port d'accès y passe aussi, tagué.

use super::*;
use crate::legend::Legend;

fn two(kinds: [&str; 2], a: &str, b: &str) -> Document {
    plan(
        &[("SW-A", kinds[0]), ("SW-B", kinds[1])],
        &[["SW-A", "SW-B", a, b]],
        &[(30, "Voix")],
    )
}

/// La phrase de la Revue sur les VLAN de ce câble.
fn reviewed(document: &Document) -> Option<String> {
    let review = crate::review::review(&Arc::new(document.clone()));
    let mut all = review.findings.into_iter();
    all.find(|one| one.id.starts_with("vlan:")).map(|one| one.reason)
}

/// Les types des deux équipements, ce que note chacun, puis ce que disent l'étiquette et la Revue.
type Said<'a> = ([&'a str; 2], &'a str, &'a str, Option<&'a str>, Option<String>);

/// La vue, son menu, la légende et la Revue, pour le VLAN 30 d'un seul câble.
#[test]
fn partout_le_vlan_de_voix_compte() {
    let hosts = ["switch", "telephone"];
    let switches = ["switch", "switch"];
    let lost = |said: &str| Some(format!("{said}\u{a0}: le VLAN 30 ne passe pas.").replace('\u{a0}', " "));
    let mixed = |end: &str| Some(format!("Non tagué 10 d'un côté, 30 de l'autre : {end}."));
    let cases: [Said<'_>; 13] = [
        // Un poste ou un téléphone au bout : rien à redire, même si le téléphone note le 30 comme le sien.
        (hosts, "10 v 30", "", Some("T 30"), None),
        (hosts, "10 v 30", "10", Some("T 30"), None),
        (hosts, "10 v 30", "30", Some("T 30"), None),
        (hosts, "10 v 30", "10 v 30", Some("T 30"), None),
        (hosts, "10 v 30", "10 t 30", Some("T 30"), None),
        (switches, "10 v 30", "10 v 30", Some("T 30"), None),
        (switches, "10 v 30", "10 t 30,40", Some("T 30"), None),
        // « Tous », et un accès qui ne dit que son VLAN : la Revue se tait, comme pour un trunk.
        (switches, "10 v 30", "t 1-4094", Some("T 30"), None),
        (switches, "10 v 30", "10", None, None),
        (
            switches,
            "10 v 30",
            "10 t 20,40",
            Some("T 30, côté SW-A seulement"),
            lost("Voix 30 d'un côté, tagués 20,40 de l'autre"),
        ),
        (
            switches,
            "10 t 20",
            "10 v 30",
            Some("T 30, côté SW-B seulement"),
            lost("Tagué 20 d'un côté, voix 30 de l'autre"),
        ),
        (
            switches,
            "10 v 30",
            "10 v 40",
            Some("T 30, côté SW-A seulement"),
            Some("Voix 30 d'un côté, 40 de l'autre : les VLAN 30,40 ne passent pas.".to_owned()),
        ),
        (
            switches,
            "10 v 30",
            "30",
            Some("T 30 / U 30"),
            mixed("les deux VLAN peuvent se mélanger, ou être bloqués"),
        ),
    ];
    for (kinds, a, b, said, reason) in cases {
        let what = format!("{kinds:?} [{a}] [{b}]");
        let document = two(kinds, a, b);
        let passing = on(&document, 30).unwrap();
        let sign = passing.signs.values().next().map(|sign| &*sign.text);
        assert_eq!(sign, said, "{what}");
        assert_eq!(
            all(&document).into_iter().find(|one| one.number == vlan(30)),
            Some(passing.vlan),
            "{what}"
        );
        assert_eq!(reviewed(&document), reason, "{what}");
        let legend = Legend::of(&document);
        let own = legend.vlans.iter().find(|one| one.number == vlan(30)).unwrap();
        let sign = if b == "30" { "U 30" } else { "T 30" };
        assert_eq!((own.sign(), own.cables), (sign.to_owned(), 1), "{what}");
        assert!(legend.letters[0], "{what}");
    }
}

/// Non déclaré, il est dans la liste ; dans un trunk ou un hybride, seule la liste compte ; égal au sien, il ne s'ajoute pas.
#[test]
fn seul_un_acces_a_un_vlan_de_voix() {
    let bare = |a: &str| {
        let document = plan(
            &[("SW-A", "switch"), ("SW-B", "switch")],
            &[["SW-A", "SW-B", a, ""]],
            &[],
        );
        let known = all(&document);
        let signs = known.iter().map(|one| {
            let passing = on(&document, one.number.number()).unwrap();
            passing.signs.values().next().unwrap().text.clone()
        });
        signs.collect::<Vec<_>>()
    };
    assert_eq!(bare("10 v 30"), ["U 10", "T 30"]);
    assert_eq!(bare("v 30"), ["T 30"]);
    assert_eq!(bare("30 v 30"), ["U 30"]);
    for mode in [PortMode::Trunk, PortMode::Hybrid] {
        let own = PortVlans {
            mode,
            untagged: Some(vlan(10)),
            tagged: VlanList::parse("20"),
            voice: Some(vlan(30)),
        };
        let document = plan(
            &[("SW-A", "switch"), ("SW-B", "switch")],
            &[["SW-A", "SW-B", "10", "10"]],
            &[],
        );
        let mut devices = document.devices().to_vec();
        devices[0].interfaces[0].vlans = Some(own);
        let document = Document::new("Plan", devices, document.links().to_vec()).unwrap();
        assert!(on(&document, 30).is_none());
        assert_eq!(Legend::of(&document).vlans.len(), 2);
    }
}
