use super::*;
use kyf_model::{Aggregate, End, Lacp};

const SAID: [Option<Lacp>; 4] = [Some(Lacp::Active), Some(Lacp::Passive), Some(Lacp::Static), None];

/// « Po1 » de chaque côté, deux câbles entre les deux, puis ce qu'on y change.
fn with(
    kinds: [&str; 2],
    said: [Option<Lacp>; 2],
    change: impl Fn(&mut Vec<Device>, &mut Vec<Link>),
) -> Review {
    let side = |name: &str, kind: &str| {
        let mut device = device(kind, name);
        device.interfaces = (1..=3)
            .map(|rank| Interface::new(id(&format!("p{rank}")), format!("1/{rank}")))
            .collect();
        device
    };
    let mut devices = vec![side("SW-Core", kinds[0]), side("SW-Etage1", kinds[1])];
    let end = |device: &str, rank: usize| End {
        device: id(device),
        interface: Some(id(&format!("p{rank}"))),
    };
    let cable = |rank: usize| {
        let (a, b) = (end("SW-Core", rank), end("SW-Etage1", rank));
        Link::new(id(&format!("c{rank}")), a, b, Medium::Copper)
    };
    let mut links = vec![cable(1), cable(2)];
    change(&mut devices, &mut links);
    let bundle = |own: &str, device: &str, lacp| Aggregate {
        lacp,
        ..Aggregate::new(id(own), id(device), "Po1", vec![id("p1"), id("p2")])
    };
    let bundles = vec![
        bundle("ga", "SW-Core", said[0]),
        bundle("gb", "SW-Etage1", said[1]),
    ];
    let document = Document::new("Essai", devices, links).unwrap();
    whole(document.with_aggregates(bundles).unwrap())
}

fn between(a: Option<Lacp>, b: Option<Lacp>) -> Review {
    with(["switch-coeur", "switch"], [a, b], |_, _| ())
}

/// La planche 2S, son tableau « Ce qui s'accorde », et ce qui n'est pas dit : jamais une erreur.
#[test]
fn les_negociations_s_accordent_ou_non() {
    use Lacp::{Active, Passive, Static};
    for a in SAID {
        for b in SAID {
            let found = between(a, b);
            let is_wrong = matches!(
                (a, b),
                (Some(Passive), Some(Passive))
                    | (Some(Active | Passive), Some(Static))
                    | (Some(Static), Some(Active | Passive))
            );
            assert_eq!(found.findings.len(), usize::from(is_wrong), "{a:?} {b:?}");
            let silent = [(a, "ga"), (b, "gb")]
                .into_iter()
                .filter(|(own, _)| own.is_none());
            let silent: Vec<ObjectId> = silent.map(|(_, own)| id(own)).collect();
            assert_eq!(found.unsaid, silent, "{a:?} {b:?}");
        }
    }
}

#[test]
fn un_point_dit_ce_qui_se_passe_et_quoi_faire() {
    let found = between(Some(Lacp::Passive), Some(Lacp::Passive)).findings;
    let own = &found[0];
    assert_eq!(own.title, "Agrégat « Po1 — Po1 » : LACP passif des deux côtés");
    assert_eq!(own.between, "Entre SW-Core et SW-Etage1.");
    assert_eq!(
        own.reason,
        "Chacun attend l'autre : les câbles ne se réunissent pas. Mettez l'un des deux en actif."
    );
    assert_eq!(own.rule.topic(), Topic::Coherence);
    // Un seul point pour la paire, avec tous ses câbles.
    assert_eq!(own.links, [id("c1"), id("c2")]);
    assert_eq!(
        own.bundles,
        [(id("SW-Core"), id("ga")), (id("SW-Etage1"), id("gb"))]
    );
    let found = between(Some(Lacp::Static), Some(Lacp::Active)).findings;
    assert_eq!(
        found[0].title,
        "Agrégat « Po1 — Po1 » : négociation différente aux extrémités"
    );
    assert_eq!(
        found[0].reason,
        "LACP d'un côté, statique de l'autre : le lien peut rester coupé, ou perdre des données. Réglez les deux côtés pareil."
    );
}

/// Dans le doute, elle se tait : ni point, ni conseil.
#[test]
fn un_agregat_en_travaux_ne_dit_rien() {
    let passive = [Some(Lacp::Passive); 2];
    let quiet = |kinds: [&str; 2], change: fn(&mut Vec<Device>, &mut Vec<Link>)| {
        for said in [passive, [None; 2]] {
            let found = with(kinds, said, change);
            assert!(found.findings.is_empty() && found.unsaid.is_empty(), "{kinds:?}");
        }
    };
    let switches = ["switch", "switch"];
    // Tous ses ports sont coupés d'un côté.
    quiet(switches, |devices, _| {
        devices[0]
            .interfaces
            .iter_mut()
            .for_each(|port| port.disabled = true);
    });
    // Un câble n'est réuni que d'un côté.
    quiet(switches, |_, links| links[1].b.interface = Some(id("p3")));
    quiet(switches, |_, links| links[1].a.interface = None);
    quiet(switches, |_, links| {
        links.iter_mut().for_each(|link| link.medium = Medium::Wan)
    });
    quiet(["switch", "internet"], |_, _| ());
    quiet(switches, |_, links| links.clear());
    // Un port coupé sur deux : l'autre suffit à le dire.
    let found = with(switches, passive, |devices, _| {
        devices[1].interfaces[0].disabled = true
    });
    assert_eq!(found.findings[0].links, [id("c2")]);
}
