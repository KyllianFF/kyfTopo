mod signs;

use super::*;
use crate::body::Body;
use crate::tests::{Dice, any_document, device, link};
use kyf_model::{
    CableShape, Cabling, Device, DeviceSize, Interface, LabelSettings, ObjectId, PortMode, PortVlans, Speed,
    VlanId, VlanList,
};
use kyf_scene::font::Face;
use kyf_scene::label::{Line, MIN_TEXT, Side};
use kyf_scene::path::{Leg, Path};
use kyf_scene::{MAX_ZOOM, NAMES_FROM, Point, Rect, Token, View};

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
        cables: true,
        ..Texts::default()
    }
}

fn document(devices: Vec<Device>, links: Vec<kyf_model::Link>) -> Document {
    Document::new("Essai", devices, links).unwrap()
}

fn placed(document: &Document, texts: &Texts) -> Labels {
    place(document, &crate::layout(document), &[], texts)
}

/// Les textes d'une même chose, du plus lointain au plus proche : un nom, un cadre d'une pile, un bout de câble. Avec
/// l'équipement que nomme le premier.
fn series(labels: &Labels) -> Vec<(Option<usize>, Vec<Label>)> {
    let get = |number: usize| labels.board.label(number).clone();
    let mut all: Vec<(Option<usize>, Vec<Label>)> = Vec::new();
    for name in labels.names.iter().flatten() {
        all.push((Some(name.device()), name.placed().map(get).collect()));
    }
    for text in &labels.texts {
        let own: Vec<(usize, Label)> = text
            .placed
            .iter()
            .map(|(number, _)| (labels.board.owner(*number) % 3, get(*number)))
            .collect();
        let rows = own.iter().map(|(_, label)| label.row.of).max().unwrap_or(0);
        for rank in 0..rows {
            let row = |(part, label): &&(usize, Label)| *part == 0 && label.row.rank == rank;
            all.push((
                None,
                own.iter().filter(row).map(|(_, label)| label.clone()).collect(),
            ));
        }
        for end in 1..=2 {
            let of_end = own.iter().filter(|(part, _)| *part == end);
            all.push((None, of_end.map(|(_, label)| label.clone()).collect()));
        }
    }
    for (_, own) in &mut all {
        own.retain(|label| label.from < label.until);
        own.sort_by(|a, b| a.from.total_cmp(&b.from));
    }
    all.retain(|(_, own)| !own.is_empty());
    all
}

/// Contrôle les règles, deux à deux et sans l'aide de [`Board`] : rien ne se touche, ce qui se voit reste à sa place.
fn check(document: &Document, labels: &Labels, what: &str) {
    let bodies: Vec<Rect> = document
        .devices()
        .iter()
        .map(|device| Body::new(device).extent)
        .collect();
    let all = series(labels);
    let mut before = vec![false; all.len()];
    for zoom in zooms() {
        let view = View {
            zoom,
            origin: Point::default(),
        };
        let mut shown: Vec<(usize, Option<usize>, Rect)> = Vec::new();
        for (rank, (device, own)) in all.iter().enumerate() {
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
            shown.extend(own.into_iter().map(|place| (rank, *device, place)));
        }
        for (rank, (owner, device, place)) in shown.iter().enumerate() {
            for (other, _, near) in &shown[rank + 1..] {
                assert!(
                    // Un pixel de vide : chacun se cale sur un pixel entier.
                    !place.expand(0.99).intersects(near),
                    "{what} à {zoom} : {owner} et {other}"
                );
            }
            for (other, body) in bodies.iter().enumerate() {
                // Deux équipements l'un sur l'autre n'ont pas de vide entre eux : leurs noms non plus.
                let margin = match device {
                    Some(device) if bodies[*device].intersects(body) => -1e-6,
                    _ => 0.99,
                };
                assert!(
                    *device == Some(other) || !place.expand(margin).intersects(&view.rect_to_screen(body)),
                    "{what} à {zoom} : l'étiquette {owner} sur {other}"
                );
            }
        }
    }
    for (_, own) in &all {
        for pair in own.windows(2) {
            assert!(pair[0].until == pair[1].from, "{what} : un trou dans les zooms");
            let place = |label: &Label| (label.anchor, label.side, label.shift, label.row.rank, label.cover);
            assert!(place(&pair[0]) == place(&pair[1]), "{what} : un texte saute");
            // La première ligne non plus ne bouge pas, sauf à 55 % ou quand un nom coupé redevient une ligne.
            let zoom = pair[1].from;
            if pair[0].owner == Owner::Device
                && zoom != ADDRESSES_FROM
                && pair[0].lines[0] == pair[1].lines[0]
            {
                let line = |label: &Label| {
                    let view = View {
                        zoom,
                        origin: Point::default(),
                    };
                    let shown = Label {
                        until: f64::INFINITY,
                        ..label.clone()
                    };
                    let (_, written) = view.label(&shown).unwrap().lines(label).next().unwrap();
                    written.at
                };
                let (old, new) = (line(&pair[0]), line(&pair[1]));
                assert!(
                    (old.x - new.x).hypot(old.y - new.y) < 1e-6,
                    "{what} à {zoom} : {old:?} puis {new:?}"
                );
            }
        }
        assert!(own.iter().all(|label| label.from >= NAMES_FROM));
        for label in own.iter().filter(|label| label.owner == Owner::Cable) {
            let least = if label.frame.is_some() {
                ADDRESSES_FROM
            } else {
                PORTS_FROM
            };
            assert!(label.from >= least, "{what} : trop tôt");
        }
        // Un texte rétrécit toujours dans le plan, et reste lisible.
        let mut last = f64::INFINITY;
        for zoom in zooms() {
            for label in own.iter().filter(|label| label.shows(zoom)) {
                let view = View {
                    zoom,
                    origin: Point::default(),
                };
                let placed = view.label(label).unwrap();
                let sizes = placed.lines(label).map(|(_, written)| written.size);
                let least = sizes.fold(f64::INFINITY, f64::min);
                assert!(
                    least >= MIN_TEXT && least / zoom <= last + 1e-9,
                    "{what} à {zoom}"
                );
                last = least / zoom;
            }
        }
    }
}

