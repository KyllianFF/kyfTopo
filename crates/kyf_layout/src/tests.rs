use super::*;
use kyf_model::{
    Aggregate, CableShape, Cabling, Device, End, Landing, Link, MAX_ALL_WAYPOINTS, Medium, ObjectId, Position,
};
use kyf_scene::Token;
use std::time::{Duration, Instant};

mod moving;

fn cables(document: &Document) -> Vec<Cable> {
    layout(document).cables
}

pub(crate) fn device(id: impl Into<String>, name: &str, x: f64, y: f64) -> Device {
    Device::new(ObjectId::new(id.into()), "switch", name, Position { x, y })
}

pub(crate) fn link(id: impl Into<String>, a: &str, b: &str) -> Link {
    Link::new(
        ObjectId::new(id.into()),
        ObjectId::new(a),
        ObjectId::new(b),
        Medium::Copper,
    )
}

const fn cabling(shape: CableShape, combed: bool) -> Cabling {
    Cabling { shape, combed }
}

const SHAPES: [CableShape; 3] = [CableShape::Straight, CableShape::Angled, CableShape::Curved];

/// Des nombres quelconques, toujours les mêmes.
pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    pub(crate) fn next(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % count as u64) as usize
    }

    pub(crate) fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.next(all.len())]
    }
}

/// Un document quelconque, avec tout ce qu'un fichier peut contenir de pire : équipements confondus ou aux deux bouts
/// du plan, câbles d'un équipement à lui-même, tracés immenses.
pub(crate) fn any_document(seed: u64) -> Document {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let places: [f64; 13] = [
        0.0, -0.0, 0.5, 1.0, -30.0, 56.0, 57.5, 120.0, 400.0, -1_000.0, 99_999.0, 100_000.0, -100_000.0,
    ];
    let kinds = ["switch", "pare-feu", "serveur", "internet", "inconnu", "baie"];
    let sizes = [
        kyf_model::DeviceSize::Small,
        kyf_model::DeviceSize::Normal,
        kyf_model::DeviceSize::Large,
    ];
    let count = 2 + dice.next(8);
    let point = |dice: &mut Dice| {
        let mut place = || (dice.pick(&places) + dice.pick(&places) * 0.001).clamp(-1e5_f64, 1e5);
        Position {
            x: place(),
            y: place(),
        }
    };
    let devices: Vec<Device> = (0..count)
        .map(|rank| Device {
            size: dice.pick(&sizes),
            ..Device::new(
                ObjectId::new(format!("d{rank}")),
                dice.pick(&kinds),
                "Nom",
                point(&mut dice),
            )
        })
        .collect();
    let end = |dice: &mut Dice| End {
        device: ObjectId::new(format!("d{}", dice.next(count))),
        interface: Some(ObjectId::new(format!("i{}", dice.next(4)))),
    };
    let links = (0..20)
        .map(|rank| {
            let (a, b) = (end(&mut dice), end(&mut dice));
            let mut link = Link::new(ObjectId::new(format!("l{rank}")), a, b, Medium::Copper);
            link.shape = dice.pick(&[None, Some(SHAPES[0]), Some(SHAPES[1]), Some(SHAPES[2])]);
            if dice.next(4) == 0 {
                link.waypoints = (0..=dice.next(5)).map(|_| point(&mut dice)).collect();
            }
            link.landing = match dice.next(6) {
                0 => Some(Landing::Horizontal(dice.pick(&places) * 10.0)),
                1 => Some(Landing::Vertical(dice.pick(&places) * 10.0)),
                _ => None,
            };
            link.bend = dice.pick(&[None, None, Some(0.0), Some(2_000.0), Some(-2_000.0)]);
            link
        })
        .collect();
    let aggregates = (0..count.min(4))
        .map(|rank| {
            Aggregate::new(
                ObjectId::new(format!("a{rank}")),
                ObjectId::new(format!("d{rank}")),
                "Po1",
                (0..=dice.next(12))
                    .map(|port| ObjectId::new(format!("i{port}")))
                    .collect(),
            )
        })
        .collect();
    Document::new("Essai", devices, links)
        .unwrap()
        .with_aggregates(aggregates)
        .unwrap()
        .with_cabling(cabling(dice.pick(&SHAPES), dice.next(2) == 0))
}

