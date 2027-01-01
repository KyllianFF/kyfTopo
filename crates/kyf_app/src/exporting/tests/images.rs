//! Les images : ce que le plan montre à 100 %, et rien d'autre.

use super::*;
use crate::exporting::{Backdrop, MAX_SIDE};
use base64::Engine as _;
use kyf_model::{PortMode, VlanList};
use kyf_scene::Token;
use kyf_scene::label::Owner;
use kyf_scene::{Point, Shape, View};
use std::sync::atomic::AtomicBool;

const PICTURES: [Format; 2] = [Format::Svg, Format::Png];

/// Les pixels d'un PNG : sa taille, combien d'octets pour chacun, et leurs valeurs.
fn decoded(bytes: &[u8]) -> ((u32, u32), usize, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut values = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut values).unwrap();
    ((info.width, info.height), info.color_type.samples(), values)
}

fn text(made: &Made) -> &str {
    std::str::from_utf8(&made.bytes).unwrap()
}

/// Un grand schéma nommé, dont chaque champ porte une valeur reconnaissable.
fn marked() -> Document {
    let whole = telling();
    let labels = LabelSettings {
        vlans: VlanLabels::All,
        ..whole.labels()
    };
    whole.with_labels(labels)
}

/// Le même, avec un second câble entre les deux premiers, dans un autre VLAN : le plan nomme alors les ports de chacun, qui répètent un
/// nom et une adresse.
fn parallel() -> Document {
    let whole = marked();
    let (mut devices, mut links) = (whole.devices().to_vec(), whole.links().to_vec());
    let mut end = |rank: usize| {
        let port = Interface {
            vlans: Some(PortVlans {
                untagged: VlanId::new(20),
                ..PortVlans::default()
            }),
            ..Interface::new(
                id("port-10-77-12-1-2"),
                format!("{} {}", OWN_NAMES[rank], OWN_ADDRESSES[rank]),
            )
        };
        devices[rank].interfaces.push(port);
        End {
            device: devices[rank].id.clone(),
            interface: Some(id("port-10-77-12-1-2")),
        }
    };
    let ends = (end(0), end(1));
    // De quoi écrire deux longs noms sur le câble.
    for (rank, device) in devices.iter_mut().enumerate() {
        device.position.x = rank as f64 * 1_400.0;
    }
    links.push(Link::new(id("second"), ends.0, ends.1, Medium::Copper));
    Document::new("Plan de SW-Témoin", devices, links)
        .unwrap()
        .with_vlans(whole.vlans().to_vec())
        .unwrap()
        .with_labels(whole.labels())
}

#[test]
fn les_ports_que_nomme_un_cable_double_se_disent() {
    let plain = made(parallel(), Format::Svg, NOTHING);
    let svg = text(&plain).to_owned();
    let tree = roxmltree::Document::parse(&svg).unwrap();
    let texts = tree.descendants().filter(|node| node.has_tag_name("text"));
    let lines: Vec<&str> = texts.filter_map(|node| node.text()).collect();
    assert!(
        lines.iter().any(|line| line.contains(" : ")),
        "le plan ne nomme pas les ports"
    );
    // Chaque ligne qui porte une adresse compte, celles des trois équipements comprises.
    let own = lines
        .iter()
        .filter(|line| line.contains("10.77") || line.contains("2001:db8"))
        .count();
    assert!(own > 3);
    assert_eq!(plain.addresses, own, "{lines:?}");
    // Trop serrés, ces textes n'ont pas de place : l'image ne dit plus aucun port, et ne l'annonce pas.
    let mut devices = parallel().devices().to_vec();
    for (rank, device) in devices.iter_mut().enumerate() {
        device.position.x = rank as f64 * 150.0;
    }
    let whole = parallel();
    let close = Document::new("Plan", devices, whole.links().to_vec()).unwrap();
    let close = close
        .with_vlans(whole.vlans().to_vec())
        .unwrap()
        .with_labels(whole.labels());
    let close = made(close, Format::Svg, NOTHING);
    assert_eq!(
        close.stays.contains("ports"),
        close.addresses > 3,
        "{}",
        close.stays
    );
    let masked = made(parallel(), Format::Svg, BOTH);
    assert!(masked.stays.contains("les noms de ports"), "{}", masked.stays);
    assert_eq!((masked.addresses, masked.names), (own, 3));
}