/// Donne à chaque équipement des interfaces nommées, avec un débit et des VLAN tirés au sort.
fn with_ports(document: &Document, seed: u64) -> Document {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let devices = document.devices().iter().cloned().map(|mut device| {
        let ports = (0..4).map(|rank| Interface {
            speed: Speed::from_mbits(dice.pick(&[0, 1_000, 10_000])),
            vlans: [
                None,
                Some(access(10)),
                Some(access(30)),
                Some(trunk(99, "10,20,30")),
            ][dice.next(4)]
            .clone(),
            ..Interface::new(ObjectId::new(format!("i{rank}")), format!("G1/0/{rank}"))
        });
        device.interfaces = ports.collect();
        device
    });
    Document::new("Essai", devices.collect(), document.links().to_vec())
        .unwrap()
        .with_aggregates(document.aggregates().to_vec())
        .unwrap()
        .with_cabling(document.cabling())
}

fn access(number: u16) -> PortVlans {
    PortVlans {
        mode: PortMode::Access,
        untagged: VlanId::new(number),
        tagged: None,
        voice: None,
    }
}

fn trunk(untagged: u16, tagged: &str) -> PortVlans {
    PortVlans {
        mode: PortMode::Trunk,
        untagged: VlanId::new(untagged),
        tagged: VlanList::parse(tagged),
        voice: None,
    }
}

/// Deux équipements, et un câble par réglage entre leurs interfaces de même rang.
fn pair(place: (f64, f64), shape: CableShape, settings: &[PortVlans]) -> Document {
    let port = |rank: usize| ObjectId::new(format!("i{rank}"));
    let ends = [("a", 0.0, 0.0), ("b", place.0, place.1)].map(|(id, x, y)| {
        let mut device = device(id, "SW-1", x, y);
        let ports = settings.iter().enumerate().map(|(rank, vlans)| Interface {
            speed: Speed::from_mbits(10_000),
            vlans: Some(vlans.clone()),
            ..Interface::new(port(rank), format!("1/{}", rank + 1))
        });
        device.interfaces = ports.collect();
        device
    });
    let links = (0..settings.len()).map(|rank| {
        let mut link = link(format!("l{rank}"), "a", "b");
        link.a.interface = Some(port(rank));
        link.b.interface = Some(port(rank));
        link
    });
    document(ends.into(), links.collect()).with_cabling(Cabling { shape, combed: false })
}

/// Les cadres écrits à ce zoom, et leur texte.
fn frames(labels: &Labels, zoom: f64) -> Vec<(String, Label)> {
    let shown = labels
        .placed()
        .filter(|(_, label)| label.frame.is_some() && label.shows(zoom));
    shown
        .map(|(_, label)| (label.lines[0].text().to_owned(), label.clone()))
        .collect()
}

#[test]
fn rien_ne_se_touche_meme_dans_les_pires_documents() {
    for seed in 0..600 {
        let document = with_ports(&any_document(seed), seed);
        for texts in [Texts::default(), addresses(&document)] {
            let labels = placed(&document, &texts);
            assert!(!labels.is_partial());
            check(&document, &labels, &format!("essai {seed}"));
        }
    }
}

#[test]
fn deux_ouvertures_donnent_les_memes_etiquettes() {
    for seed in 0..50 {
        let document = with_ports(&any_document(seed), seed);
        let texts = addresses(&document);
        let read = |labels: &Labels| -> Vec<(Speaker, Label)> {
            let all = labels.placed();
            all.map(|(speaker, label)| (speaker, label.clone())).collect()
        };
        assert_eq!(read(&placed(&document, &texts)), read(&placed(&document, &texts)));
    }
}

/// La place du nom de chaque équipement.
fn sides(labels: &Labels) -> Vec<Option<Side>> {
    labels
        .names
        .iter()
        .map(|name| {
            let first = name.as_ref()?.placed().next()?;
            Some(labels.board.label(first).side)
        })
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
            assert!(!series(&labels).is_empty(), "{gap}");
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
            cables: true,
            ..Texts::default()
        };
        let labels = placed(&document, &texts);
        let lines = |label: &Label| label.lines.iter().map(|line| line.text().to_owned()).collect();
        labels
            .placed()
            .map(|(_, label)| (label.from, lines(label)))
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
        let label = &series(&labels)[rank].1[0];
        let lines: Vec<String> = label.lines.iter().map(|line| line.text().to_owned()).collect();
        (label.from, lines)
    };
    assert_eq!(
        first(0),
        (0.34, vec!["SW-".to_owned(), "Distribution".to_owned()])
    );
    // De près, il est sur une ligne.
    let all = series(&labels);
    let near = all[0].1.last().unwrap();
    assert_eq!(near.lines[0].text(), "SW-Distribution");
}

/// Le même document, avec des noms longs : les uns ne diffèrent que par leur fin, d'autres dépassent toute largeur.
fn with_long_names(document: &Document, seed: u64) -> Document {
    let name = |rank: usize| match (rank as u64 + seed) % 4 {
        0 => format!("SW-{rank}"),
        1 => format!("SRV-Batiment-Nord-{rank}"),
        2 => format!("Commutateur du bâtiment A, étage {rank}"),
        _ => format!(
            "Baie {} n° {rank}",
            "de la salle des machines du sous-sol ".repeat(2)
        ),
    };
    let devices = document.devices().iter().cloned().enumerate();
    let devices = devices.map(|(rank, device)| Device {
        name: name(rank),
        ..device
    });
    Document::new("Essai", devices.collect(), document.links().to_vec())
        .unwrap()
        .with_aggregates(document.aggregates().to_vec())
        .unwrap()
        .with_cabling(document.cabling())
}

/// Des équipements serrés sur une grille, un câble de chacun au suivant, et un voisin de temps en temps retiré.
fn crowd(seed: u64) -> Document {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let step = [110.0, 140.0, 180.0][dice.next(3)];
    let mut devices = Vec::new();
    for rank in 0..24_usize {
        if dice.next(6) > 0 {
            let place = |rank: usize| rank as f64 * step;
            let mut one = device(rank.to_string(), "", place(rank % 6), 0.8 * place(rank / 6));
            one.kind = dice.pick(&["switch", "serveur", "poste"]).into();
            devices.push(one);
        }
    }
    let links = (1..devices.len()).filter(|_| dice.next(3) > 0);
    let id = |rank: usize| devices[rank].id.as_str().to_owned();
    let links = links.map(|rank| link(format!("l{rank}"), &id(rank - 1), &id(rank)));
    let links = links.collect();
    with_long_names(&document(devices, links), seed)
}