#[test]
fn aucun_schema_ne_donne_de_nombre_illisible() {
    for seed in 0..4_000 {
        let document = any_document(seed);
        let cables = cables(&document);
        assert_eq!(cables.len(), document.links().len());
        for cable in &cables {
            for line in cable.lines() {
                assert!(line.len() > 1, "essai {seed}");
                let fine = |point: &Point| point.x.is_finite() && point.y.is_finite();
                assert!(line.iter().all(fine), "essai {seed} : {line:?}");
            }
            assert_eq!(cable.paths.len(), cable.lines().len());
        }
        for item in build_scene(&document).items {
            let Rect { min, max } = item.bounds;
            assert!(
                [min.x, min.y, max.x, max.y].into_iter().all(f64::is_finite),
                "essai {seed}"
            );
        }
    }
}

/// Deux équipements séparés, et `count` câbles entre eux.
fn pair(count: usize, shape: CableShape, (x, y): (f64, f64)) -> Document {
    let links = (0..count)
        .map(|rank| link(format!("l{rank}"), "a", "b"))
        .collect();
    Document::new(
        "Paire",
        vec![device("a", "", 0.0, 0.0), device("b", "", x, y)],
        links,
    )
    .unwrap()
    .with_cabling(cabling(shape, false))
}

const PLACES: [(f64, f64); 6] = [
    (0.0, 300.0),
    (400.0, 0.0),
    (260.0, 340.0),
    (-500.0, 120.0),
    (90_000.0, -80_000.0),
    (-300.0, -301.0),
];