/// Une valeur masquée n'est ni dans les octets, ni dans le contenu déplié, en clair, en UTF-16 ou en base64.
#[test]
fn une_valeur_masquee_n_est_nulle_part_dans_une_image() {
    let values = OWN_NAMES.iter().chain(&OWN_ADDRESSES).copied();
    let values: Vec<&str> = values
        .chain(["sw-témoin", "10-77-12", "câble pc_quokka", "Plan de"])
        .collect();
    for (format, document) in PICTURES
        .into_iter()
        .flat_map(|one| [(one, marked()), (one, parallel())])
    {
        let made = made(document, format, BOTH);
        let mut all = vec![made.bytes.to_vec()];
        if format == Format::Png {
            all.push(decoded(&made.bytes).2);
        }
        for value in &values {
            assert!(!holds(&made.bytes, value), "{format:?} : {value}");
            let wide: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let mut ways = vec![value.as_bytes().to_vec(), wide];
            // Un texte en base64 s'y lit de trois façons, selon la place de son début.
            for skip in 0..3 {
                let padded = [vec![0; skip], value.as_bytes().to_vec()].concat();
                let coded = base64::engine::general_purpose::STANDARD_NO_PAD.encode(padded);
                ways.push(coded.as_bytes()[(skip * 8).div_ceil(6)..coded.len() - 1].to_vec());
            }
            for way in &ways {
                for bytes in &all {
                    let is_there = bytes.windows(way.len()).any(|window| window == &way[..]);
                    assert!(!is_there, "{format:?} : {value}");
                }
            }
        }
    }
}

/// Le masque passe avant le dessin : l'image est celle d'un schéma dont les valeurs ont été remplacées à la main, au pixel près.
#[test]
fn une_image_masquee_est_celle_du_schema_remplace() {
    for hidden in [NAMES, ADDRESSES, BOTH] {
        let replaced = made(marked(), Format::Kyftopo, hidden).session.document().clone();
        for format in PICTURES {
            let masked = made(marked(), format, hidden);
            let plain = made(replaced.clone(), format, NOTHING);
            assert!(masked.bytes == plain.bytes, "{format:?}, {hidden:?}");
            assert!(masked.bytes != made(marked(), format, NOTHING).bytes);
        }
    }
}

#[test]
fn deux_exports_donnent_les_memes_octets() {
    for format in PICTURES {
        let one = made(siege().unwrap(), format, BOTH);
        assert!(
            one.bytes == made(siege().unwrap(), format, BOTH).bytes,
            "{format:?}"
        );
    }
}

/// Les textes et les tracés du SVG sont ceux de l'écran à 100 %, ni plus, ni moins.
#[test]
fn le_svg_dit_ce_que_le_plan_montre_a_100_pour_cent() {
    let templates = Template::ALL.map(|one| template(one).unwrap());
    for document in templates
        .into_iter()
        .chain([siege().unwrap(), marked(), bundles().unwrap()])
    {
        let session = Session::new(document.clone());
        let (mut wanted, mut paths) = (Vec::new(), 0);
        for item in &session.scene().items {
            match &item.shape {
                Shape::Label(label) if label.shows(1.0) => {
                    wanted.extend(label.lines.iter().map(|line| line.text().to_owned()));
                }
                Shape::Path { .. } => paths += 1,
                _ => {}
            }
        }
        let made = made(document, Format::Svg, NOTHING);
        let tree = roxmltree::Document::parse(text(&made)).unwrap();
        let texts = tree.descendants().filter(|node| node.has_tag_name("text"));
        let mut written: Vec<String> = texts
            .map(|node| node.text().unwrap_or_default().to_owned())
            .collect();
        wanted.sort();
        written.sort();
        assert_eq!(written, wanted);
        let drawn = tree.descendants().filter(|node| {
            node.has_tag_name("path")
                && node.attribute("stroke").is_some()
                && !node.ancestors().any(|up| up.has_tag_name("symbol"))
        });
        assert!(drawn.count() >= paths && paths > 0);
    }
}