/// Le nom qu'écrit cette étiquette, et s'il en manque.
fn name_of(label: &Label) -> (String, bool) {
    let lines = label.lines.iter().filter(|line| line.face() == Face::Strong);
    let text: Vec<&str> = lines.map(|line| line.text()).collect();
    (text.concat(), text.iter().any(|text| text.contains('…')))
}

fn has_address(label: &Label) -> bool {
    label.lines.iter().any(|line| line.face() == Face::Mono)
}

/// Un nom coupé garde ses deux bouts et son texte entier ; en s'approchant, il ne fait que se compléter, et son adresse reste.
#[test]
fn un_nom_long_ne_fait_que_se_completer() {
    let (mut cuts, mut twos, mut lone) = (0, 0, 0);
    for seed in 0..400 {
        let document = if seed % 2 == 0 {
            crowd(seed)
        } else {
            with_long_names(&any_document(seed), seed)
        };
        let labels = placed(&document, &addresses(&document));
        assert!(!labels.is_partial());
        check(&document, &labels, &format!("noms longs, essai {seed}"));
        for (device, own) in series(&labels) {
            let Some(device) = device else { continue };
            let whole = &document.devices()[device].name;
            // Deux lignes n'ont plus l'espace où elles se coupent.
            let packed = |text: &str| text.replace(' ', "");
            for label in &own {
                let (text, is_cut) = name_of(label);
                assert_eq!(label.full.as_deref(), is_cut.then_some(whole.as_str()), "{text}");
                if let Some((head, tail)) = text.split_once('…') {
                    let [head, tail, whole] = [head, tail, whole].map(packed);
                    assert!(whole.starts_with(&head) && whole.ends_with(&tail), "{text}");
                    assert!(head.chars().count() >= 3 && tail.chars().count() >= 3, "{text}");
                    cuts += 1;
                } else {
                    assert_eq!(packed(&text), packed(whole));
                }
                twos += usize::from(
                    label
                        .lines
                        .iter()
                        .filter(|line| line.face() == Face::Strong)
                        .count()
                        == 2,
                );
                lone += usize::from(!has_address(label));
            }
            for pair in own.windows(2) {
                let [(old, was_cut), (new, is_cut)] = [&pair[0], &pair[1]].map(name_of);
                let count = |text: &str| text.chars().filter(|one| *one != ' ').count();
                assert!(was_cut || !is_cut, "essai {seed} : {old} puis {new}");
                assert!(count(&old) <= count(&new), "essai {seed} : {old} puis {new}");
                assert!(
                    !has_address(&pair[0]) || has_address(&pair[1]),
                    "essai {seed} : {new}"
                );
            }
        }
    }
    println!("{cuts} noms coupés, {twos} sur deux lignes, {lone} sans adresse");
    assert!(cuts > 300 && twos > 300 && lone > 300, "{cuts}, {twos}, {lone}");
}

/// Ce qui raccourcit un nom est un équipement, un câble ou un autre nom : jamais une adresse.
#[test]
fn un_nom_ne_se_coupe_pas_pour_une_adresse() {
    let mut count = 0;
    for seed in 0..300 {
        let document = crowd(seed);
        let layout = crate::layout(&document);
        // De longues adresses : elles gêneraient plus que les noms.
        let address = |rank: usize| Some(format!("2001:db8:85a3:0:0:8a2e:370:{rank}/64").into());
        let texts = Texts {
            addresses: (0..document.devices().len()).map(address).collect(),
            cables: true,
            ..Texts::default()
        };
        let labels = place(&document, &layout, &[], &texts);
        let bodies: Vec<Rect> = document
            .devices()
            .iter()
            .map(|one| Body::new(one).extent)
            .collect();
        let all: Vec<(usize, Vec<Label>)> = series(&labels)
            .into_iter()
            .filter_map(|(device, own)| Some((device?, own)))
            .collect();
        for zoom in STEPS.into_iter().filter(|zoom| *zoom >= ADDRESSES_FROM) {
            // Les noms seuls, sans ce qui vient dessous.
            let alone = |label: &Label| Label {
                lines: label
                    .lines
                    .iter()
                    .filter(|line| line.face() == Face::Strong)
                    .cloned()
                    .collect(),
                waiting: Some(Line::new(
                    "1",
                    Face::Mono,
                    kyf_scene::label::TEXT_SIZE,
                    Token::Second,
                )),
                ..label.clone()
            };
            let shown: Vec<(usize, Label)> = all
                .iter()
                .filter_map(|(device, own)| {
                    Some((*device, alone(own.iter().find(|label| label.shows(zoom))?)))
                })
                .collect();
            for (device, label) in &shown {
                if label.lines.len() == 1 && label.full.is_none() {
                    continue;
                }
                let name = &document.devices()[*device].name;
                let whole = Line::shortened(
                    name,
                    Face::Strong,
                    kyf_scene::label::NAME_SIZE,
                    Token::Text,
                    f64::INFINITY,
                );
                if *whole.text() == *label.lines[0].text() {
                    continue;
                }
                let whole = Label {
                    lines: Arc::from([whole]),
                    ..label.clone()
                };
                let zone = whole.zone(zoom).expand(6.5 / zoom);
                let is_near =
                    |(other, near): &(usize, Label)| other != device && near.zone(zoom).intersects(&zone);
                let on_body = |(other, body): (usize, &Rect)| other != *device && body.intersects(&zone);
                // Un pont dépasse de son câble.
                let wide = zone.expand(8.0);
                let on_cable = layout
                    .cables
                    .iter()
                    .flat_map(|cable| cable.trace.windows(2))
                    .any(|ends| {
                        (0..=200).any(|step| {
                            let share = f64::from(step) / 200.0;
                            let at = |a: f64, b: f64| a + (b - a) * share;
                            wide.contains(Point::new(at(ends[0].x, ends[1].x), at(ends[0].y, ends[1].y)))
                        })
                    });
                assert!(
                    shown.iter().any(is_near) || bodies.iter().enumerate().any(on_body) || on_cable,
                    "essai {seed} à {zoom} : « {} » tiendrait en entier",
                    label.lines[0].text()
                );
                count += 1;
            }
        }
    }
    println!("{count} noms raccourcis");
    assert!(count > 500, "{count}");
}

