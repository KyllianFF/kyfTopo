use super::*;
use crate::body::Body;
use crate::tests::{any_document, device, link};
use kyf_model::Device;
use kyf_scene::label::Side;
use kyf_scene::{MAX_ZOOM, NAMES_FROM, Point, Rect, View};

/// Les paliers, un zoom juste avant chacun et un entre deux.
fn zooms() -> Vec<f64> {
    let next = STEPS.into_iter().skip(1).chain([MAX_ZOOM]);
    STEPS
        .into_iter()
        .zip(next)
        .flat_map(|(step, next)| [step, f64::midpoint(step, next), next * 0.999])
        .chain([MAX_ZOOM])
        .collect()
}

/// Une adresse inventée pour chaque équipement.
fn addresses(document: &Document) -> Texts {
    let address = |rank: usize| format!("10.0.{}.{}/24", rank / 250, rank % 250 + 1);
    Texts {
        addresses: (0..document.devices().len())
            .map(|rank| Some(address(rank).into()))
            .collect(),
    }
}

fn document(devices: Vec<Device>, links: Vec<kyf_model::Link>) -> Document {
    Document::new("Essai", devices, links).unwrap()
}

fn placed(document: &Document, texts: &Texts) -> Labels {
    place(document, &crate::layout(document).cables, texts)
}

/// Contrôle les règles, deux à deux et sans l'aide de [`Board`] : rien ne se touche, un nom qui se voit reste.
fn check(document: &Document, labels: &Labels, what: &str) {
    let bodies: Vec<Rect> = document
        .devices()
        .iter()
        .map(|device| Body::new(device).extent)
        .collect();
    let mut before = vec![false; bodies.len()];
    for zoom in zooms() {
        let view = View {
            zoom,
            origin: Point::default(),
        };
        let mut shown: Vec<(usize, Rect)> = Vec::new();
        for (rank, own) in labels.devices.iter().enumerate() {
            let own: Vec<Rect> = own
                .iter()
                .filter_map(|label| view.label(label))
                .map(|label| label.place)
                .collect();
            assert!(own.len() <= 1, "{what} : deux étiquettes à la fois");
            assert!(
                own.len() == 1 || !before[rank],
                "{what} : une étiquette disparaît à {zoom}"
            );
            before[rank] = own.len() == 1;
            shown.extend(own.into_iter().map(|place| (rank, place)));
        }
        for (rank, (owner, place)) in shown.iter().enumerate() {
            for (other, near) in &shown[rank + 1..] {
                assert!(
                    // Un pixel de vide : chacun se cale sur un pixel entier.
                    !place.expand(0.99).intersects(near),
                    "{what} à {zoom} : {owner} et {other}"
                );
            }
            for (other, body) in bodies.iter().enumerate() {
                // Deux équipements l'un sur l'autre n'ont pas de vide entre eux : leurs noms non plus.
                let margin = if bodies[*owner].intersects(body) {
                    -1e-6
                } else {
                    0.99
                };
                assert!(
                    other == *owner || !place.expand(margin).intersects(&view.rect_to_screen(body)),
                    "{what} à {zoom} : le nom de {owner} sur {other}"
                );
            }
        }
    }
    for own in &labels.devices {
        for pair in own.windows(2) {
            assert!(pair[0].until == pair[1].from, "{what} : un trou dans les zooms");
            assert!(pair[0].anchor == pair[1].anchor && pair[0].side == pair[1].side);
        }
        assert!(own.iter().all(|label| label.from >= NAMES_FROM));
    }
}

#[test]
fn rien_ne_se_touche_meme_dans_les_pires_documents() {
    for seed in 0..600 {
        let document = any_document(seed);
        for texts in [Texts::default(), addresses(&document)] {
            let labels = placed(&document, &texts);
            assert!(!labels.skipped);
            check(&document, &labels, &format!("essai {seed}"));
        }
    }
}

#[test]
fn deux_ouvertures_donnent_les_memes_etiquettes() {
    for seed in 0..50 {
        let document = any_document(seed);
        let texts = addresses(&document);
        assert_eq!(
            placed(&document, &texts).devices,
            placed(&document, &texts).devices
        );
    }
}

/// La place du nom de chaque équipement.
fn sides(labels: &Labels) -> Vec<Option<Side>> {
    labels
        .devices
        .iter()
        .map(|own| own.first().map(|label| label.side))
        .collect()
}

#[test]
fn un_nom_se_pose_ou_aucun_cable_ne_passe() {
    let around = |places: &[(f64, f64)]| {
        let mut devices = vec![device("0", "SW-Coeur", 0.0, 0.0)];
        devices.extend(
            places
                .iter()
                .enumerate()
                .map(|(rank, (x, y))| device(format!("{}", rank + 1), "", *x, *y)),
        );
        let links = (1..devices.len())
            .map(|rank| link(format!("l{rank}"), "0", &rank.to_string()))
            .collect();
        let document = document(devices, links);
        let labels = placed(&document, &addresses(&document));
        check(&document, &labels, "autour");
        sides(&labels)[0]
    };
    let (right, left, below, above) = ((600.0, 0.0), (-600.0, 0.0), (0.0, 600.0), (0.0, -600.0));
    assert_eq!(around(&[]), Some(Side::Right));
    assert_eq!(around(&[right]), Some(Side::Left));
    // Des deux côtés : au-dessus du câble de droite.
    assert_eq!(around(&[right, left]), Some(Side::Right));
    // Câblé des quatre côtés, il garde une place dans un angle.
    assert_eq!(around(&[right, left, below, above]), Some(Side::Right));
}