/// Rien à lancer, rien à charger, rien de caché : seulement des formes, des textes et les deux polices.
#[test]
fn le_svg_n_a_ni_script_ni_lien_ni_note() {
    let device = |rank: usize, name: &str| {
        let place = Position {
            x: rank as f64 * 300.0,
            y: 0.0,
        };
        Device::new(id(&format!("identifiant-{rank}")), "routeur maison", name, place)
    };
    let names = [
        "</svg><script>alert(1)</script>",
        "\"><image href='http://x.test/a'/>",
        "]]><!-- &x;",
    ];
    let devices = names
        .iter()
        .enumerate()
        .map(|(rank, name)| device(rank, name))
        .collect();
    let hostile = Document::new("Titre à taire", devices, Vec::new()).unwrap();
    for document in [hostile, marked(), siege().unwrap()] {
        for backdrop in [
            Backdrop::Light,
            Backdrop::Screen(Theme::Contrast),
            Backdrop::Clear,
        ] {
            let wish = Wish {
                backdrop,
                ..wish(Format::Svg, NOTHING)
            };
            let made = make(&subject(document.clone()), wish).unwrap_or_else(|why| panic!("{why:?}"));
            let svg = text(&made);
            assert!(!svg.contains("Titre à taire") && !svg.contains("identifiant-"));
            let tree = roxmltree::Document::parse(svg).unwrap();
            for node in tree.descendants() {
                assert!(!node.is_comment() && !node.is_pi());
                if !node.is_element() {
                    continue;
                }
                let name = node.tag_name().name();
                let known = [
                    "svg",
                    "defs",
                    "style",
                    "symbol",
                    "use",
                    "g",
                    "rect",
                    "path",
                    "circle",
                    "ellipse",
                    "text",
                    "polyline",
                    "line",
                    "polygon",
                    "linearGradient",
                    "stop",
                ];
                assert!(known.contains(&name), "{name}");
                for attribute in node.attributes() {
                    let (key, value) = (attribute.name(), attribute.value());
                    assert!(
                        !key.starts_with("on") && !key.starts_with("data-") && key != "style",
                        "{key}"
                    );
                    assert!(key != "href" || value.starts_with('#'), "{value}");
                    // Le dégradé d'une icône est dans le fichier.
                    assert!(
                        value.split("url(").skip(1).all(|link| link.starts_with('#')),
                        "{value}"
                    );
                }
                if name == "style" {
                    let style = node.text().unwrap();
                    assert!(!style.contains("@import"));
                    for link in style.split("url(").skip(1) {
                        assert!(link.starts_with("data:font/ttf;base64,"));
                    }
                }
            }
            // La seule adresse est le nom de la langue SVG : elle ne se charge pas.
            for link in svg.split("http").skip(1) {
                assert!(
                    link.starts_with("://www.w3.org/") || link.starts_with("://x.test/a"),
                    "{}",
                    &link[..20]
                );
            }
        }
    }
}

#[test]
fn le_fond_se_choisit() {
    let of = |backdrop, format| {
        let wish = Wish {
            backdrop,
            ..wish(format, NOTHING)
        };
        make(&subject(siege().unwrap()), wish).unwrap_or_else(|why| panic!("{why:?}"))
    };
    let corner = |backdrop| {
        let (_, samples, values) = decoded(&of(backdrop, Format::Png).bytes);
        values[..samples].to_vec()
    };
    assert_eq!(corner(Backdrop::Light), Theme::Light.color(Token::Plan));
    for theme in [Theme::Light, Theme::Dark, Theme::Contrast] {
        assert_eq!(corner(Backdrop::Screen(theme)), theme.color(Token::Plan));
    }
    assert_eq!(corner(Backdrop::Clear)[3], 0);
    // L'aperçu dit la même chose.
    assert_eq!(of(Backdrop::Clear, Format::Svg).shot.unwrap().ground, None);
    let shot = of(Backdrop::Screen(Theme::Dark), Format::Svg).shot.unwrap();
    assert_eq!(shot.ground, Some(Theme::Dark));
    assert_eq!(shot.pixels.values[..3], Theme::Dark.color(Token::Plan));
}

/// Deux équipements, à cette distance l'un de l'autre.
fn apart(far: f64) -> Document {
    let device = |rank: usize, x| {
        Device::new(
            id(&format!("d{rank}")),
            "switch",
            format!("SW-{rank}"),
            Position { x, y: 0.0 },
        )
    };
    Document::new("Plan", vec![device(0, 0.0), device(1, far)], Vec::new()).unwrap()
}

#[test]
fn un_png_ne_depasse_pas_8_000_pixels_et_le_dit() {
    for (far, is_reduced, is_readable) in [
        (2_000.0, false, true),
        (6_000.0, true, true),
        (40_000.0, true, false),
    ] {
        let made = made(apart(far), Format::Png, NOTHING);
        let ((width, height), _, _) = decoded(&made.bytes);
        assert!(width <= MAX_SIDE && height <= MAX_SIDE);
        assert_eq!(width == MAX_SIDE, is_reduced, "{width}");
        let said = made.changes.join("\n").replace('\u{202f}', "");
        assert!(said.contains(&format!("{width} × {height} pixels")), "{said}");
        assert_eq!(
            said.contains("réduite pour tenir dans 8000 de côté"),
            is_reduced,
            "{said}"
        );
        assert_eq!(said.contains("ne se liront pas"), !is_readable, "{said}");
        assert_eq!(made.warns, !is_readable);
    }
    // Un SVG n'a pas de pixels : il ne se réduit pas.
    let made = made(apart(40_000.0), Format::Svg, NOTHING);
    assert_eq!(made.changes, ["les textes se cherchent et se copient"]);
}