/// Trois noms côte à côte qui ne tiennent pas en entier : chacun a le sien, plutôt que deux entiers et un vide.
#[test]
fn un_nom_long_cede_pour_que_son_voisin_ait_le_sien() {
    let names = ["Commutateur-Nord-1", "Commutateur-Nord-2", "Commutateur-Nord-3"];
    let devices = names.into_iter().enumerate();
    let devices = devices.map(|(rank, name)| device(rank.to_string(), name, rank as f64 * 170.0, 0.0));
    let row = document(devices.collect(), Vec::new());
    let labels = placed(&row, &addresses(&row));
    check(&row, &labels, "rangée");
    for zoom in [ADDRESSES_FROM, 0.7, DETAILS_FROM] {
        let shown = labels.placed().filter(|(_, label)| label.shows(zoom)).count();
        assert_eq!(shown, 3, "à {zoom}");
    }
}

/// De loin, un nom ne reste pas plus court que sa place ne le demande.
#[test]
fn de_loin_un_nom_reprend_la_place_qui_reste() {
    let names = ["Commutateur-Nord-1", "Commutateur-Nord-2", "Commutateur-Nord-3"];
    let devices = names.into_iter().enumerate().map(|(rank, name)| Device {
        kind: "serveur".into(),
        ..device(rank.to_string(), name, rank as f64 * 260.0, 0.0)
    });
    let row = document(devices.collect(), Vec::new());
    let labels = placed(&row, &addresses(&row));
    check(&row, &labels, "rangée");
    let shown = labels.placed().filter(|(_, label)| label.shows(NAMES_FROM));
    let read: Vec<(String, bool)> = shown.map(|(_, label)| name_of(label)).collect();
    assert_eq!(read, names.map(|name| (name.to_owned(), false)));
}

/// De loin, un nom déjà court ne se coupe pas pour son voisin, qui attend : rien ne change pour les réseaux aux noms courts.
#[test]
fn un_nom_court_ne_cede_pas() {
    let pair = ["SRV-Paris", "Serveur1"].into_iter().enumerate();
    let pair = pair.map(|(rank, name)| Device {
        kind: "serveur".into(),
        ..device(rank.to_string(), name, rank as f64 * 160.0, 0.0)
    });
    let pair = document(pair.collect(), Vec::new());
    let labels = placed(&pair, &addresses(&pair));
    check(&pair, &labels, "noms courts");
    let read = |zoom: f64| -> Vec<(String, usize)> {
        let shown = labels.placed().filter(|(_, label)| label.shows(zoom));
        shown
            .map(|(_, label)| (name_of(label).0, label.lines.len()))
            .collect()
    };
    let [first, second] = [("SRV-Paris".to_owned(), 1), ("Serveur1".to_owned(), 1)];
    assert_eq!(read(NAMES_FROM), std::slice::from_ref(&first));
    assert_eq!(read(0.47), [first, second]);
}

/// Le nom d'un équipement entouré s'écrit aussi bien quand son voisin a une adresse : elle attend, s'il le faut.
#[test]
fn une_adresse_laisse_sa_place_au_nom_du_voisin() {
    let mut given = 0;
    for rank in 0..1_000 {
        let [beside, above, below] = [rank % 10, rank / 10 % 10, rank / 100].map(f64::from);
        let places = [
            ("Serveur des archives du fond", 0.0, 0.0),
            ("A", -80.0 - beside * 10.0, -above * 6.0),
            ("", 80.0, 0.0),
            ("", 0.0, -70.0),
            ("", 0.0, 60.0 + below * 6.0),
        ];
        let devices = places.iter().enumerate().map(|(rank, (name, x, y))| Device {
            kind: "serveur".into(),
            ..device(rank.to_string(), name, *x, *y)
        });
        let document = document(devices.collect(), Vec::new());
        let read = |with_neighbor: bool| {
            let mut texts = addresses(&document);
            texts.addresses[2..].fill(None);
            texts.addresses[1] = texts.addresses[1].take().filter(|_| with_neighbor);
            let labels = placed(&document, &texts);
            let shown = |device: usize| {
                let mut all = labels.placed();
                let label = all.find(|(one, label)| *one == Speaker::Device(device) && label.shows(0.85));
                label.map(|(_, label)| (name_of(label), has_address(label)))
            };
            (shown(0).map(|(name, _)| name), shown(1))
        };
        let ((alone, _), (name, neighbor)) = (read(false), read(true));
        let letters = |name: &Option<(String, bool)>| name.as_ref().map_or(0, |(text, _)| text.len());
        assert!(
            letters(&name) >= letters(&alone),
            "{rank} : {alone:?} puis {name:?}"
        );
        given += usize::from(name.is_some() && neighbor.is_some_and(|(_, is_addressed)| !is_addressed));
    }
    println!("{given} adresses attendent");
    assert!(given > 5, "{given}");
}

/// Un nom qui attend se révèle en entier de l'autre côté, plutôt que coupé du sien.
#[test]
fn un_nom_se_revele_en_entier_ailleurs_plutot_que_coupe() {
    let mut seen = 0;
    for height in 10..30 {
        let places = [
            ("Commutateur_des_archives_du_fond", 0.0, 0.0),
            ("", 520.0, 0.0),
            ("", -900.0, -f64::from(height)),
            ("", 900.0, -f64::from(height)),
        ];
        let devices = places.iter().enumerate().map(|(rank, (name, x, y))| Device {
            kind: "switch".into(),
            ..device(rank.to_string(), name, *x, *y)
        });
        let across = Cabling {
            shape: CableShape::Straight,
            ..Cabling::default()
        };
        let document = document(devices.collect(), vec![link("a", "2", "3")]).with_cabling(across);
        let mut labels = placed(&document, &Texts::default());
        if labels.placed().any(|(_, label)| label.shows(0.34)) {
            continue;
        }
        let wanted = Wanted {
            devices: vec![0],
            ..Wanted::default()
        };
        let found = labels.reveal(&wanted, 0.34);
        assert_eq!(found[0].0.side, Side::Left, "{height}");
        assert_eq!(name_of(&found[0].0), (places[0].0.to_owned(), false), "{height}");
        seen += 1;
    }
    println!("{seen} noms révélés de l'autre côté");
    assert!(seen > 2, "{seen}");
}