#[test]
fn sans_place_libre_le_nom_cache_le_moins_de_cables() {
    // Un cœur au milieu de 48 câbles, serrés partout sauf vers le bas.
    let mut devices = vec![device("0", "SW-Coeur", 0.0, 0.0)];
    let mut links = Vec::new();
    for rank in 1..=48_u32 {
        let turn = f64::from(rank) / 48.0 * std::f64::consts::TAU;
        devices.push(device(
            rank.to_string(),
            "",
            1500.0 * turn.cos(),
            1500.0 * turn.sin(),
        ));
        links.push(link(format!("l{rank}"), "0", &rank.to_string()));
    }
    let star = document(devices.clone(), links.clone());
    let labels = placed(&star, &Texts::default());
    check(&star, &labels, "étoile");
    assert!(sides(&labels)[0].is_some(), "le nom s'écrit quand même");
    // Plus aucun câble vers le bas : c'est là qu'il va.
    let (kept, gone): (Vec<_>, Vec<_>) = (1..=48).partition(|rank| (4..=20).all(|gone| gone != *rank));
    assert_eq!(gone.len(), 17);
    let links = kept.iter().map(|rank| links[rank - 1].clone()).collect();
    let open = document(devices, links);
    assert_eq!(sides(&placed(&open, &Texts::default()))[0], Some(Side::Below));
}

#[test]
fn un_type_a_son_cote_habituel() {
    for (kind, side) in [
        ("switch", Side::Right),
        ("pare-feu", Side::Right),
        ("internet", Side::Right),
        ("point-acces", Side::Below),
        ("serveur", Side::Below),
        ("telephone-ip", Side::Below),
        ("inconnu", Side::Below),
    ] {
        let mut one = device("a", "Nom", 0.0, 0.0);
        one.kind = kind.into();
        let one = document(vec![one], Vec::new());
        assert_eq!(sides(&placed(&one, &addresses(&one))), [Some(side)], "{kind}");
    }
}

#[test]
fn des_equipements_superposes_ou_serres_gardent_des_noms_lisibles() {
    let name = "Commutateur-de-distribution du bâtiment principal ".repeat(3);
    for gap in [0.0, 1.0, 30.0, 60.0] {
        for name in ["SW-1", &name[..120]] {
            let devices = (0..12)
                .map(|rank| {
                    let place = |rank: usize| rank as f64 * gap;
                    device(rank.to_string(), name, place(rank % 4), place(rank / 4))
                })
                .collect();
            let document = document(devices, Vec::new());
            let labels = placed(&document, &addresses(&document));
            check(&document, &labels, &format!("écart de {gap}"));
            assert!(labels.devices.iter().any(|own| !own.is_empty()), "{gap}");
        }
    }
}

#[test]
fn les_textes_se_completent_en_s_approchant() {
    let mut one = device("a", "SW-1", 0.0, 0.0);
    let read = |one: &Device, address: Option<&str>| {
        let document = document(vec![one.clone()], Vec::new());
        let texts = Texts {
            addresses: vec![address.map(Arc::from)],
        };
        let mut labels = placed(&document, &texts);
        let lines = |label: &Label| label.lines.iter().map(|line| line.text().to_owned()).collect();
        labels
            .devices
            .remove(0)
            .iter()
            .map(|label| (label.from, lines(label)))
            .collect::<Vec<(f64, Vec<String>)>>()
    };
    let text = |lines: &[&str]| lines.iter().map(|line| (*line).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        read(&one, Some("10.0.99.1/24")),
        [
            (0.34, text(&["SW-1"])),
            (ADDRESSES_FROM, text(&["SW-1", "10.0.99.1"])),
            (DETAILS_FROM, text(&["SW-1", "10.0.99.1/24"])),
        ]
    );
    // Sans masque, rien ne change à 85 %.
    assert_eq!(read(&one, Some("10.0.99.1")).len(), 2);
    assert_eq!(read(&one, Some("  ")), [(0.34, text(&["SW-1"]))]);
    one.name = " ".to_owned();
    assert_eq!(read(&one, None), []);
    assert_eq!(
        read(&one, Some("10.0.99.1"))[0],
        (ADDRESSES_FROM, text(&["10.0.99.1"]))
    );
}

#[test]
fn un_nom_trop_large_de_loin_passe_sur_deux_lignes() {
    let devices = (0..3)
        .map(|rank| device(rank.to_string(), "SW-Distribution", f64::from(rank) * 320.0, 0.0))
        .collect();
    let document = document(devices, Vec::new());
    let labels = placed(&document, &addresses(&document));
    check(&document, &labels, "serrés");
    let first = |rank: usize| {
        let label = &labels.devices[rank][0];
        let lines: Vec<&str> = label.lines.iter().map(|line| line.text()).collect();
        (label.from, lines)
    };
    assert_eq!(first(0), (0.34, vec!["SW-", "Distribution"]));
    // De près, il est sur une ligne.
    let near = labels.devices[0].last().unwrap();
    assert_eq!(near.lines[0].text(), "SW-Distribution");
}

#[test]
fn sans_assez_de_temps_des_textes_manquent_et_le_plan_le_dit() {
    let devices = (0..400)
        .map(|rank| device(rank.to_string(), "SW-1", f64::from(rank % 20) * 5.0, 0.0))
        .collect();
    let document = document(devices, Vec::new());
    let cables = crate::layout(&document).cables;
    for work in [0, 1_000, 100_000] {
        let labels = place_with(&document, &cables, &addresses(&document), work);
        assert!(labels.skipped, "{work}");
        check(&document, &labels, &format!("{work} lectures"));
    }
}