/// D'un bout à l'autre du plan permis, l'image se fait encore.
#[test]
fn le_plus_grand_plan_donne_encore_une_image() {
    let far = |x, y| Position { x, y };
    let place = |rank: usize, at| Device::new(id(&format!("d{rank}")), "switch", "SW", at);
    let edge = kyf_model::MAX_COORDINATE;
    let devices = vec![place(0, far(-edge, -edge)), place(1, far(edge, edge))];
    let document = Document::new("Plan", devices, Vec::new()).unwrap();
    for format in PICTURES {
        let made = made(document.clone(), format, NOTHING);
        let shot = made.shot.unwrap().pixels;
        assert!(shot.size.0 <= Sight::default().side && shot.size.1 <= Sight::default().side);
    }
}

#[test]
fn un_schema_vide_n_a_pas_d_image() {
    let bare = Document::new("Vide", Vec::new(), Vec::new()).unwrap();
    for format in PICTURES {
        let failed = make(&subject(bare.clone()), wish(format, NOTHING));
        let Err(why @ Unmade::Empty) = failed else {
            panic!("une image de rien");
        };
        assert_eq!(texts::unmade(&why), "Rien à exporter\u{a0}: le schéma est vide.");
    }
}

/// Les comptes viennent des textes que l'image écrit : ni le titre, ni les ports, ni la légende n'y sont.
#[test]
fn les_comptes_viennent_des_textes_ecrits() {
    for format in PICTURES {
        let whole = made(marked(), format, BOTH);
        // Trois équipements ; les noms des VLAN et des ports ne s'écrivent pas.
        assert_eq!((whole.addresses, whole.names), (3, 3), "{format:?}");
        let told = |document: Document, hidden| made(document, format, hidden).stays;
        let start = "Restent lisibles\u{a0}: le nom du fichier";
        // Le numéro d'un VLAN se lit sur son câble ; son nom n'y est jamais.
        assert_eq!(whole.stays, format!("{start} et les numéros de VLAN."));
        assert_eq!(
            told(marked(), NAMES),
            format!("{start}, les numéros de VLAN et les adresses IP.")
        );
        assert_eq!(
            told(marked(), ADDRESSES),
            format!("{start}, les noms d'équipements et les numéros de VLAN.")
        );
        assert_eq!(
            told(parallel(), BOTH),
            format!("{start}, les noms de ports et les numéros de VLAN.")
        );
        let said = &whole.lacks.as_ref().unwrap().whole;
        assert!(
            said.starts_with("sans ports") && said.contains("le plan écrit les ports dès 150"),
            "{said}"
        );
        // Des adresses que le plan cache ne sont pas dans l'image.
        let quiet = marked().with_labels(LabelSettings {
            ports: false,
            vlans: VlanLabels::Hidden,
            addresses: false,
            bundle_speeds: false,
            compact: false,
        });
        let quiet = made(quiet, format, NOTHING);
        assert_eq!((quiet.addresses, quiet.names), (0, 3));
        assert!(!quiet.changes.join("\n").contains("ports"), "{:?}", quiet.changes);
        assert!(!quiet.stays.contains("VLAN"), "{}", quiet.stays);
    }
}

/// Un plan compact dit « Po1 · Trunk », un trunk sans liste « Trunk » : aucun n'écrit le numéro d'un VLAN.
#[test]
fn un_trunk_sans_numero_ne_parle_pas_de_vlan() {
    let trunk = |tagged: Option<&str>, compact| {
        let whole = telling();
        let mut devices = whole.devices().to_vec();
        for port in devices.iter_mut().flat_map(|device| &mut device.interfaces) {
            port.vlans = Some(PortVlans {
                mode: kyf_model::PortMode::Trunk,
                tagged: tagged.map(|list| kyf_model::VlanList::parse(list).unwrap()),
                ..PortVlans::default()
            });
        }
        let port = devices[0].interfaces[1].id.clone();
        let mut group = Aggregate::new(id("groupe"), devices[0].id.clone(), "Po1", vec![port]);
        group.vlans = devices[0].interfaces[1].vlans.clone();
        let labels = LabelSettings {
            ports: false,
            compact,
            ..whole.labels()
        };
        Document::new("Plan", devices, whole.links().to_vec())
            .unwrap()
            .with_aggregates(vec![group])
            .unwrap()
            .with_labels(labels)
    };
    for format in [Format::Svg, Format::Png, Format::DrawIo, Format::Visio] {
        for (tagged, compact, is_said) in [
            (Some("10,20"), false, true),
            (None, false, false),
            (Some("10,20"), true, false),
        ] {
            let said = made(trunk(tagged, compact), format, BOTH).stays;
            assert_eq!(
                said.contains("les numéros de VLAN"),
                is_said,
                "{format:?} : {said}"
            );
        }
    }
    let svg = made(trunk(Some("10,20"), true), Format::Svg, BOTH);
    let tree = roxmltree::Document::parse(text(&svg)).unwrap();
    let texts: Vec<_> = tree
        .descendants()
        .filter_map(|node| node.text())
        .filter(|text| text.len() < 99)
        .collect();
    assert!(texts.contains(&"Po1 · Trunk"), "{texts:?}");
}