/// Un nom coupé et choisi se révèle en entier s'il a la place ; sinon sa bulle le dit.
#[test]
fn un_nom_coupe_se_complete_au_survol() {
    let (mut whole, mut kept) = (0, 0);
    for seed in 0..60 {
        let document = crowd(seed);
        let mut labels = placed(&document, &addresses(&document));
        for zoom in [0.4, 0.6, 1.0] {
            for device in 0..document.devices().len() {
                let shown = labels.placed().find(|(speaker, label)| {
                    *speaker == Speaker::Device(device) && label.shows(zoom) && label.full.is_some()
                });
                let Some(shown) = shown.map(|(_, label)| label.clone()) else {
                    continue;
                };
                let wanted = Wanted {
                    devices: vec![device],
                    ..Wanted::default()
                };
                let found = labels.reveal(&wanted, zoom);
                let Some((label, _)) = found.first() else {
                    kept += 1;
                    continue;
                };
                let count = |label: &Label| name_of(label).0.chars().filter(|one| *one != ' ').count();
                assert!(count(label) >= count(&shown), "{label:?} après {shown:?}");
                assert!(has_address(label) || !has_address(&shown));
                assert!((label.side, label.shift) == (shown.side, shown.shift));
                whole += usize::from(label.full.is_none());
            }
        }
    }
    println!("{whole} noms révélés en entier, {kept} gardés coupés");
    assert!(whole > 20 && kept > 20, "{whole}, {kept}");
}

#[test]
fn sans_assez_de_temps_des_textes_manquent_et_le_plan_le_dit() {
    let devices = (0..400)
        .map(|rank| device(rank.to_string(), "SW-1", f64::from(rank % 20) * 5.0, 0.0))
        .collect();
    let document = document(devices, Vec::new());
    let layout = crate::layout(&document);
    for work in [0, 1_000, 100_000] {
        let labels = place_with(&document, &layout, &[], &addresses(&document), work);
        assert!(labels.is_partial(), "{work}");
        check(&document, &labels, &format!("{work} lectures"));
    }
}

#[test]
fn un_vlan_est_au_milieu_de_son_cable_et_garde_sa_place_de_loin() {
    let across = [
        ((400.0, 0.0), CableShape::Straight),
        ((0.0, 400.0), CableShape::Straight),
        ((400.0, 300.0), CableShape::Straight),
        ((400.0, 300.0), CableShape::Curved),
    ];
    for (place, shape) in across {
        let document = pair(place, shape, &[access(10)]);
        let layout = crate::layout(&document);
        let labels = placed(&document, &addresses(&document));
        check(&document, &labels, &format!("{place:?}"));
        let axis = &layout.cables[0].trace;
        // Le milieu du câble, en le suivant.
        let length = |ends: &[Point]| (ends[1].x - ends[0].x).hypot(ends[1].y - ends[0].y);
        let mut left = axis.windows(2).map(length).sum::<f64>() / 2.0;
        let middle = axis.windows(2).find_map(|ends| {
            let share = left / length(ends);
            left -= length(ends);
            let at = |a: f64, b: f64| a + (b - a) * share;
            (share <= 1.0).then(|| Point::new(at(ends[0].x, ends[1].x), at(ends[0].y, ends[1].y)))
        });
        let middle = middle.unwrap();
        let read = |zoom: f64| frames(&labels, zoom).remove(0);
        assert_eq!(read(0.6).0, "U 10");
        assert_eq!(read(1.0).0, "Access · U 10");
        for zoom in [0.6, 1.0, 3.0] {
            let at = read(zoom).1.anchor;
            let away = (at.x - middle.x).hypot(at.y - middle.y);
            assert!(away < 1.0, "{place:?} {shape:?} : {at:?} au lieu de {middle:?}");
        }
        assert!(frames(&labels, 0.5).is_empty());
    }
}

#[test]
fn un_vlan_se_pose_sur_un_segment_droit_plutot_que_sur_un_coin() {
    let document = pair((500.0, 400.0), CableShape::Angled, &[access(10)]);
    let labels = placed(&document, &addresses(&document));
    let (_, label) = frames(&labels, 1.0).remove(0);
    let zone = label.zone(label.from);
    let axis = &crate::layout(&document).cables[0].trace;
    assert!(axis.len() > 2, "ce câble tourne");
    for corner in &axis[1..axis.len() - 1] {
        assert!(!zone.contains(*corner), "{corner:?} sous {zone:?}");
    }
}

#[test]
fn un_cable_trop_court_attend_le_survol() {
    for gap in [56.0, 60.0, 80.0] {
        let document = pair((gap, 0.0), CableShape::Straight, &[access(10)]);
        let mut labels = placed(&document, &addresses(&document));
        check(&document, &labels, "court");
        assert!(frames(&labels, 0.6).is_empty(), "{gap}");
        // Survolé, rien ne se pose sur un équipement pour autant.
        let wanted = Wanted {
            cables: vec![0],
            ..Wanted::default()
        };
        for (label, _) in labels.reveal(&wanted, 1.0) {
            for device in document.devices() {
                assert!(!label.area(1.0).intersects(&Body::new(device).extent), "{gap}");
            }
        }
    }
}

/// Les câbles parallèles, debout et couchés : leur pile est au milieu d'eux, les coupe tous, et ne cache pas d'ellipse.
#[test]
fn une_pile_coupe_tous_les_traits_de_ses_cables() {
    let several = [
        access(10),
        access(10),
        trunk(99, "10,20"),
        access(30),
        access(30),
        access(10),
        trunk(99, "10,20"),
        access(30),
    ];
    for place in [(0.0, 600.0), (700.0, 0.0)] {
        for settings in [&several[..2], &several[..4], &several[..]] {
            let document = pair(place, CableShape::Angled, settings);
            let layout = crate::layout(&document);
            let labels = placed(&document, &addresses(&document));
            check(&document, &labels, &format!("{} câbles", settings.len()));
            let shown = frames(&labels, 1.0);
            let kinds = if settings.len() == 2 { 1 } else { 3 };
            assert_eq!(shown.len(), kinds, "{place:?} : {shown:?}");
            let stack = shown
                .iter()
                .map(|(_, label)| label.area(1.0))
                .reduce(|all, one| all.union(&one))
                .unwrap();
            for cable in &layout.cables {
                let crossed = cable.trace.windows(2).any(|ends| {
                    let line = Rect::from_points(ends[0], ends[1]);
                    line.intersects(&stack)
                });
                assert!(crossed, "un trait passe à côté de sa pile");
            }
            // Sur chaque cadre se lit de quels ports il parle.
            assert!(
                kinds == 1 || shown.iter().all(|(text, _)| text.contains(" : ")),
                "{shown:?}"
            );
        }
    }
}