#[test]
fn un_cable_va_du_bord_d_un_equipement_au_bord_de_l_autre() {
    for shape in SHAPES {
        for place in PLACES {
            for count in 1..=12 {
                let document = pair(count, shape, place);
                let edges: Vec<Rect> = document
                    .devices()
                    .iter()
                    .map(|device| body::Body::new(device).edge())
                    .collect();
                for cable in cables(&document) {
                    let ends = [cable.trace[0], *cable.trace.last().unwrap()];
                    for (point, edge) in ends.into_iter().zip(&edges) {
                        let on = edge.expand(0.02).contains(point) && !edge.expand(-0.02).contains(point);
                        assert!(on, "{shape:?} {place:?} {count} : {point:?} et {edge:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn des_cables_paralleles_ne_se_confondent_jamais() {
    for shape in SHAPES {
        for place in PLACES {
            for count in 2..=12 {
                let cables = cables(&pair(count, shape, place));
                // Leurs bouts sont tous à des places différentes, et leurs milieux aussi.
                let middle = |cable: &Cable| cable.trace[cable.trace.len() / 2];
                for (rank, one) in cables.iter().enumerate() {
                    for other in &cables[rank + 1..] {
                        let apart = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
                        let start = apart(one.trace[0], other.trace[0]);
                        assert!(start > 0.8, "{shape:?} {place:?} {count} : {start}");
                        assert!(
                            apart(middle(one), middle(other)) > 0.8,
                            "{shape:?} {place:?} {count}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn un_cable_retourne_reste_dans_son_agregat() {
    let interface = |device: &str, rank: usize| End {
        device: ObjectId::new(device),
        interface: Some(ObjectId::new(format!("i{rank}"))),
    };
    let build = |turned: bool, shape| {
        let links = (0..3)
            .map(|rank| {
                let (a, b) = (interface("a", rank), interface("b", rank));
                let (a, b) = if turned && rank == 1 { (b, a) } else { (a, b) };
                Link::new(ObjectId::new(format!("l{rank}")), a, b, Medium::Copper)
            })
            .collect();
        let aggregate = |device: &str| {
            Aggregate::new(
                ObjectId::new(format!("agrégat {device}")),
                ObjectId::new(device),
                "Po1",
                (0..3).map(|rank| ObjectId::new(format!("i{rank}"))).collect(),
            )
        };
        let devices = vec![device("a", "", 0.0, 0.0), device("b", "", 150.0, 260.0)];
        let document = Document::new("Agrégat", devices, links).unwrap();
        let document = document
            .with_aggregates(vec![aggregate("a"), aggregate("b")])
            .unwrap();
        cables(&document.with_cabling(cabling(shape, false)))
    };
    for shape in SHAPES {
        let (straight, turned) = (build(false, shape), build(true, shape));
        assert_eq!(
            turned.iter().map(|cable| cable.spread).collect::<Vec<_>>(),
            [-8.0, 0.0, 8.0]
        );
        for (rank, (one, other)) in straight.iter().zip(&turned).enumerate() {
            // Un seul trait par câble, une seule ellipse pour les trois.
            assert!(other.strands.is_empty());
            assert_eq!(other.ring.is_some(), rank == 0);
            assert_eq!(one.ring, other.ring);
            // Le même dessin que si aucun câble n'était retourné.
            let mut trace = other.trace.clone();
            if rank == 1 {
                trace.reverse();
            }
            assert_eq!(one.trace.len(), trace.len());
            for (a, b) in one.trace.iter().zip(&trace) {
                assert!(
                    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6,
                    "{shape:?} {a:?} {b:?}"
                );
            }
        }
    }
}

#[test]
fn un_cable_d_un_equipement_a_lui_meme_suit_ses_points_de_passage() {
    for shape in SHAPES {
        let mut own = link("l", "a", "a");
        own.waypoints = [(120.0, 0.0), (120.0, -90.0), (0.0, -90.0)]
            .map(|(x, y)| Position { x, y })
            .to_vec();
        let document = Document::new("Boucle", vec![device("a", "", 0.0, 0.0)], vec![own]).unwrap();
        let cables = cables(&document.with_cabling(cabling(shape, true)));
        let bounds = cables[0].paths[0].bounds();
        assert!(
            bounds.max.x >= 119.0 && bounds.min.y <= -89.0,
            "{shape:?} : {bounds:?}"
        );
        // Sans point de passage, il n'a rien à montrer, mais ne fait rien échouer.
        let alone = Document::new(
            "Boucle",
            vec![device("a", "", 0.0, 0.0)],
            vec![link("l", "a", "a")],
        );
        assert_eq!(layout(&alone.unwrap()).cables.len(), 1);
    }
}

/// Un nom est posé après tous les câbles, sur son propre fond : aucun ne le traverse, même celui qui part vers le bas.
#[test]
fn les_noms_sont_par_dessus_les_cables_et_les_dessins() {
    let devices = vec![
        device("a", "SW-1", 0.0, 0.0),
        device("b", "SW-2", 0.0, 200.0),
        device("c", "  ", 200.0, 0.0),
    ];
    let end = End {
        device: ObjectId::new("a"),
        interface: Some(ObjectId::new("i")),
    };
    let bundled = Link::new(ObjectId::new("l1"), end, ObjectId::new("b"), Medium::Copper);
    let aggregate = Aggregate::new(
        ObjectId::new("g"),
        ObjectId::new("a"),
        "Po1",
        ["i", "j"].map(ObjectId::new).to_vec(),
    );
    let document = Document::new("Essai", devices, vec![bundled, link("l2", "a", "c")]).unwrap();
    let scene = build_scene(&document.with_aggregates(vec![aggregate]).unwrap());
    let layers: Vec<u8> = scene
        .items
        .iter()
        .map(|item| match item.shape {
            Shape::Path { .. } => 0,
            Shape::Ring { .. } => 1,
            Shape::Icon { .. } => 2,
            Shape::Label { .. } | Shape::Exit(_) | Shape::Title(_) | Shape::Note(_) => 3,
            Shape::Area(_) => 0,
        })
        .collect();
    // Deux traits pour le premier câble. Le troisième équipement n'a pas de nom : rien n'est écrit pour lui.
    assert_eq!(layers, [0, 0, 0, 1, 2, 2, 2, 3, 3]);
}

#[test]
fn un_nom_garde_sa_taille_quelle_que_soit_celle_de_son_equipement() {
    use kyf_model::DeviceSize::{Large, Normal, Small};
    let mut widths = Vec::new();
    for size in [Small, Normal, Large] {
        let mut one = device("a", "SW-1", 0.0, 0.0);
        one.size = size;
        let scene = build_scene(&Document::new("Essai", vec![one], Vec::new()).unwrap());
        let [icon, name] = &scene.items[..] else {
            panic!("un dessin et un nom");
        };
        // À côté du dessin, à la même distance de son bord.
        assert!(name.bounds.min.x > icon.bounds.center().x);
        widths.push((icon.bounds.width(), name.bounds.width()));
    }
    assert_eq!(widths[1].0, DEVICE_SIZE);
    assert!(widths[0].0 < 36.0 && widths[2].0 > 76.0);
    assert!(widths.iter().all(|width| (width.1 - widths[0].1).abs() < 1e-9));
}

#[test]
fn chaque_support_a_la_couleur_de_sa_famille() {
    let expected = [
        (Medium::Copper, Token::Copper),
        (Medium::Custom, Token::Copper),
        (Medium::SingleModeFiber, Token::Fiber),
        (Medium::MultiModeFiber, Token::Fiber),
        (Medium::Dac, Token::Direct),
        (Medium::Aoc, Token::Direct),
        (Medium::FibreChannel, Token::FibreChannel),
        (Medium::Radio, Token::Radio),
        (Medium::Cellular, Token::Radio),
        (Medium::Virtual, Token::Virtual),
        (Medium::Wan, Token::Wan),
        (Medium::HighAvailability, Token::HighAvailability),
        (Medium::Console, Token::Console),
        (Medium::Usb, Token::Console),
    ];
    for (medium, token) in expected {
        let mut one = link("l", "a", "b");
        one.medium = medium;
        assert_eq!(strokes::of(&one).token, token, "{medium:?}");
    }
    // Aucune couleur de câble ne reste sans support.
    for token in Token::CABLES {
        assert!(expected.iter().any(|(_, used)| *used == token), "{token:?}");
    }
}

/// Un DAC et un AOC sont deux câbles différents : les tirets le disent de loin comme de près.
#[test]
fn un_aoc_ne_ressemble_pas_a_un_dac() {
    use kyf_scene::View;
    let stroke = |medium| strokes::medium_stroke(Some(medium));
    let (dac, aoc) = (stroke(Medium::Dac), stroke(Medium::Aoc));
    assert_eq!((dac.token, dac.width), (aoc.token, aoc.width));
    for zoom in [0.05, 0.1, 0.3, 0.5, 1.0, 2.0, 4.0] {
        let view = View {
            zoom,
            origin: Point::default(),
        };
        assert_eq!(view.dash(&dac), None);
        let [full, gap, ..] = view.dash(&aoc).unwrap().lengths;
        // Un bout rond prend une demi-épaisseur de chaque côté.
        let width = view.stroke_width(aoc.width);
        assert!(gap - width >= 1.0 && full + width > gap - width, "{zoom}");
    }
}

/// Du câble au dessin, pour chaque support : son pont est d'un seul tenant avec les deux droites qui le bordent.
#[test]
fn le_pont_de_chaque_support_est_d_un_seul_tenant() {
    use kyf_scene::View;
    use kyf_scene::path::Step;
    let media = [
        Medium::MultiModeFiber,
        Medium::Aoc,
        Medium::FibreChannel,
        Medium::Radio,
        Medium::Cellular,
        Medium::Virtual,
        Medium::Wan,
        Medium::HighAvailability,
        Medium::Console,
        Medium::Usb,
    ];
    for medium in media {
        // Le croisement tombe à toutes les places du motif.
        for shift in 0..40 {
            let x = 200.0 + f64::from(shift);
            let devices = vec![
                device("gauche", "", 0.0, 0.0),
                device("droite", "", 500.0, 0.0),
                device("haut", "", x, -300.0),
                device("bas", "", x, 300.0),
            ];
            let mut across = link("a", "gauche", "droite");
            across.medium = medium;
            let document = Document::new("Pont", devices, vec![across, link("b", "haut", "bas")]).unwrap();
            let cables = cables(&document.with_cabling(cabling(CableShape::Angled, false)));
            let (path, stroke) = (&cables[0].paths[0], &cables[0].stroke);
            assert_eq!(path.bridges(), 1);
            for zoom in [1.0, 2.7, 4.0] {
                let view = View {
                    zoom,
                    origin: Point::default(),
                };
                let zone = Rect::square(Point::default(), 1e6);
                let mut whole = 0;
                path.dashes(
                    &view.pen(stroke.width),
                    &view.dash(stroke).unwrap(),
                    &zone,
                    |_, steps| {
                        whole += steps
                            .windows(3)
                            .filter(|three| matches!(three, [Step::Line(_), Step::Arc(_), Step::Line(_)]))
                            .count();
                    },
                );
                assert_eq!(whole, 1, "{medium:?}, {shift}, à {zoom}");
            }
        }
    }
}

/// Du câble au dessin, pour chaque support et chaque forme : le dernier plein s'arrête où s'arrêterait un câble continu, à
/// moins de deux pixels de la marge.
#[test]
fn les_tirets_vont_jusqu_a_l_equipement() {
    use kyf_model::LineStyle;
    use kyf_scene::View;
    let own = [
        (Medium::MultiModeFiber, None),
        (Medium::Aoc, None),
        (Medium::FibreChannel, None),
        (Medium::Radio, None),
        (Medium::Virtual, None),
        (Medium::Wan, None),
        (Medium::HighAvailability, None),
        (Medium::Console, None),
        (Medium::Copper, Some(LineStyle::Dashed)),
        (Medium::Copper, Some(LineStyle::Dotted)),
    ];
    for (medium, style) in own {
        for shape in SHAPES {
            for shift in 0..20 {
                let far = 200.0 + 1.3 * f64::from(shift);
                let devices = vec![device("a", "", 0.0, 0.0), device("b", "", far, 90.0)];
                let bodies: Vec<_> = devices.iter().map(body::Body::new).collect();
                let mut cable = link("l", "a", "b");
                (cable.medium, cable.style, cable.shape) = (medium, style, Some(shape));
                let document = Document::new("Bouts", devices, vec![cable]).unwrap();
                let cables = cables(&document);
                let (path, stroke) = (&cables[0].paths[0], &cables[0].stroke);
                for zoom in [0.5, 1.0, 2.0, 4.0] {
                    let view = View {
                        zoom,
                        origin: Point::default(),
                    };
                    // De loin, un vide qui ne se verrait pas est plein.
                    let Some(dash) = view.dash(stroke) else {
                        continue;
                    };
                    let mut left = [f64::MAX; 2];
                    let zone = Rect::square(Point::default(), 1e6);
                    path.dashes(&view.pen(stroke.width), &dash, &zone, |start, steps| {
                        for point in std::iter::once(start).chain(steps.iter().map(|step| step.end())) {
                            for (left, body) in left.iter_mut().zip(&bodies) {
                                let edge = view.rect_to_screen(&body.extent);
                                let x = (edge.min.x - point.x).max(point.x - edge.max.x).max(0.0);
                                let y = (edge.min.y - point.y).max(point.y - edge.max.y).max(0.0);
                                // La marge est un rectangle : dans un coin, elle se compte sur chaque axe.
                                *left = left.min(x.max(y));
                            }
                        }
                    });
                    let most = 2.0 * zoom + 2.0;
                    assert!(
                        left.iter().all(|left| *left <= most),
                        "{medium:?} {style:?} {shape:?} à {zoom} : {left:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn deux_cables_qui_se_croisent_ont_un_pont_et_un_seul() {
    let devices = vec![
        device("a", "", 0.0, 0.0),
        device("b", "", 600.0, 0.0),
        device("c", "", 300.0, -200.0),
        device("d", "", 300.0, 200.0),
    ];
    let links = vec![link("h", "a", "b"), link("v", "d", "c")];
    let document = Document::new("Croix", devices, links).unwrap();
    let layout = layout(&document.with_cabling(cabling(CableShape::Angled, false)));
    assert!(layout.shortcuts.is_none());
    let cables = layout.cables;
    let bridges: Vec<usize> = cables.iter().map(|cable| cable.paths[0].bridges()).collect();
    assert_eq!(bridges, [1, 0]);
}

/// Un fichier hostile : tout se longe, tout se croise, aux deux bouts du plan.
#[test]
fn vingt_mille_cables_se_tracent_en_un_temps_borne() {
    let spread = |rank: usize, count: usize| -100_000.0 + 200_000.0 * rank as f64 / count as f64;
    let rows = |count: usize| -> Vec<Device> {
        (0..count)
            .map(|rank| {
                let far = if rank % 2 == 0 { -100_000.0 } else { 100_000.0 };
                let id = format!("d{rank}");
                if rank % 4 < 2 {
                    device(id, "", spread(rank, count), far)
                } else {
                    device(id, "", far, spread(rank, count))
                }
            })
            .collect()
    };
    let one_pair = vec![device("d0", "", 0.0, 0.0), device("d1", "", 700.0, 900.0)];
    for (name, devices) in [
        ("étoile", rows(400)),
        ("nappe", rows(20_000)),
        ("paire", one_pair),
    ] {
        let count = devices.len();
        let links: Vec<Link> = (0..20_000)
            .map(|rank| {
                let (a, b) = (rank % count, (rank * 7 + rank / count + 1) % count);
                link(
                    format!("l{rank}"),
                    &format!("d{a}"),
                    &format!("d{}", if a == b { (b + 1) % count } else { b }),
                )
            })
            .collect();
        for (shape, combed) in [
            (CableShape::Straight, false),
            (CableShape::Angled, false),
            (CableShape::Angled, true),
            (CableShape::Curved, false),
        ] {
            let document = Document::new(name, devices.clone(), links.clone()).unwrap();
            let start = Instant::now();
            let layout = layout(&document.with_cabling(cabling(shape, combed)));
            let spent = start.elapsed();
            let Layout {
                cables, shortcuts, ..
            } = layout;
            println!("{name}, {shape:?}, peigne {combed} : {spent:.1?}, {shortcuts:?}");
            assert_eq!(cables.len(), 20_000);
            assert!(spent < SLOW, "{name}, {shape:?} : {spent:.1?}");
            // Rien n'est simplifié sans le dire. Tous les croisements ont leur pont, ou aucun.
            let bridges: usize = cables
                .iter()
                .flat_map(|cable| &cable.paths)
                .map(kyf_scene::path::Path::bridges)
                .sum();
            assert!(
                !shortcuts.bridges || bridges == 0,
                "{name}, {shape:?} : {bridges} ponts"
            );
            if (name, shape) == ("étoile", CableShape::Angled) {
                assert!(shortcuts.bridges && shortcuts.routes, "{shortcuts:?}");
            }
        }
    }
}

/// Large : même sans optimisation, sur une machine lente.
const SLOW: Duration = Duration::from_secs(30);

/// `count` câbles en travers du plan, chacun avec son propre agrégat de 8 ports. Les premiers ont `waypoints` points de passage, tant
/// qu'un document en accepte.
fn hostile(count: usize, waypoints: usize, shape: CableShape) -> Document {
    let mut dice = Dice(7);
    let mut anywhere = || dice.next(200_001) as f64 - 100_000.0;
    let devices = (0..400)
        .map(|rank| device(format!("d{rank}"), "", anywhere(), anywhere()))
        .collect();
    let port = |cable: usize, port: usize| ObjectId::new(format!("i{cable}-{port}"));
    let links = (0..count)
        .map(|rank| {
            let a = End {
                device: ObjectId::new(format!("d{}", rank % 400)),
                interface: Some(port(rank, 0)),
            };
            // Un câble sur cinquante revient à son équipement : sans ses points, il ne va nulle part.
            let waypoints = if (rank + 1) * waypoints <= MAX_ALL_WAYPOINTS {
                waypoints
            } else {
                0
            };
            let away = if rank % 50 == 0 && waypoints > 0 {
                0
            } else {
                1 + rank / 400
            };
            let b = ObjectId::new(format!("d{}", (rank + away) % 400));
            let mut link = Link::new(ObjectId::new(format!("l{rank}")), a, b, Medium::Copper);
            let place = |_| Position {
                x: anywhere(),
                y: anywhere(),
            };
            link.waypoints = (0..waypoints).map(place).collect();
            link
        })
        .collect();
    let aggregates = (0..count)
        .map(|rank| {
            Aggregate::new(
                ObjectId::new(format!("a{rank}")),
                ObjectId::new(format!("d{}", rank % 400)),
                "Po1",
                (0..8).map(|one| port(rank, one)).collect(),
            )
        })
        .collect();
    let document = Document::new("Hostile", devices, links).unwrap();
    document
        .with_aggregates(aggregates)
        .unwrap()
        .with_cabling(cabling(shape, false))
}

#[test]
fn des_milliers_de_longs_cables_gardent_un_dessin_borne() {
    for (count, waypoints, shape, too_long) in [
        // Autant de points de passage qu'un document peut en avoir.
        (8_000, 64, CableShape::Angled, false),
        (20_000, 64, CableShape::Angled, false),
        (20_000, 64, CableShape::Curved, true),
        (20_000, 64, CableShape::Straight, false),
        (20_000, 0, CableShape::Curved, false),
    ] {
        let document = hostile(count, waypoints, shape);
        let start = Instant::now();
        let Layout {
            cables, shortcuts, ..
        } = layout(&document);
        let spent = start.elapsed();
        let lines = || {
            cables
                .iter()
                .flat_map(|cable| cable.strands.iter().chain([&cable.trace]))
        };
        let points: usize = lines().map(Vec::len).sum();
        println!(
            "{count} câbles, {waypoints} points, {shape:?} : {spent:.1?}, {points} points, {shortcuts:?}"
        );
        assert_eq!(cables.len(), count);
        assert!(spent < SLOW, "{shape:?} : {spent:.1?}");
        assert!(points <= budget::MAX_POINTS, "{shape:?} : {points}");
        assert!(shortcuts.strands && cables.iter().all(|cable| cable.strands.is_empty()));
        let legs = cables
            .iter()
            .flat_map(|cable| &cable.paths)
            .map(|path| path.legs().len());
        assert!(legs.sum::<usize>() <= 2 * points, "{shape:?}");
        // Les câbles simplifiés sont comptés : les autres passent bien par leurs points.
        assert_eq!(shortcuts.waypoints > 0, too_long, "{shape:?} : {shortcuts:?}");
        let plain = cables.iter().filter(|cable| cable.trace.len() < 40).count();
        let marked = MAX_ALL_WAYPOINTS.checked_div(waypoints).unwrap_or(0).min(count);
        assert_eq!(plain, count - marked + shortcuts.waypoints);
    }
}

#[test]
fn un_schema_charge_mais_vrai_n_est_pas_simplifie() {
    let layout = layout(&hostile(1_000, 10, CableShape::Curved));
    assert!(layout.shortcuts.is_none(), "{:?}", layout.shortcuts);
    assert!(layout.cables.iter().all(|cable| cable.strands.len() == 8));
}