/// Une étiquette sans place n'est pas dans l'image, ne se compte pas comme lisible, et se dit.
#[test]
fn une_etiquette_sans_place_se_dit() {
    // Tous au même endroit : la place manque pour tant de textes. Combien en trouvent une ne regarde pas cet essai.
    let device = |rank: usize| {
        let mut device = Device::new(
            id(&format!("d{rank}")),
            "switch",
            format!("SW-{rank}"),
            Position::default(),
        );
        device.address = Some(format!("10.77.12.{}", rank + 1));
        device
    };
    let document = Document::new("Plan", (0..40).map(device).collect(), Vec::new()).unwrap();
    let session = Session::new(document.clone());
    let lines = session.scene().items.iter().filter_map(|item| match &item.shape {
        Shape::Label(label) if label.owner == Owner::Device && label.shows(1.0) => Some(&label.lines),
        _ => None,
    });
    let (mut names, mut addresses) = (0, 0);
    for line in lines.flat_map(|lines| lines.iter()) {
        if line.text().starts_with("SW-") {
            names += 1;
        } else {
            addresses += 1;
        }
    }
    let made = made(document, Format::Svg, NOTHING);
    assert_eq!((made.names, made.addresses), (names, addresses));
    let missing = 80 - names - addresses;
    assert_eq!(made.warns, missing > 0);
    let said = made.changes.join("\n");
    let wanted = if missing == 1 {
        "1 étiquette sans"
    } else {
        &format!("{missing} étiquettes sans")
    };
    assert_eq!(said.contains(wanted), missing > 0, "{missing} : {said}");
    // La phrase, sans dépendre d'un plan.
    for (waiting, wanted) in [
        (1, "1 étiquette sans place sur le plan n'y est pas"),
        (12, "12 étiquettes sans place sur le plan n'y sont pas"),
    ] {
        assert_eq!(texts::pictured(None, true, waiting, 0)[1], wanted);
    }
    assert_eq!(texts::pictured(None, true, 0, 0).len(), 1);
}

/// Une image n'a pas de survol : un nom coupé y est perdu, et se dit. Un dessin l'écrit en entier ; un nom masqué n'a rien à retrouver.
#[test]
fn les_noms_coupes_sur_une_image_se_disent() {
    let named = |count: usize| {
        let place = |rank: usize| Position {
            x: rank as f64 * 500.0,
            y: 0.0,
        };
        let long = "Commutateur de la salle des machines du bâtiment nord, deuxième étage, baie";
        let name = |rank: usize| {
            if rank < count {
                format!("{long} {rank}")
            } else {
                format!("SW-{rank}")
            }
        };
        let device = |rank| Device::new(id(&format!("d{rank}")), "switch", name(rank), place(rank));
        Document::new("Plan", (0..3).map(device).collect(), Vec::new()).unwrap()
    };
    let one = "1 nom coupé, entier dans draw.io et Visio";
    let two = "2 noms coupés, entiers dans draw.io et Visio";
    for format in PICTURES {
        for (count, wanted) in [(0, None), (1, Some(one)), (2, Some(two))] {
            for hidden in [NOTHING, ADDRESSES, NAMES, BOTH] {
                let made = made(named(count), format, hidden);
                let said = made.changes.iter().find(|line| line.contains("coupé"));
                let wanted = wanted.filter(|_| !hidden.names);
                assert_eq!(said.map(String::as_str), wanted, "{format:?} {hidden:?}");
            }
        }
    }
    // La liste de VLAN coupée d'un câble n'est pas un nom.
    let mut devices = named(0).devices().to_vec();
    for device in &mut devices {
        let vlans = PortVlans {
            mode: kyf_model::PortMode::Trunk,
            tagged: kyf_model::VlanList::parse("10,20,30,40,50,60,70,80,90,100,110,120,130,140,150"),
            ..PortVlans::default()
        };
        device.interfaces = vec![Interface {
            vlans: Some(vlans),
            ..Interface::new(id("p"), "Gi0/1")
        }];
    }
    let end = |device: &str| End {
        device: id(device),
        interface: Some(id("p")),
    };
    let link = Link::new(id("câble"), end("d0"), end("d1"), Medium::Copper);
    let long = Document::new("Plan", devices, vec![link]).unwrap();
    let trunk = made(long, Format::Svg, NOTHING);
    assert!(text(&trunk).contains("Trunk · T 10,20") && text(&trunk).contains('…'));
    assert!(!trunk.changes.join("\n").contains("coupé"), "{:?}", trunk.changes);
    let svg = made(named(1), Format::Svg, NOTHING);
    assert!(!text(&svg).contains("du bâtiment nord, deuxième étage"));
    for format in [Format::Kyftopo, Format::DrawIo, Format::Visio] {
        let made = made(named(2), format, NOTHING);
        assert!(!made.changes.join("\n").contains("coupé"), "{format:?}");
    }
}