#[test]
fn les_ports_sont_au_bout_de_leur_cable_et_a_cote_de_lui() {
    let labels_of = |place: (f64, f64), count: usize| {
        let document = pair(place, CableShape::Straight, &vec![access(10); count]);
        let labels = placed(&document, &addresses(&document));
        check(&document, &labels, "ports");
        let layout = crate::layout(&document);
        let ports: Vec<Label> = labels
            .placed()
            .filter(|(_, label)| label.owner == Owner::Cable && label.frame.is_none())
            .map(|(_, label)| label.clone())
            .collect();
        (layout, ports)
    };
    for place in [(500.0, 0.0), (0.0, 500.0), (400.0, 300.0)] {
        for count in [1, 3] {
            let (layout, ports) = labels_of(place, count);
            assert_eq!(ports.len(), 2, "{place:?}, {count} câbles");
            let away = |label: &Label, x: f64, y: f64| (label.anchor.x - x).hypot(label.anchor.y - y);
            assert!(away(&ports[0], 0.0, 0.0) < away(&ports[0], place.0, place.1));
            assert!(away(&ports[1], 0.0, 0.0) > away(&ports[1], place.0, place.1));
            for label in &ports {
                let text = if count == 1 { "1/1 · 10G" } else { "1/1–3" };
                assert_eq!((label.from, label.lines[0].text()), (PORTS_FROM, text));
                let back = label.area(PORTS_FROM);
                for ends in layout.cables.iter().flat_map(|cable| cable.trace.windows(2)) {
                    for step in 0..=100 {
                        let share = f64::from(step) / 100.0;
                        let at = |a: f64, b: f64| a + (b - a) * share;
                        let on = Point::new(at(ends[0].x, ends[1].x), at(ends[0].y, ends[1].y));
                        assert!(!back.contains(on), "{place:?} : un port sur son câble");
                    }
                }
            }
        }
    }
}

/// Le trait tel qu'il se dessine, dans l'unité du plan : les courbes en trente-deux morceaux par étape, les coins à angle droit.
fn drawn_points(path: &Path) -> Vec<Point> {
    let mut points = vec![path.start()];
    for leg in path.legs() {
        match *leg {
            Leg::Line(end) => points.push(end),
            Leg::Corner { corner, .. } => points.push(corner),
            Leg::Bridge { .. } => {}
            Leg::Curve { from, to, end } => {
                let start = points[points.len() - 1];
                points.extend((1..=32).map(|step| {
                    let t = f64::from(step) / 32.0;
                    let u = 1.0 - t;
                    let blend = |axis: fn(Point) -> f64| {
                        u * u * u * axis(start)
                            + 3.0 * u * u * t * axis(from)
                            + 3.0 * u * t * t * axis(to)
                            + t * t * t * axis(end)
                    };
                    Point::new(blend(|point| point.x), blend(|point| point.y))
                }));
            }
        }
    }
    points
}

/// Chaque câble montre ses ports ; ou un sur deux seulement.
fn own_ports(document: &Document, all: bool) -> Document {
    let links = document
        .links()
        .iter()
        .cloned()
        .enumerate()
        .map(|(rank, mut link)| {
            link.shows_ports = (all || rank % 2 == 0).then_some(true);
            link
        });
    Document::new("Essai", document.devices().to_vec(), links.collect())
        .unwrap()
        .with_labels(document.labels())
}

#[test]
fn un_port_est_nettement_plus_pres_de_son_cable_que_des_autres() {
    let mut count = 0;
    let mut alone = 0;
    for seed in 0..400 {
        let mut document = with_ports(&any_document(seed), seed);
        if seed % 2 == 1 {
            // Des câbles parallèles qui montrent chacun leurs ports.
            let settings: Vec<PortVlans> = (0..2 + seed as usize % 5).map(|_| access(10)).collect();
            let far = [(700.0, 0.0), (0.0, 600.0), (500.0, 350.0)][seed as usize % 3];
            document = own_ports(&pair(far, CableShape::Straight, &settings), seed % 4 == 1);
        }
        let document = document.with_cabling(Cabling {
            shape: CableShape::Straight,
            combed: false,
        });
        let layout = crate::layout(&document);
        let labels = place(&document, &layout, &[], &addresses(&document));
        for (speaker, label) in labels.placed() {
            if label.owner != Owner::Cable || label.frame.is_some() {
                continue;
            }
            // Seulement les câbles dont il parle : ses voisins de groupe sont d'autres câbles.
            let speaks = |cable: &crate::cables::Cable| match speaker {
                Speaker::Cable(rank) => cable.bundle == rank,
                Speaker::Cables(set) => labels.sets[set].contains(&cable.link),
                Speaker::Device(_) => false,
            };
            let own: Vec<usize> = (0..layout.cables.len())
                .filter(|rank| speaks(&layout.cables[*rank]))
                .collect();
            alone += usize::from(seed % 2 == 1 && own.len() == 1);
            let back = label.area(label.from);
            // Le vide jusqu'au câble : il n'a qu'un creux le long d'un trait droit, qu'on cherche en resserrant.
            let away = |rank: usize| {
                let cable = &layout.cables[rank];
                let mut least = f64::INFINITY;
                let drawn: Vec<_> = cable.paths.iter().map(drawn_points).collect();
                for ends in drawn.iter().flat_map(|path| path.windows(2)) {
                    let around = Rect::from_points(ends[0], ends[1]).expand(60.0);
                    if !around.intersects(&back) {
                        continue;
                    }
                    let (x, y) = (ends[1].x - ends[0].x, ends[1].y - ends[0].y);
                    let gap = |share: f64| {
                        let on = Point::new(ends[0].x + x * share, ends[0].y + y * share);
                        let aside = (back.min.x - on.x).max(on.x - back.max.x).max(0.0);
                        aside.hypot((back.min.y - on.y).max(on.y - back.max.y).max(0.0))
                    };
                    let (mut low, mut high) = (0.0, 1.0);
                    for _ in 0..40 {
                        let third = (high - low) / 3.0;
                        if gap(low + third) <= gap(high - third) {
                            high -= third;
                        } else {
                            low += third;
                        }
                    }
                    least = least.min(gap(low) - cable.stroke.width / 2.0);
                }
                least
            };
            let nearest =
                |ranks: &mut dyn Iterator<Item = usize>| ranks.map(away).fold(f64::INFINITY, f64::min);
            let mine = nearest(&mut own.iter().copied());
            let others = nearest(&mut (0..layout.cables.len()).filter(|rank| !own.contains(rank)));
            // Au-delà de trente pixels, plus personne ne les confond.
            let enough = (mine * 1.4).min(30.0 / label.from);
            assert!(others >= enough, "{seed} : {mine} du sien, {others} d'un autre");
            count += 1;
        }
    }
    println!("{count} ports, dont {alone} de câbles parallèles");
    assert!(
        count > 200 && alone > 100,
        "{count} ports, dont {alone} de câbles parallèles"
    );
}

#[test]
fn un_reseau_en_etoile_garde_des_etiquettes_lisibles() {
    let mut core = device("0", "SW-Coeur", 0.0, 0.0);
    core.size = DeviceSize::Large;
    let port = |rank: u32| Interface {
        speed: Speed::from_mbits(1_000),
        vlans: Some(access(10)),
        ..Interface::new(ObjectId::new(format!("i{rank}")), format!("1/{rank}"))
    };
    core.interfaces = (1..=48).map(port).collect();
    let mut devices = vec![core];
    let mut links = Vec::new();
    for rank in 1..=48_u32 {
        let turn = f64::from(rank) / 48.0 * std::f64::consts::TAU;
        let mut one = device(
            rank.to_string(),
            "Poste",
            1500.0 * turn.cos(),
            1500.0 * turn.sin(),
        );
        one.size = DeviceSize::Small;
        one.interfaces = vec![port(1)];
        devices.push(one);
        let mut cable = link(format!("l{rank}"), "0", &rank.to_string());
        cable.a.interface = Some(ObjectId::new(format!("i{rank}")));
        cable.b.interface = Some(ObjectId::new("i1"));
        links.push(cable);
    }
    let star = document(devices, links);
    let labels = placed(&star, &addresses(&star));
    check(&star, &labels, "étoile");
    assert_eq!(frames(&labels, 1.0).len(), 48);
}