/// Aucun exemple n'a d'avis : on ne lirait plus les autres.
#[test]
fn un_plan_ordinaire_ne_fait_pas_d_avis() {
    for one in Template::ALL {
        for format in PICTURES {
            let made = made(template(one).unwrap(), format, NOTHING);
            assert!(!made.warns, "{one:?} : {:?}", made.changes);
        }
    }
}

#[test]
fn renoncer_arrete_le_dessin() {
    for format in PICTURES {
        let failed = super::super::make(
            &subject(siege().unwrap()),
            wish(format, BOTH),
            Sight::default(),
            &|| true,
        );
        assert!(matches!(failed, Err(Unmade::Stopped)), "{format:?}");
    }
    // La fenêtre se ferme : le fil le voit, et finit sans avoir dessiné.
    let ended = Arc::new(AtomicBool::new(false));
    let own = Arc::clone(&ended);
    let start = std::time::Instant::now();
    let making = Making::start(
        subject(generated(2_000).unwrap()),
        wish(Format::Png, NOTHING),
        Sight::default(),
        move || {
            own.store(true, Ordering::Relaxed);
        },
    );
    let stops = Arc::clone(&making.stops);
    assert!(!stops.load(Ordering::Relaxed));
    drop(making);
    assert!(stops.load(Ordering::Relaxed));
    while !ended.load(Ordering::Relaxed) {
        assert!(start.elapsed() < std::time::Duration::from_secs(120));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// L'aperçu et le fichier sont la même image : ramenés à la même taille, ils se confondent.
#[test]
fn l_apercu_est_l_image_du_fichier() {
    let sight = Sight {
        density: 4.0,
        side: 8_192,
        room: (800.0, 800.0),
    };
    let made = super::super::make(&subject(apart(300.0)), wish(Format::Png, BOTH), sight, &|| false);
    let made = made.unwrap_or_else(|why| panic!("{why:?}"));
    let (size, samples, values) = decoded(&made.bytes);
    let shot = made.shot.unwrap().pixels;
    // Jamais plus fin que le fichier : ici, il l'est autant.
    assert_eq!(shot.size, size);
    for (file, shown) in values.chunks(samples).zip(shot.values.chunks(4)) {
        assert_eq!(file[..3], shown[..3]);
    }
}

/// Une vue ailleurs, ou de loin, ne change pas l'image.
#[test]
fn la_vue_de_la_fenetre_ne_compte_pas() {
    let mut session = Session::new(siege().unwrap());
    let of = |session: &Session| {
        let subject = Subject {
            saving: session.saving(),
            name: "Plan".to_owned(),
        };
        make(&subject, wish(Format::Svg, NOTHING))
            .unwrap_or_else(|why| panic!("{why:?}"))
            .bytes
    };
    let before = of(&session);
    session.set_view(View {
        zoom: 0.2,
        origin: Point::new(4_000.0, -900.0),
    });
    assert!(before == of(&session));
}

/// À lancer à la main, en version optimisée : le temps que prend une grande image.
#[test]
#[ignore = "une mesure"]
fn mesurer_deux_mille_equipements() {
    for format in PICTURES {
        let subject = subject(generated(2_000).unwrap());
        let start = std::time::Instant::now();
        let made = make(&subject, wish(format, BOTH)).unwrap_or_else(|why| panic!("{why:?}"));
        eprintln!(
            "{format:?} : {:?}, {} octets, {:?}",
            start.elapsed(),
            made.bytes.len(),
            made.changes
        );
    }
}

/// Trois équipements nommés : le VLAN 30 passe entre les deux premiers, d'un seul côté.
fn followed() -> Document {
    let noted = |list: &str| PortVlans {
        voice: None,
        mode: PortMode::Trunk,
        untagged: None,
        tagged: VlanList::parse(list),
    };
    let names = ["SW-Coeur", "SW-Étage", "SRV-Web"];
    let mut devices: Vec<Device> = names
        .iter()
        .enumerate()
        .map(|(rank, name)| {
            let kind = if rank == 2 { "serveur" } else { "switch" };
            let place = Position {
                x: 420.0 * rank as f64,
                y: 0.0,
            };
            Device::new(id(name), kind, *name, place)
        })
        .collect();
    let mut links = Vec::new();
    for (rank, lists) in [["20,30", "20"], ["20", "20"]].into_iter().enumerate() {
        let ends = [0, 1].map(|side| {
            let port = id(&format!("p{rank}{side}"));
            let device = &mut devices[rank + side];
            device.interfaces.push(Interface {
                vlans: Some(noted(lists[side])),
                ..Interface::new(port.clone(), format!("1/{rank}"))
            });
            End {
                device: device.id.clone(),
                interface: Some(port),
            }
        });
        let [a, b] = ends;
        links.push(Link::new(id(&format!("l{rank}")), a, b, Medium::Copper));
    }
    Document::new("Plan", devices, links).unwrap()
}

#[test]
fn une_image_suit_un_vlan_et_palit_le_reste() {
    let following = VlanId::new(30);
    for (theme, pale_cables) in [(Theme::Light, 1), (Theme::Dark, 1), (Theme::Contrast, 0)] {
        let wish = Wish {
            backdrop: Backdrop::Screen(theme),
            following,
            ..wish(Format::Svg, NOTHING)
        };
        let made = make(&subject(followed()), wish).unwrap();
        let svg = text(&made);
        assert!(svg.contains("T 30, côté SW-Coeur seulement") && !svg.contains("Trunk"));
        let hex = |[red, green, blue]: [u8; 3]| format!("#{red:02x}{green:02x}{blue:02x}");
        let pale = |token, kept| hex(kyf_scene::pale::mix(theme, theme.color(token), kept));
        let cable = pale(Token::Copper, kyf_scene::pale::cable(theme));
        let has = |stroke: &str| {
            svg.matches(&format!("stroke=\"{stroke}\" stroke-width=\""))
                .count()
        };
        assert_eq!(
            has(&cable),
            pale_cables + usize::from(theme == Theme::Contrast) * 2,
            "{theme:?}"
        );
        assert!(svg.contains(&pale(Token::Text, kyf_scene::pale::name(theme))));
        // Le serveur seul a son dessin pâli, et rien n'est transparent.
        assert!(svg.contains("id=\"serveur-pale\"") && !svg.contains("id=\"switch-pale\""));
        assert!(!svg.contains(" opacity="));
        assert!(svg.contains(&hex(theme.color(Token::Warning))));
        roxmltree::Document::parse(svg).unwrap();
    }
}

#[test]
fn les_fichiers_a_retoucher_restent_entiers_et_le_png_suit() {
    for format in Format::ALL {
        let plain = make(&subject(followed()), wish(format, NOTHING)).unwrap();
        let wish = Wish {
            following: VlanId::new(30),
            ..wish(format, NOTHING)
        };
        let own = make(&subject(followed()), wish.clone()).unwrap();
        let follows = format.is_picture() || format == Format::Pdf;
        assert_eq!(plain.bytes != own.bytes, follows, "{format:?}");
        // Un VLAN que le schéma n'a pas : l'image est celle de tous les jours.
        let wish = Wish {
            following: VlanId::new(4_001),
            ..wish
        };
        assert!(make(&subject(followed()), wish).unwrap().bytes == plain.bytes);
    }
}

#[test]
fn un_nom_masque_l_est_aussi_dans_l_etiquette_du_vlan_suivi() {
    let wish = Wish {
        following: VlanId::new(30),
        ..wish(Format::Svg, NAMES)
    };
    let made = make(&subject(followed()), wish).unwrap();
    assert!(text(&made).contains("T 30, côté "));
    assert!(!text(&made).contains("SW-Coeur") && !text(&made).contains("SRV-Web"));
    assert!(made.left.is_empty(), "{:?}", made.left);
}

/// Un nom trop long se coupe dans l'étiquette du VLAN suivi. Masqué, il n'y est plus : la fenêtre ne dit pas qu'il en reste un morceau.
#[test]
fn un_nom_coupe_puis_masque_ne_laisse_rien() {
    let base = followed();
    let mut devices = base.devices().to_vec();
    let long = "Commutateur du bâtiment des archives";
    devices[0].name = long.to_owned();
    let document = Document::new("Plan", devices, base.links().to_vec()).unwrap();
    let asked = |hidden| Wish {
        following: VlanId::new(30),
        ..wish(Format::Svg, hidden)
    };
    let plain = make(&subject(document.clone()), asked(NOTHING)).unwrap();
    assert!(text(&plain).contains("T 30, côté Commutateur du bâtiment… seulement"));
    for hidden in [NAMES, BOTH] {
        let made = make(&subject(document.clone()), asked(hidden)).unwrap();
        assert!(!text(&made).contains("Commutateur"));
        assert!(made.left.is_empty(), "{:?}", made.left.len());
    }
    // Ce nom-là contient une adresse, et on ne masque qu'elle.
    let mut devices = document.devices().to_vec();
    devices[0].name = "10.77.12.1 coeur de réseau principal".to_owned();
    let document = Document::new("Plan", devices, base.links().to_vec()).unwrap();
    let made = make(&subject(document), asked(ADDRESSES)).unwrap();
    assert!(!text(&made).contains("10.77"));
    assert!(made.left.is_empty(), "{:?}", made.left.len());
}

/// Deux switchs d'une page, chacun relié à un équipement d'une autre : le 30 passe vers le premier, et n'est noté que là-bas.
fn followed_away(there: &str) -> Session {
    let noted = |list: &str| PortVlans {
        mode: PortMode::Trunk,
        tagged: VlanList::parse(list),
        ..PortVlans::default()
    };
    let device = |name: &str, x: f64, list: &str, page: Option<&str>| Device {
        interfaces: vec![Interface {
            vlans: Some(noted(list)),
            ..Interface::new(id("p"), "1/1")
        }],
        page: page.map(id),
        ..Device::new(id(name), "switch", name, Position { x, y: 0.0 })
    };
    let devices = vec![
        device("SW-Quokka", 0.0, "20", None),
        device("SW-Voisin", 700.0, "20", None),
        device(there, 0.0, "20,30", Some("p2")),
        device("SW-Autre", 400.0, "20", Some("p3")),
    ];
    let end = |device: &str| End {
        device: id(device),
        interface: Some(id("p")),
    };
    let links = [("l1", "SW-Quokka", there), ("l2", "SW-Voisin", "SW-Autre")];
    let links = links.map(|(own, a, b)| Link::new(id(own), end(a), end(b), Medium::Copper));
    let pages = ["p1", "p2", "p3"].map(|name| kyf_model::Page {
        id: id(name),
        name: format!("Salle {name}"),
    });
    Session::new(Document::paged("", pages.to_vec(), devices, links.to_vec()).unwrap())
}

/// Dans une image, un renvoi où le VLAN suivi ne passe pas pâlit en entier ; l'autre garde ses couleurs et dit ce qui cloche.
#[test]
fn une_image_palit_les_renvois_ou_le_vlan_ne_passe_pas() {
    let session = followed_away("FW-Lyrane");
    for theme in [Theme::Light, Theme::Dark, Theme::Contrast] {
        let subject = Subject {
            saving: session.saving(),
            name: "Plan".to_owned(),
        };
        let wish = Wish {
            backdrop: Backdrop::Screen(theme),
            following: VlanId::new(30),
            ..wish(Format::Svg, NOTHING)
        };
        let made = make(&subject, wish).unwrap();
        let svg = text(&made);
        assert!(svg.contains("T 30, côté FW-Lyrane seulement"), "{svg}");
        assert!(!svg.contains("T 20"), "le VLAN 20 ne s'écrit plus");
        let hex = |[red, green, blue]: [u8; 3]| format!("#{red:02x}{green:02x}{blue:02x}");
        let pale = |token, kept| hex(kyf_scene::pale::mix(theme, theme.color(token), kept));
        // La couleur de la ligne qui écrit ce nom.
        let color = |name: &str| {
            let line = svg.lines().find(|line| line.contains(&format!(">{name}</text>")));
            let (_, after) = line.unwrap().split_once(" fill=\"").unwrap();
            after.split_once('"').unwrap().0.to_owned()
        };
        let name = kyf_scene::pale::name(theme);
        assert_eq!(color("FW-Lyrane"), hex(theme.color(Token::Text)), "{theme:?}");
        assert_eq!(color("SW-Autre"), pale(Token::Text, name), "{theme:?}");
        assert_eq!(color("Salle p3"), pale(Token::Second, name), "{theme:?}");
        let cables = [
            hex(theme.color(Token::Copper)),
            pale(Token::Copper, kyf_scene::pale::cable(theme)),
        ];
        for cable in cables {
            assert!(svg.contains(&format!("stroke=\"{cable}\"")), "{theme:?} {cable}");
        }
        assert!(svg.contains(&hex(theme.color(Token::Warning))), "{theme:?}");
        roxmltree::Document::parse(svg).unwrap();
    }
}

/// L'étiquette d'un renvoi nomme un équipement d'une autre page : masqué, il n'y est plus, même coupé, et rien ne reste à dire.
#[test]
fn un_nom_d_une_autre_page_se_masque_dans_l_etiquette_du_vlan_suivi() {
    for there in ["FW-Lyrane", "FW-Lyrane du bâtiment des archives"] {
        let session = followed_away(there);
        for format in [Format::Svg, Format::Png] {
            for hidden in [NAMES, BOTH] {
                let subject = Subject {
                    saving: session.saving(),
                    name: "Plan".to_owned(),
                };
                let wish = Wish {
                    following: VlanId::new(30),
                    ..wish(format, hidden)
                };
                let made = make(&subject, wish).unwrap();
                assert!(made.left.is_empty(), "{there} {format:?} : {:?}", made.left);
                let told = format!("{:?}", made.session.scene());
                assert!(told.contains("T 30, côté ") && !told.contains("Lyrane"));
                if format == Format::Svg {
                    assert!(text(&made).contains("T 30, côté ") && !text(&made).contains("Lyrane"));
                }
            }
        }
    }
}