#[test]
fn un_survol_montre_ce_qui_manque_sans_rien_toucher() {
    for seed in 0..150 {
        let document = with_ports(&any_document(seed), seed);
        let mut labels = placed(&document, &addresses(&document));
        for zoom in [0.34, 0.6, 1.0, 2.0] {
            let wanted = Wanted {
                devices: (0..document.devices().len()).collect(),
                cables: (0..document.links().len()).collect(),
                ..Wanted::default()
            };
            let found = labels.reveal(&wanted, zoom);
            assert!(found.len() <= MAX_REVEALED);
            for (rank, (label, speaker)) in found.iter().enumerate() {
                let back = label.area(zoom);
                assert!(label.shows(zoom), "essai {seed}");
                assert!(zoom >= PORTS_FROM || label.owner == Owner::Device || label.frame.is_some());
                assert!(zoom >= ADDRESSES_FROM || label.owner == Owner::Device);
                for (other, _) in &found[rank + 1..] {
                    assert!(!back.intersects(&other.area(zoom)), "essai {seed} à {zoom}");
                }
                for (other, device) in document.devices().iter().enumerate() {
                    let own = *speaker == Speaker::Device(other);
                    let body = Body::new(device).extent;
                    let above = matches!(speaker, Speaker::Device(rank)
                        if Body::new(&document.devices()[*rank]).extent.intersects(&body));
                    assert!(own || above || !back.intersects(&body), "essai {seed} à {zoom}");
                }
                // Le nom d'un équipement déjà écrit n'est jamais couvert ; il peut seulement se compléter.
                for (other, written) in labels.placed().filter(|(_, label)| label.shows(zoom)) {
                    let covered = written.area(zoom).intersects(&back);
                    assert!(
                        written.owner != Owner::Device || other == *speaker || !covered,
                        "essai {seed} à {zoom} : {speaker:?} couvre {other:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_trente_quatre_pour_cent_le_survol_montre_les_noms() {
    // Trop serrés pour que tous s'écrivent de loin.
    let devices = (0..9)
        .map(|rank| device(rank.to_string(), "SW-Distribution", f64::from(rank) * 120.0, 0.0))
        .collect();
    let document = document(devices, Vec::new());
    let mut labels = placed(&document, &addresses(&document));
    let written: Vec<Speaker> = labels
        .placed()
        .filter(|(_, label)| label.shows(NAMES_FROM))
        .map(|(speaker, _)| speaker)
        .collect();
    let hidden = (0..9)
        .find(|rank| !written.contains(&Speaker::Device(*rank)))
        .unwrap();
    let wanted = Wanted {
        chosen: Some(hidden),
        ..Wanted::default()
    };
    let found = labels.reveal(&wanted, NAMES_FROM);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, Speaker::Device(hidden));
    assert!(
        labels.reveal(&wanted, NAMES_FROM - 0.01).is_empty(),
        "de plus loin, aucun texte"
    );
    // Il garde le côté où il est déjà.
    let held = Some((Side::Above, 0.0));
    let found = labels.reveal(&Wanted { held, ..wanted }, 0.36);
    assert_eq!(found[0].0.side, Side::Above);
}

#[test]
fn trop_de_lignes_au_bout_d_un_faisceau_sont_comptees() {
    // Chaque câble a son propre débit : aucun résumé possible, une ligne par câble.
    let mut document = pair((900.0, 0.0), CableShape::Straight, &vec![access(10); 12]);
    let devices = document.devices().iter().cloned().map(|mut device| {
        for (rank, port) in device.interfaces.iter_mut().enumerate() {
            port.name = format!("Port-{}", "x".repeat(rank + 1));
        }
        device
    });
    document = Document::new("Essai", devices.collect(), document.links().to_vec())
        .unwrap()
        .with_labels(LabelSettings::default());
    let labels = placed(&document, &addresses(&document));
    check(&document, &labels, "douze");
    let ports = |label: &&Label| label.owner == Owner::Cable && label.frame.is_none();
    let ports: Vec<&Label> = labels.placed().map(|(_, label)| label).filter(ports).collect();
    assert_eq!(ports.len(), 2);
    for port in ports {
        assert!(port.lines.len() <= 8);
        let last = port.lines.last().unwrap().text();
        assert!(
            port.lines.len() < 8 || last.starts_with("et ") && port.full.is_some(),
            "{last}"
        );
    }
}

#[test]
fn une_liste_de_quarante_vlan_est_coupee_et_garde_son_texte_entier() {
    let many: Vec<String> = (10..50).map(|vlan| (2 * vlan).to_string()).collect();
    let document = pair((400.0, 0.0), CableShape::Straight, &[trunk(99, &many.join(","))]);
    let labels = placed(&document, &addresses(&document));
    let (text, label) = frames(&labels, 1.0).remove(0);
    assert!(text.ends_with('…'), "{text}");
    let full = label.full.unwrap();
    assert!(many.iter().all(|vlan| full.contains(vlan)), "{full}");
}

/// Une courbe tirée par des points éloignés s'écarte de ses cordes. C'est la vraie qui compte : le cadre d'un VLAN est dessus,
/// et aucun autre texte ne la touche.
#[test]
fn les_etiquettes_suivent_la_vraie_courbe() {
    let (mut frames, mut others, mut hidden) = (0, 0, 0);
    for seed in 0..1_600 {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(seed + 1) | 1);
        // Un grand plan, puis un petit, où les courbes tournent court.
        let scale = [5.0, 1.0][seed as usize % 2];
        let mut far = |most: usize| (dice.next(2 * most) as f64 - most as f64) * scale;
        let devices = ["a", "b", "c", "d"].map(|id| {
            let mut device = device(id, "SW-1", far(600), far(400));
            device.interfaces = vec![Interface {
                speed: Speed::from_mbits(1_000),
                vlans: Some(access(10)),
                ..Interface::new(ObjectId::new("i"), "1/1")
            }];
            device
        });
        let links = [("a", "b"), ("c", "d"), ("a", "c")].map(|(a, b)| {
            let mut link = link(format!("{a}{b}"), a, b);
            link.a.interface = Some(ObjectId::new("i"));
            link.b.interface = Some(ObjectId::new("i"));
            link.waypoints = (0..seed / 2 % 6)
                .map(|_| kyf_model::Position {
                    x: far(600),
                    y: far(400),
                })
                .collect();
            link
        });
        let document = document(devices.into(), links.into()).with_cabling(Cabling {
            shape: CableShape::Curved,
            combed: false,
        });
        let layout = crate::layout(&document);
        let labels = place(&document, &layout, &[], &addresses(&document));
        // La vraie courbe, en points serrés, dans l'unité du plan.
        let drawn: Vec<(usize, Vec<Point>)> = layout
            .cables
            .iter()
            .flat_map(|cable| cable.paths.iter().map(move |path| (cable.link, path)))
            .map(|(link, path)| (link, drawn_points(path)))
            .collect();
        for (speaker, label) in labels.placed() {
            let what = format!("{seed} : {speaker:?} à {}", label.from);
            if label.frame.is_some() {
                let Speaker::Cable(own) = speaker else { continue };
                let view = View {
                    zoom: MAX_ZOOM,
                    origin: Point::default(),
                };
                let paths = layout.cables.iter().filter(|cable| cable.link == own);
                let paths = paths.flat_map(|cable| cable.paths.iter().map(|path| (path, cable.stroke.width)));
                let away = paths
                    .map(|(path, width)| path.distance(&view.pen(width), view.to_screen(label.anchor)))
                    .fold(f64::INFINITY, f64::min)
                    / MAX_ZOOM;
                assert!(away < 0.5, "{what} : le cadre à {away} de son câble");
                frames += 1;
            } else {
                // Sans le bord du fond, et de plus près aussi : le texte se rapproche de son ancre.
                let hit = zooms().into_iter().filter(|zoom| label.shows(*zoom)).any(|zoom| {
                    // Les traits de ces câbles sont tous de la même épaisseur.
                    let half = layout.cables[0].stroke.width / 2.0;
                    let inside = label.area(zoom).expand(half - 1.6 / zoom);
                    drawn
                        .iter()
                        .flat_map(|(_, points)| points)
                        .any(|point| inside.contains(*point))
                });
                // Un nom sans aucune place libre cache un câble ; un port, jamais.
                assert!(!hit || label.owner == Owner::Device, "{what} : traversé");
                hidden += usize::from(hit);
                others += 1;
            }
        }
    }
    println!("{frames} cadres, {others} autres textes, dont {hidden} sur un câble");
    assert!(
        frames > 300 && others > 1_000,
        "{frames} cadres, {others} autres textes"
    );
}

/// Ports masqués, des câbles parallèles aux mêmes VLAN ne le disent qu'une fois : le cadre parle pour tous et peut les
/// couvrir. S'ils diffèrent, chacun a le sien, et il ne couvre pas ses voisins.
#[test]
fn un_vlan_dit_une_fois_pour_tous_peut_couvrir_ses_voisins() {
    for place in [(0.0, 600.0), (700.0, 0.0), (500.0, 400.0)] {
        for shape in [CableShape::Straight, CableShape::Angled, CableShape::Curved] {
            let document = pair(place, shape, &[access(10), access(10), access(10)]);
            let hidden = LabelSettings {
                ports: false,
                ..document.labels()
            };
            let document = document.with_labels(hidden);
            let labels = placed(&document, &addresses(&document));
            check(&document, &labels, "une fois");
            assert_eq!(frames(&labels, 0.7).len(), 1, "{place:?} {shape:?}");
        }
        let document = pair(place, CableShape::Straight, &[access(10), access(20), access(30)]);
        let hidden = LabelSettings {
            ports: false,
            ..document.labels()
        };
        let document = document.with_labels(hidden);
        let layout = crate::layout(&document);
        let labels = super::place(&document, &layout, &[], &addresses(&document));
        check(&document, &labels, "chacun le sien");
        for (speaker, label) in labels.placed().filter(|(_, label)| label.frame.is_some()) {
            let inside = label.area(label.from);
            for (rank, cable) in layout.cables.iter().enumerate() {
                let ends = cable.trace.windows(2).flat_map(|ends| {
                    (0..=400).map(|step| {
                        let share = f64::from(step) / 400.0;
                        Point::new(
                            ends[0].x + (ends[1].x - ends[0].x) * share,
                            ends[0].y + (ends[1].y - ends[0].y) * share,
                        )
                    })
                });
                let covers = ends.into_iter().any(|point| inside.contains(point));
                assert_eq!(
                    covers,
                    speaker == Speaker::Cable(rank),
                    "{place:?} : {speaker:?} sur {rank}"
                );
            }
        }
    }
}
