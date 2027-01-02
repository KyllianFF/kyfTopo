use super::cells::medium_word;
use super::*;
use crate::{drawio, kyfrev};
use kyf_layout::GroupKind;
use kyf_model::{
    Aggregate, CableShape, Cabling, Color, Device, DeviceSize, End, Interface, LabelSettings, Lacp, Landing,
    LineStyle, Link, Medium, ObjectId, PortKind, PortMode, PortRole, PortVlans, Position, Speed, Vlan,
    VlanId, VlanLabels, VlanList, one_line,
};
use kyf_scene::Point;
use std::collections::{HashMap, HashSet};

pub(crate) mod areas;
pub(crate) mod notes;
pub(crate) mod plan;
pub(crate) mod random;
pub(crate) mod relations;
pub(crate) mod secrets;
pub(crate) mod sheets;

use random::Random;

const SAMPLES: [(&str, &[u8]); 6] = [
    ("siège", include_bytes!("../../../../assets/samples/siege.json")),
    (
        "petit bureau",
        include_bytes!("../../../../assets/samples/petit-bureau.json"),
    ),
    (
        "étage",
        include_bytes!("../../../../assets/samples/etage-type.json"),
    ),
    (
        "site distant",
        include_bytes!("../../../../assets/samples/site-distant.json"),
    ),
    ("lab", include_bytes!("../../../../assets/samples/lab-tp.json")),
    (
        "salle serveurs",
        include_bytes!("../../../../assets/samples/datacenter.json"),
    ),
];

fn sample(rank: usize) -> Document {
    kyfrev::read(SAMPLES[rank].1).unwrap().document
}

/// Les exemples et les modèles, tels quels, puis avec toutes leurs étiquettes : le siège cache ses ports.
pub(crate) fn samples() -> impl Iterator<Item = (String, Document)> {
    (0..SAMPLES.len()).flat_map(|rank| {
        let (plain, name) = (sample(rank), SAMPLES[rank].0);
        let full = plain.clone().with_labels(all_labels());
        [(name.to_owned(), plain), (format!("{name}, tout montré"), full)]
    })
}

/// Le siège, avec des noms que le plan coupe au zoom des exports.
pub(crate) fn long_names() -> Document {
    let plain = sample(0);
    let devices = plain.devices().iter().cloned().map(|mut device| {
        device.name = format!("{} {}au fond", device.name, "de la salle des machines ".repeat(3));
        device
    });
    let made = Document::new(plain.title(), devices.collect(), plain.links().to_vec()).unwrap();
    let made = made
        .with_vlans(plain.vlans().to_vec())
        .unwrap()
        .with_cabling(plain.cabling());
    let cut = kyf_layout::layout(&made).write(&made, &kyf_layout::Texts::of(&made));
    let cut = cut.labels.placed().filter(|(speaker, label)| {
        matches!(speaker, kyf_layout::Speaker::Device(_)) && label.full.is_some() && label.shows(1.5)
    });
    assert_eq!(cut.count(), made.devices().len(), "le plan les coupe");
    made
}

/// Le plan coupe un nom trop long ; le fichier, jamais.
#[test]
fn un_nom_coupe_sur_le_plan_s_ecrit_en_entier() {
    let document = long_names();
    let export = check("noms longs", &document, &Options::default());
    let text = export.text;
    for device in document.devices() {
        assert!(
            text.contains(&format!("&lt;b&gt;{}&lt;/b&gt;", device.name)),
            "{}",
            device.name
        );
        assert!(
            text.contains(&format!("nom=\"{}\"", device.name)),
            "{}",
            device.name
        );
    }
}

pub(crate) fn all_labels() -> LabelSettings {
    LabelSettings {
        vlans: VlanLabels::All,
        ..LabelSettings::default()
    }
}

fn export(document: &Document, options: &Options) -> Export {
    write(document, &kyf_layout::layout(document), options).unwrap()
}

fn read_back(text: &str) -> drawio::OnePage {
    let import = drawio::read(text.as_bytes()).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let [page] = <[_; 1]>::try_from(import.split()).unwrap();
    page
}

/// Un équipement, tel que le plan le montre.
type DeviceSaid = (String, String, Option<String>, [f64; 2], DeviceSize);

/// Un câble, tel que le plan le montre : ses deux équipements, son trait, sa forme, son débit, puis le port et les VLAN de chaque bout.
type LinkSaid = (
    [usize; 2],
    Medium,
    Option<LineStyle>,
    CableShape,
    Option<Speed>,
    [Option<String>; 2],
    [Option<PortVlans>; 2],
);

#[derive(Debug, PartialEq)]
struct Said {
    devices: Vec<DeviceSaid>,
    links: Vec<LinkSaid>,
    vlans: Vec<(VlanId, String, Option<Color>)>,
}

/// Ce que montre un schéma, calculé sans l'aide de ce qui écrit.
/// `is_read` : le schéma vient d'être relu, et tous les VLAN de ses ports comptent.
fn said(document: &Document, legend: bool, is_read: bool) -> Said {
    let settings = document.labels();
    let hundredth = |value: f64| (value * 100.0 + 0.5).floor() / 100.0;
    let devices = document.devices().iter().map(|device| {
        let kind = kyf_catalog::find_or_generic(&device.kind);
        let name = one_line(&device.name);
        let address = device.shown_address().filter(|_| settings.addresses);
        (
            kind.key.to_owned(),
            if name.is_empty() {
                kind.short.to_owned()
            } else {
                name
            },
            address.map(one_line).filter(|address| !address.is_empty()),
            [hundredth(device.position.x), hundredth(device.position.y)],
            device.size,
        )
    });
    let port = |end: &End| {
        let device = document.device(&end.device).unwrap();
        let id = end.interface.as_ref()?;
        device.interfaces.iter().find(|port| port.id == *id)
    };
    let vlans = |end: &End| {
        let port = port(end)?;
        let group = document
            .aggregates()
            .iter()
            .find(|group| group.device == end.device && group.members.contains(&port.id));
        let own = group.map_or(&port.vlans, |group| &group.vlans).clone()?;
        match own.mode {
            PortMode::Access => own.untagged.map(|_| PortVlans { tagged: None, ..own }),
            _ => Some(own),
        }
    };
    // Les VLAN que dit l'étiquette d'un câble : ceux de son premier bout qui en a.
    let numbers = |vlans: &PortVlans| {
        let tagged = vlans.tagged.clone().filter(|_| vlans.mode != PortMode::Access);
        (vlans.untagged, tagged)
    };
    // Le mode que dit cette étiquette, et ce qu'en rend la lecture : sans mode, « VLAN 10 » est un accès, et une liste un trunk.
    let as_read = |own: &PortVlans, mode: Option<PortMode>| {
        let (untagged, tagged) = numbers(own);
        let word = mode.map(|_| {
            if own.mode == PortMode::Access {
                "Access"
            } else {
                "Trunk"
            }
        });
        let parts = [
            word.map(str::to_owned),
            untagged.map(|one| format!("U {one}")),
            tagged.as_ref().map(|list| format!("T {list}")),
        ];
        let label = kyf_layout::cut_vlans(parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")).0;
        let tagged = tagged.and_then(|_| VlanList::parse(label.split("T ").last()?.trim_end_matches(",…")));
        let guess = if tagged.is_some() {
            PortMode::Trunk
        } else {
            PortMode::Access
        };
        PortVlans {
            mode: mode.unwrap_or(guess),
            untagged,
            tagged,
            voice: None,
        }
    };
    let own_label = |link: &Link| {
        let ends = [vlans(&link.a), vlans(&link.b)];
        // « Modes » : les câbles en trunk des deux côtés, ou en accès des deux côtés.
        let has = |mode: PortMode| ends.iter().flatten().filter(|own| own.mode == mode).count();
        let sides = ends.iter().flatten().count();
        let is_trunk = has(PortMode::Trunk) == 2;
        let is_shown = match settings.vlans {
            VlanLabels::Hidden => false,
            VlanLabels::Modes => is_trunk || has(PortMode::Access) == sides,
            VlanLabels::All => true,
        };
        let mut all = ends.iter().flatten().map(numbers);
        let label = all.clone().find(|own| *own != (None, None));
        let label = label.or_else(|| all.next().filter(|_| is_trunk));
        let mode = if is_trunk {
            Some(PortMode::Trunk)
        } else {
            (has(PortMode::Access) == sides).then_some(PortMode::Access)
        };
        label
            .filter(|_| is_shown && !settings.compact)
            .map(|label| (label, mode))
    };
    // Un agrégat n'a qu'une étiquette.
    let layout = kyf_layout::layout(document);
    let texts = kyf_layout::cable_labels(document, &layout);
    let names = said::SaidPorts::new(document, &layout, &texts);
    let says_port = |link: usize, end: &End| {
        let cable = layout.cables.iter().position(|cable| cable.link == link);
        names.has(cable.unwrap(), end)
    };
    let says_speed = |link: usize| {
        let cable = layout.cables.iter().position(|cable| cable.link == link).unwrap();
        texts.iter().enumerate().any(|(rank, label)| {
            let group = label.group.map(|group| &layout.groups[group]);
            let is_same = group
                .is_some_and(|group| group.kind == GroupKind::Aggregate && group.cables.contains(&cable));
            label.says_speed && (rank == cable || is_same || label.cables.contains(&cable))
        })
    };
    let mut labels: HashMap<usize, _> = HashMap::new();
    for group in layout
        .groups
        .iter()
        .filter(|group| group.kind == GroupKind::Aggregate)
    {
        let members: Vec<usize> = group
            .cables
            .iter()
            .map(|cable| layout.cables[*cable].link)
            .collect();
        let label = members
            .iter()
            .find_map(|link| own_label(&document.links()[*link]));
        labels.extend(members.into_iter().map(|link| (link, label.clone())));
    }
    let links = document
        .links()
        .iter()
        .enumerate()
        .filter(|(_, link)| link.a.device != link.b.device || !link.waypoints.is_empty())
        .map(|(rank, link)| {
            let label = labels.get(&rank).cloned().unwrap_or_else(|| own_label(link));
            let ends = [&link.a, &link.b];
            let speeds = ends.map(|end| port(end)?.speed).into_iter().flatten();
            (
                ends.map(|end| document.rank(&end.device).unwrap()),
                link.medium,
                link.style,
                link.shape.unwrap_or(document.cabling().shape),
                link.speed
                    .or(speeds.min())
                    .filter(|_| is_read || says_speed(rank)),
                ends.map(|end| {
                    let name = one_line(&port(end)?.name);
                    (says_port(rank, end) && !name.is_empty()).then_some(name)
                }),
                ends.map(|end| {
                    let own = vlans(end)?;
                    if is_read {
                        return Some(own);
                    }
                    let (said, mode) = label.as_ref()?;
                    let is_said = *said == numbers(&own) && mode.is_none_or(|mode| mode == own.mode);
                    is_said.then(|| as_read(&own, *mode))
                }),
            )
        });
    let mut seen = HashSet::new();
    let named = document.vlans().iter().filter(|vlan| {
        legend && settings.vlans != VlanLabels::Hidden && !settings.compact && seen.insert(vlan.number)
    });
    Said {
        devices: devices.collect(),
        links: links.collect(),
        vlans: named
            .map(|vlan| (vlan.number, one_line(&vlan.name), vlan.color))
            .collect(),
    }
}

/// Un port où mènent deux câbles n'a qu'un réglage : ce que le premier en dit vaut pour l'autre. Rend aussi combien se contredisent : l'un
/// peut dire le mode que l'autre tait.
fn with_shared_ports(mut said: Said) -> (Said, usize) {
    let mut known: HashMap<_, PortVlans> = HashMap::new();
    let mut odd = 0;
    for (ends, .., ports, vlans) in &said.links {
        for side in 0..2 {
            if let (Some(port), Some(vlans)) = (&ports[side], &vlans[side]) {
                let first = known
                    .entry((ends[side], port.clone()))
                    .or_insert_with(|| vlans.clone());
                odd += usize::from(first != vlans);
            }
        }
    }
    for (ends, .., ports, vlans) in &mut said.links {
        for side in 0..2 {
            if let Some(port) = ports[side].clone() {
                vlans[side] = known.get(&(ends[side], port)).cloned();
            }
        }
    }
    (said, odd)
}

/// Chaque VLAN, chaque mode et chaque débit écrits avec un câble sont dans une étiquette du plan, entre les deux mêmes équipements.
fn check_said(name: &str, document: &Document, text: &str) {
    let layout = kyf_layout::layout(document);
    let pair = |ends: [&str; 2]| {
        let mut ends = ends.map(str::to_owned);
        ends.sort();
        ends
    };
    let mut labels: HashMap<[String; 2], Vec<String>> = HashMap::new();
    for (cable, own) in layout
        .cables
        .iter()
        .zip(kyf_layout::cable_labels(document, &layout))
    {
        let link = &document.links()[cable.link];
        let ends = [&link.a, &link.b].map(|end| format!("d{}", document.rank(&end.device).unwrap() + 1));
        let ends = pair([&ends[0], &ends[1]]);
        let ports = own.ports.into_iter().flatten().flat_map(|label| label.lines);
        let lines = own.vlan.map(|label| label.line(false)).into_iter().chain(ports);
        labels.entry(ends).or_default().extend(lines);
    }
    let xml = roxmltree::Document::parse(text).unwrap();
    for object in xml.descendants() {
        if object.attribute("debit").is_some() {
            let cell = object.first_element_child().unwrap();
            let ends = pair(["source", "target"].map(|key| cell.attribute(key).unwrap()));
            assert!(labels[&ends].iter().any(|line| line.contains('·')), "{name}");
        }
        for vlans in ["vlanA", "vlanB"].iter().filter_map(|key| object.attribute(*key)) {
            let cell = object.first_element_child().unwrap();
            let ends = pair(["source", "target"].map(|key| cell.attribute(key).unwrap()));
            // « Trunk 10,20 natif 99 » se dit « Trunk · U 99 · T 10,20 » sur le plan, « VLAN 10 » de même, et « Access 10 », « Access · U 10 ».
            let (mode, own) = vlans.split_once(' ').unwrap_or((vlans, ""));
            let (tagged, untagged) = match own.split_once("natif ") {
                Some((tagged, untagged)) => (tagged.trim(), untagged),
                None if ["Access", "VLAN"].contains(&mode) => ("", own),
                None => (own, ""),
            };
            let word = |start: &str, text: &str| (!text.is_empty()).then(|| format!("{start} {text}"));
            let is_silent = ["tagged", "VLAN"].contains(&mode);
            let parts = [
                (!is_silent).then(|| mode.to_owned()),
                word(if mode == "VLAN" { "VLAN" } else { "U" }, untagged),
                word("T", tagged),
            ];
            let said = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let is_said = |label: &String| label.trim_end_matches(",…").ends_with(&said);
            assert!(
                labels[&ends].iter().any(is_said),
                "{name} : {vlans}, {:?}",
                labels[&ends]
            );
        }
    }
}

/// Écrit, relit, compare. Rend ce qui a été écrit.
fn check(name: &str, document: &Document, options: &Options) -> Export {
    let export = export(document, options);
    check_syntax(name, &export.text);
    check_said(name, document, &export.text);
    check_read(
        name,
        document,
        options,
        &export.report,
        &read_back(&export.text),
        false,
    );
    export
}

/// Compare le schéma au même, relu. `is_moved` : seul l'écart entre les équipements compte, une page de Visio commence où elle veut.
pub(crate) fn check_read(
    name: &str,
    document: &Document,
    options: &Options,
    report: &Report,
    page: &drawio::OnePage,
    is_moved: bool,
) {
    let shown = page.document.clone().with_labels(all_labels());
    let (mut before, mut after) = (said(document, options.legend, false), said(&shown, true, true));
    if let (true, Some(from), Some(to)) = (is_moved, before.devices.first(), after.devices.first()) {
        let shift = [0, 1].map(|axis| from.3[axis] - to.3[axis]);
        for device in before.devices.iter_mut().chain(&mut after.devices) {
            device.3 = device.3.map(|value| (value * 100.0).round() / 100.0);
        }
        for device in &mut after.devices {
            for (value, shift) in device.3.iter_mut().zip(shift) {
                *value = ((*value + shift) * 100.0).round() / 100.0;
            }
        }
    }
    let shown = report.shown;
    let vlans = before.links.iter().flat_map(|link| link.6.iter().flatten());
    assert_eq!(shown.port_vlans, vlans.count());
    let (before, odd) = with_shared_ports(before);
    for (before, after) in before.devices.iter().zip(&after.devices) {
        assert_eq!(before, after, "{name}");
    }
    for (rank, (before, after)) in before.links.iter().zip(&after.links).enumerate() {
        assert_eq!(before, after, "{name}, câble {rank}");
    }
    assert_eq!(before, after, "{name}");

    // Rien n'est supposé : la seule chose que la lecture laisse est la couleur des câbles et ce qui répète un câble.
    let sure = [
        drawio::Reason::CableColor,
        drawio::Reason::KyfrevExtra,
        drawio::Reason::SharedPort,
        drawio::Reason::ShortenedRoute,
        drawio::Reason::UnnamedDevice,
    ];
    let arcs = kyf_layout::layout(document).write(document, &kyf_layout::Texts::of(document));
    let arcs = arcs.scene.relations.len();
    assert_eq!(page.report.count(drawio::Reason::Relation), arcs, "{name}");
    for note in page.report.notes() {
        // Ses données se citent avec elle.
        if arcs > 0 && [drawio::Reason::Relation, drawio::Reason::Properties].contains(&note.reason) {
            continue;
        }
        let is_odd = note.reason == drawio::Reason::CableText && note.count == odd;
        // Une zone ne se relit pas encore de draw.io ni de Visio : chacune se dit.
        let is_zone = note.reason == drawio::Reason::Zone && note.count == document.areas().len();
        // Un texte ou une note non plus.
        let notes = document.notes().iter().filter(|own| kyf_layout::is_drawn(own));
        let is_text = note.reason == drawio::Reason::FreeText && note.count == notes.count();
        assert!(
            is_odd || is_zone || is_text || sure.contains(&note.reason),
            "{name} : {note:?}"
        );
    }
    assert_eq!(shown.devices, before.devices.len());
    assert_eq!(shown.links, before.links.len());
    assert_eq!(shown.vlans, before.vlans.len());
    let addresses = before.devices.iter().filter(|device| device.2.is_some());
    assert_eq!(shown.addresses, addresses.count());
    let ports = before.links.iter().flat_map(|link| link.5.iter().flatten());
    assert_eq!(shown.ports, ports.count());
}

/// Ce que draw.io exige, et ce qui le ferait mal lire.
pub(crate) fn check_syntax(name: &str, text: &str) {
    let xml = roxmltree::Document::parse(text).unwrap_or_else(|error| panic!("{name} : {error}"));
    let file = xml.root_element();
    assert_eq!(file.tag_name().name(), "mxfile");
    for diagram in file.children().filter(roxmltree::Node::is_element) {
        assert!(diagram.has_tag_name("diagram"));
        check_diagram(name, diagram);
    }
}

fn check_diagram(name: &str, diagram: roxmltree::Node) {
    let path = ["mxGraphModel", "root"];
    let root = path.iter().fold(diagram, |node, wanted| {
        let children: Vec<_> = node.children().filter(roxmltree::Node::is_element).collect();
        assert_eq!(children.len(), 1, "{name}");
        assert_eq!(children[0].tag_name().name(), *wanted);
        children[0]
    });
    let mut known: HashMap<&str, bool> = HashMap::new();
    let mut ends = Vec::new();
    for (rank, node) in root.children().filter(roxmltree::Node::is_element).enumerate() {
        let (id, cell) = if node.has_tag_name("mxCell") {
            // Le calque des relations, s'il y en a, vient avant celui du reste ; celui des zones, avant lui.
            let id = node.attribute("id").unwrap();
            let layers = ["0", "zones", "relations", "1"];
            let at = |own: &str| layers.iter().position(|layer| *layer == own);
            let is_first = at(id).is_some()
                && known
                    .keys()
                    .all(|known| at(known) < at(id) || at(known).is_none());
            assert!(is_first, "seuls la racine et les calques n'ont pas de données");
            (id, node)
        } else {
            assert!(node.has_tag_name("object") && node.attribute("label").is_some());
            let cell = node.first_element_child().unwrap();
            assert!(cell.has_tag_name("mxCell") && cell.attribute("id").is_none());
            (node.attribute("id").unwrap(), cell)
        };
        // Un parent est toujours écrit avant : draw.io n'attend pas la suite.
        if rank > 0 {
            assert!(
                known.contains_key(cell.attribute("parent").unwrap()),
                "{name}, {id}"
            );
        }
        let is_edge = cell.attribute("edge") == Some("1");
        assert!(known.insert(id, is_edge).is_none(), "{name}, {id} en double");
        if node.has_tag_name("mxCell") {
            continue;
        }
        assert!(is_edge != (cell.attribute("vertex") == Some("1")));
        ends.extend(
            [cell.attribute("source"), cell.attribute("target")]
                .into_iter()
                .flatten(),
        );
        let style = cell.attribute("style").unwrap();
        assert!(style.ends_with(';') && !style.contains(";;"));
        let mut keys = HashSet::new();
        for part in style.split_terminator(';') {
            assert!(
                !part.is_empty() && !part.contains(['<', '"', ' ']) || part.starts_with("dashPattern="),
                "{part}"
            );
            let key = part.split('=').next().unwrap();
            assert!(keys.insert(key), "{name}, {id} : {key} en double");
        }
        let geometry = cell.first_element_child().unwrap();
        assert_eq!(geometry.attribute("as"), Some("geometry"));
        for node in geometry.descendants().filter(roxmltree::Node::is_element) {
            for key in ["x", "y", "width", "height"] {
                let value = node.attribute(key).map(|value| value.parse::<f64>());
                assert!(
                    value.is_none_or(|value| value.is_ok_and(f64::is_finite)),
                    "{name}, {id}"
                );
            }
        }
    }
    for end in ends {
        assert_eq!(known.get(end), Some(&false), "{name} : {end}");
    }
}

#[test]
fn les_exemples_et_les_modeles_se_relisent() {
    for (name, document) in samples() {
        for theme in [Theme::Light, Theme::Dark, Theme::Contrast] {
            let options = Options {
                theme,
                ..Options::default()
            };
            check(&name, &document, &options);
        }
        check(
            &name,
            &document,
            &Options {
                legend: false,
                ..Options::default()
            },
        );
    }
}

/// Ce que le plan écrit, texte par texte.
pub(crate) fn written_texts(document: &Document) -> Vec<String> {
    let layout = kyf_layout::layout(document);
    let labels = kyf_layout::cable_labels(document, &layout);
    let ports = labels.iter().flat_map(|labels| labels.ports.iter().flatten());
    let lines = ports.flat_map(|label| label.lines.iter().cloned());
    let vlans = labels.iter().filter_map(|labels| labels.vlan.as_ref());
    lines.chain(vlans.map(|vlan| vlan.line(false))).collect()
}

/// Le siège cache ses ports : relu, il ne les invente pas, et le réécrire n'en ajoute pas.
#[test]
fn le_siege_relu_n_a_pas_de_ports_sans_nom_sur_le_plan() {
    let said = |document: &Document| written_texts(document).into_iter().collect::<HashSet<_>>();
    let siege = sample(0);
    let export = export(&siege, &Options::default());
    let document = read_back(&export.text).document;
    let ports = document.devices().iter().flat_map(|device| &device.interfaces);
    assert!(ports.filter(|port| port.name.is_empty()).count() > 10);
    let texts = said(&document);
    assert!(
        !texts.is_empty() && !texts.iter().any(|text| text.contains('?')),
        "{texts:?}"
    );

    let again = super::write(&document, &kyf_layout::layout(&document), &Options::default()).unwrap();
    let body = again
        .text
        .split_once("?>")
        .map_or(again.text.as_str(), |(_, body)| body);
    assert!(!body.contains('?'), "{body}");
    assert_eq!(said(&read_back(&again.text).document), texts);
}

#[test]
fn un_dessin_draw_io_repris_se_reecrit() {
    for source in [
        include_str!("../../../../testdata/drawio/siege.drawio"),
        include_str!("../../../../testdata/drawio/siege-compresse.drawio"),
        include_str!("../../../../testdata/drawio/rectangles.xml"),
    ] {
        for page in drawio::read(source.as_bytes()).unwrap().split() {
            let document = page.document.with_labels(all_labels());
            check(&page.name, &document, &Options::default());
        }
    }
}

#[test]
fn des_schemas_au_hasard_se_relisent() {
    let mut random = Random::new(9);
    let (mut links, mut ports, mut vlans) = (0, 0, 0);
    for round in 0..600 {
        let document = random.document();
        let shown = check(&format!("tour {round}"), &document, &Options::default())
            .report
            .shown;
        links += shown.links;
        ports += shown.ports;
        vlans += shown.port_vlans;
    }
    assert!(
        links > 3_000 && ports > 1_000 && vlans > 500,
        "{links} {ports} {vlans}"
    );
}

/// Les points où passe chaque trait dans draw.io, bouts compris, d'après le seul fichier.
fn drawn_routes(text: &str) -> Vec<(String, Vec<Point>)> {
    let xml = roxmltree::Document::parse(text).unwrap();
    let number = |node: roxmltree::Node, key: &str| node.attribute(key).unwrap().parse::<f64>().unwrap();
    let cells = || xml.descendants().filter(|node| node.has_tag_name("mxCell"));
    let id = |cell: roxmltree::Node| {
        cell.parent()
            .and_then(|own| own.attribute("id"))
            .unwrap_or_default()
            .to_owned()
    };
    let squares: HashMap<String, [f64; 4]> = cells()
        .filter(|cell| id(*cell).starts_with('d'))
        .map(|cell| {
            let geometry = cell.first_element_child().unwrap();
            (
                id(cell),
                ["x", "y", "width", "height"].map(|key| number(geometry, key)),
            )
        })
        .collect();
    let edges = cells().filter(|cell| cell.attribute("edge") == Some("1"));
    edges
        .map(|cell| {
            let style: HashMap<&str, &str> = cell
                .attribute("style")
                .unwrap()
                .split(';')
                .filter_map(|part| part.split_once('='))
                .collect();
            let end = |role: &str, key: &str| {
                let [x, y, width, height] = squares[cell.attribute(role).unwrap()];
                let share = |axis: &str| style[format!("{key}{axis}").as_str()].parse::<f64>().unwrap();
                Point::new(x + share("X") * width, y + share("Y") * height)
            };
            let inner = cell.descendants().filter(|node| node.has_tag_name("mxPoint"));
            let inner = inner.map(|node| Point::new(number(node, "x"), number(node, "y")));
            let route = std::iter::once(end("source", "exit")).chain(inner);
            (id(cell), route.chain([end("target", "entry")]).collect())
        })
        .collect()
}

fn distance_to(route: &[Point], point: Point) -> f64 {
    let gap = |a: Point, b: Point| (b.x - a.x).hypot(b.y - a.y);
    let to = |a: Point, b: Point| {
        let own = gap(a, b).powi(2);
        let dot = (point.x - a.x) * (b.x - a.x) + (point.y - a.y) * (b.y - a.y);
        let share = if own > 0.0 {
            (dot / own).clamp(0.0, 1.0)
        } else {
            0.0
        };
        gap(
            Point::new(a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share),
            point,
        )
    };
    route
        .windows(2)
        .map(|pair| to(pair[0], pair[1]))
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn chaque_trait_passe_ou_il_passe_a_l_ecran() {
    let mut random = Random::new(4);
    let documents: Vec<Document> = samples()
        .map(|(_, document)| document)
        .chain((0..200).map(|_| random.document()))
        .collect();
    let (mut exact, mut curves) = (0, 0);
    for document in &documents {
        let layout = kyf_layout::layout(document);
        let export = write(document, &layout, &Options::default()).unwrap();
        let mut drawn: HashMap<String, Vec<Point>> = drawn_routes(&export.text).into_iter().collect();
        for cable in &layout.cables {
            for (rank, line) in cable.lines().iter().enumerate() {
                let id = match rank {
                    0 => format!("c{}", cable.link + 1),
                    _ => format!("c{}-brin-{}", cable.link + 1, rank + 1),
                };
                let Some(route) = drawn.remove(&id) else {
                    let link = &document.links()[cable.link];
                    assert!(link.a.device == link.b.device && link.waypoints.is_empty());
                    continue;
                };
                // Au centième pour les bouts, qui sont des parts d'un carré.
                let is_near = |a: &Point, b: &Point| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01;
                assert!(is_near(&route[0], &line[0]) && is_near(route.last().unwrap(), line.last().unwrap()));
                if cable.shape == CableShape::Curved {
                    // Les points gardés sont sur la courbe.
                    curves += 1;
                    assert!(route.iter().all(|point| distance_to(line, *point) < 0.01));
                } else {
                    exact += 1;
                    assert_eq!(route.len(), line.len());
                    assert!(route.iter().zip(line).all(|(a, b)| is_near(a, b)));
                }
            }
        }
        assert!(drawn.is_empty());
    }
    assert!(exact > 1_000 && curves > 200, "{exact} {curves}");
}

/// Chaque étiquette est où l'écran la met, si draw.io la place comme il le dit.
#[test]
fn les_etiquettes_de_ports_et_de_vlan_sont_a_leur_place() {
    let document = sample(5).with_labels(all_labels());
    let export = export(&document, &Options::default());
    let drawing = kyf_layout::layout(&document).write(&document, &Texts::of(&document));
    let labels = drawing
        .labels
        .placed()
        .filter(|(speaker, label)| !matches!(speaker, kyf_layout::Speaker::Device(_)) && label.shows(1.5));
    let mut expected: Vec<(String, Point)> = labels
        .map(|(_, label)| {
            let lines: Vec<&str> = label.lines.iter().map(kyf_scene::label::Line::text).collect();
            (lines.join("<br>"), label.area(1.5).center())
        })
        .collect();
    let routes: HashMap<String, Vec<Point>> = drawn_routes(&export.text).into_iter().collect();
    let xml = roxmltree::Document::parse(&export.text).unwrap();
    let mut texts: HashMap<String, Vec<String>> = HashMap::new();
    for label in xml
        .descendants()
        .filter(|node| node.attribute("decor") == Some("etiquette"))
    {
        let cell = label.first_element_child().unwrap();
        let geometry = cell.first_element_child().unwrap();
        let offset = geometry.first_element_child().unwrap();
        let number = |node: roxmltree::Node, key| node.attribute(key).unwrap().parse::<f64>().unwrap();
        let route = &routes[cell.attribute("parent").unwrap()];
        // Le même calcul que draw.io : une distance le long du trait, arrondie, puis un écart.
        let length: f64 = route
            .windows(2)
            .map(|p| (p[1].x - p[0].x).hypot(p[1].y - p[0].y))
            .sum();
        let mut left = ((number(geometry, "x") / 2.0 + 0.5) * length).round();
        let mut place = route[0];
        for pair in route.windows(2) {
            let own = (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
            let share = (left / own).min(1.0);
            place = Point::new(
                pair[0].x + (pair[1].x - pair[0].x) * share,
                pair[0].y + (pair[1].y - pair[0].y) * share,
            );
            if left <= own {
                break;
            }
            left -= own;
        }
        let center = Point::new(place.x + number(offset, "x"), place.y + number(offset, "y"));
        let text = label.attribute("label").unwrap();
        let is_there = |place: &(String, Point)| {
            place.0 == text && (place.1.x - center.x).abs() < 0.05 && (place.1.y - center.y).abs() < 0.05
        };
        let found = expected.iter().position(is_there);
        expected.remove(found.unwrap_or_else(|| panic!("{text} n'est pas en {center:?}")));
        texts
            .entry(cell.attribute("parent").unwrap().to_owned())
            .or_default()
            .push(text.to_owned());
    }
    let written: usize = texts.values().map(Vec::len).sum();
    assert!(expected.is_empty(), "{expected:?}");
    assert!(written > 20, "{written}");
    // Le port écrit à un bout est bien celui du câble.
    let ports: HashSet<String> = document
        .devices()
        .iter()
        .flat_map(|device| &device.interfaces)
        .map(|port| port.name.clone())
        .collect();
    assert!(
        texts
            .values()
            .flatten()
            .any(|text| ports.iter().any(|port| text.starts_with(port)))
    );
}

#[test]
fn les_couleurs_suivent_le_theme() {
    let document = sample(0).with_labels(all_labels());
    let text = |theme| {
        export(
            &document,
            &Options {
                theme,
                ..Options::default()
            },
        )
        .text
    };
    let (light, dark) = (text(Theme::Light), text(Theme::Dark));
    for (text, theme) in [(&light, Theme::Light), (&dark, Theme::Dark)] {
        let [red, green, blue] = theme.color(kyf_scene::Token::Plan);
        assert!(text.contains(&format!("background=\"#{red:02x}{green:02x}{blue:02x}\"")));
    }
    assert_ne!(light, dark);
    // Seules les couleurs changent.
    let without = |text: &str| -> String {
        let parts = text.split('#').enumerate();
        parts
            .map(|(rank, part)| {
                if rank == 0 {
                    part
                } else {
                    part.get(6..).unwrap_or(part)
                }
            })
            .collect()
    };
    assert_eq!(without(&light), without(&dark));
}

#[test]
fn chaque_support_a_un_mot_que_la_lecture_connait() {
    for medium in random::MEDIA {
        assert_eq!(kyfrev::known_medium(medium_word(medium)), Some(medium));
    }
}

pub(crate) fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

pub(crate) fn at(x: f64) -> Position {
    Position { x, y: 0.0 }
}

#[test]
fn ce_qui_ne_passe_pas_est_dit() {
    let mut a = Device::new(id("a"), "inconnu", "A", at(0.0));
    a.locked = true;
    let mut port = Interface::new(id("p"), "Gi1");
    port.role = Some(PortRole::Uplink);
    port.address = Some("10.0.0.1".to_owned());
    let mut twin = Interface::new(id("q"), "gi1");
    twin.kind = PortKind::Radio;
    a.interfaces = vec![port, twin, Interface::new(id("r"), "Gi3")];
    let b = Device::new(id("b"), "switch", "B", at(400.0));
    let plug = |port: &str| End {
        device: id("a"),
        interface: Some(id(port)),
    };
    let mut angled = Link::new(id("2"), plug("q"), id("b"), Medium::Copper);
    angled.shape = Some(CableShape::Curved);
    let links = vec![
        Link::new(id("1"), plug("p"), id("b"), Medium::Copper),
        angled,
        Link::new(id("3"), id("b"), id("b"), Medium::Copper),
    ];
    let vlan = |key: &str| Vlan {
        id: id(key),
        number: VlanId::MIN,
        name: key.to_owned(),
        color: None,
        details: None,
    };
    let document = Document::new("T", vec![a, b], links)
        .unwrap()
        .with_aggregates(vec![Aggregate::new(
            id("g"),
            id("a"),
            "Po1",
            vec![id("p"), id("q")],
        )])
        .unwrap()
        .with_vlans(vec![vlan("v"), vlan("w")])
        .unwrap();
    let report = export(&document, &Options::default()).report;
    // Rien n'est dit de sa négociation : rien ne s'en perd.
    assert_eq!(report.count(Loss::Negotiation), 0);
    for lacp in [Lacp::Active, Lacp::Passive, Lacp::Static] {
        let mut groups = document.aggregates().to_vec();
        groups[0].lacp = Some(lacp);
        let told = document.clone().with_aggregates(groups).unwrap();
        let told = export(&told, &Options::default()).report;
        assert_eq!(told.count(Loss::Negotiation), 1, "{lacp:?}");
    }
    for loss in [
        Loss::UnknownKind,
        Loss::Lock,
        Loss::PortAddress,
        Loss::SparePort,
        Loss::TwinPort,
        Loss::Aggregate,
        Loss::LoopCable,
        Loss::FixedRoute,
        Loss::Vlan,
    ] {
        assert_eq!(report.count(loss), 1, "{loss:?} : {report:?}");
    }
    assert_eq!(report.count(Loss::PortDetail), 2);
    // Sans légende, aucun VLAN n'a le numéro d'un autre : le plan les tait, et c'est ce qui se dit.
    for (vlans, compact) in [(VlanLabels::All, true), (VlanLabels::Hidden, false)] {
        let quiet = document.clone().with_labels(LabelSettings {
            vlans,
            compact,
            ..LabelSettings::default()
        });
        let report = export(&quiet, &Options::default()).report;
        assert_eq!((report.count(Loss::Vlan), report.count(Loss::VlanOff)), (0, 2));
    }
    let hidden = document.with_labels(LabelSettings {
        ports: false,
        addresses: false,
        ..LabelSettings::default()
    });
    let report = export(&hidden, &Options::default()).report;
    assert_eq!(
        (report.count(Loss::AddressOff), report.count(Loss::PortOff)),
        (1, 2)
    );
}

/// Deux ports en trunk qui ne disent pas la même chose : le plan n'écrit que les VLAN du premier.
#[test]
fn un_vlan_que_le_plan_ne_montre_pas_n_est_pas_dans_le_fichier() {
    let device = |rank: usize, tagged: &str| {
        let mut port = Interface::new(id("p"), "Gi1");
        port.vlans = Some(PortVlans {
            mode: PortMode::Trunk,
            untagged: None,
            tagged: VlanList::parse(tagged),
            voice: None,
        });
        let mut device = Device::new(
            id(&format!("d{rank}")),
            "switch",
            format!("SW-{rank}"),
            at(rank as f64 * 600.0),
        );
        device.interfaces = vec![port];
        device
    };
    let end = |rank: usize| End {
        device: id(&format!("d{rank}")),
        interface: Some(id("p")),
    };
    let link = Link::new(id("c"), end(0), end(1), Medium::Copper);
    for vlans in [VlanLabels::Modes, VlanLabels::All] {
        for (second, is_shown) in [("10,666", false), ("10,20", true)] {
            let devices = vec![device(0, "10,20"), device(1, second)];
            let document = Document::new("T", devices, vec![link.clone()]).unwrap();
            let document = document.with_labels(LabelSettings {
                vlans,
                ..all_labels()
            });
            let export = check("deux trunks", &document, &Options::default());
            assert!(!export.text.contains("666"));
            assert!(export.text.contains("vlanA=\"Trunk 10,20\""));
            assert_eq!(export.text.contains("vlanB"), is_shown);
            assert_eq!(export.report.count(Loss::VlanOff), usize::from(!is_shown));
        }
    }
}

/// Deux équipements, et autant de câbles que de paires de ports.
fn wired(ports: &[[Interface; 2]], labels: LabelSettings) -> Document {
    let devices = [0, 1].map(|side| {
        let mut device = Device::new(
            id(&format!("d{side}")),
            "switch",
            format!("SW-{side}"),
            at(side as f64 * 600.0),
        );
        device.interfaces = ports.iter().map(|two| two[side].clone()).collect();
        device
    });
    let links = ports.iter().enumerate().map(|(rank, two)| {
        let [a, b] = [0, 1].map(|side| End {
            device: id(&format!("d{side}")),
            interface: Some(two[side].id.clone()),
        });
        Link::new(id(&format!("c{rank}")), a, b, Medium::Copper)
    });
    Document::new("T", devices.to_vec(), links.collect())
        .unwrap()
        .with_labels(labels)
}

fn port_with(rank: usize, mode: PortMode, untagged: Option<u16>, tagged: &str) -> Interface {
    let mut port = Interface::new(id(&format!("p{rank}")), format!("Gi1/0/{rank}"));
    port.speed = Speed::from_mbits(10_000);
    port.vlans = Some(PortVlans {
        mode,
        untagged: untagged.and_then(VlanId::new),
        tagged: VlanList::parse(tagged),
        voice: None,
    });
    port
}

/// Le débit d'un agrégat, ou de câbles parallèles, n'est écrit que si « Débit des faisceaux » est allumé.
#[test]
fn le_debit_d_un_faisceau_eteint_n_est_pas_dans_le_fichier() {
    let port = |rank| port_with(rank, PortMode::Access, Some(10), "");
    let ports = [1, 2].map(|rank| [port(rank), port(rank)]);
    let group = Aggregate::new(id("g"), id("d0"), "Po1", vec![id("p1"), id("p2")]);
    for is_grouped in [false, true] {
        for bundle_speeds in [false, true] {
            let labels = LabelSettings {
                bundle_speeds,
                ..all_labels()
            };
            let groups = if is_grouped {
                vec![group.clone()]
            } else {
                Vec::new()
            };
            let document = wired(&ports, labels).with_aggregates(groups).unwrap();
            let export = check("faisceau", &document, &Options::default());
            assert_eq!(export.text.contains("debit="), bundle_speeds);
            let off = if bundle_speeds { 0 } else { 2 };
            assert_eq!(export.report.count(Loss::SpeedOff), off);
        }
    }
    // Un câble seul dit toujours le sien.
    let export = check("seul", &wired(&ports[..1], all_labels()), &Options::default());
    assert!(export.text.contains("debit=\"10000 Mb/s\""));
}

/// Deux bouts qui ne s'accordent pas : l'étiquette dit les VLAN, pas le mode.
#[test]
fn un_mode_que_le_plan_ne_dit_pas_n_est_pas_dans_le_fichier() {
    let silent = |mode, untagged, tagged| {
        let ports = [
            port_with(1, mode, untagged, tagged),
            Interface::new(id("p1"), "eth0"),
        ];
        let export = check("sans mode", &wired(&[ports], all_labels()), &Options::default());
        for word in ["Trunk", "Hybride", "Access"] {
            assert!(!export.text.contains(word), "{word}");
        }
        assert_eq!(export.report.count(Loss::ModeOff), 1);
        export.text
    };
    assert!(silent(PortMode::Hybrid, Some(10), "20,30").contains("vlanA=\"tagged 20,30 natif 10\""));
    assert!(silent(PortMode::Trunk, None, "20,30").contains("vlanA=\"tagged 20,30\""));
    assert!(silent(PortMode::Trunk, Some(10), "").contains("vlanA=\"VLAN 10\""));
    let both = [1, 1].map(|rank| port_with(rank, PortMode::Trunk, None, "20,30"));
    let export = check("deux trunks", &wired(&[both], all_labels()), &Options::default());
    assert!(export.text.contains("vlanB=\"Trunk 20,30\""));
    assert_eq!(export.report.count(Loss::ModeOff), 0);
}

/// Une liste trop longue pour son étiquette s'écrit coupée au même endroit.
#[test]
fn une_liste_de_vlan_coupee_reste_coupee() {
    let both = [1, 1].map(|rank| port_with(rank, PortMode::Trunk, Some(99), "10,20,30,40,50,60,666,777"));
    let export = check("liste", &wired(&[both], all_labels()), &Options::default());
    assert!(export.text.contains("Trunk · U 99 · T 10,20,30,40,…"));
    assert!(export.text.contains("vlanA=\"Trunk 10,20,30,40 natif 99\""));
    assert!(!export.text.contains("666") && !export.text.contains("50,60"));
    // Une fois à chaque bout.
    assert_eq!(export.report.count(Loss::VlanOff), 2);
}

/// Un fichier que la lecture refuserait ne s'écrit pas.
#[test]
fn un_fichier_trop_gros_est_refuse() {
    let devices = (0..20_000).map(|rank| {
        let place = Position {
            x: f64::from(rank % 200) * 150.0,
            y: f64::from(rank / 200) * 150.0,
        };
        let mut device = Device::new(
            id(&format!("d{rank}")),
            "panneau-brassage",
            format!("{}{rank}", "&\"".repeat(40)),
            place,
        );
        device.interfaces = vec![Interface::new(id("p"), "\"&<>".repeat(20))];
        device
    });
    let end = |rank: usize| End {
        device: id(&format!("d{rank}")),
        interface: Some(id("p")),
    };
    let links = (1..20_000).map(|rank| {
        Link::new(
            id(&format!("c{rank}")),
            end(rank - 1),
            end(rank),
            Medium::SingleModeFiber,
        )
    });
    let document = Document::new("Lourd", devices.collect(), links.collect()).unwrap();
    let layout = kyf_layout::layout(&document);
    let written = write(&document, &layout, &Options::default());
    assert_eq!(written.map(|export| export.text.len()), Err(WriteError::TooLarge));
}

#[test]
fn un_schema_vide_s_ecrit() {
    let empty = Document::new("", Vec::new(), Vec::new()).unwrap();
    let export = check("vide", &empty, &Options::default());
    assert_eq!(export.report, Report::default());
    assert!(export.text.contains("name=\"Page-1\""));
}

#[test]
fn vingt_mille_equipements_restent_lisibles() {
    let devices = (0..20_000).map(|rank| {
        let place = Position {
            x: f64::from(rank % 200) * 150.0,
            y: f64::from(rank / 200) * 150.0,
        };
        Device::new(
            id(&format!("d{rank}")),
            "panneau-brassage",
            format!("SW-{rank}"),
            place,
        )
    });
    let links = (1..20_000).map(|rank| {
        let ends = [rank - 1, rank].map(|rank| id(&format!("d{rank}")));
        let [a, b] = ends;
        Link::new(id(&format!("c{rank}")), a, b, Medium::SingleModeFiber)
    });
    let document = Document::new("Grand", devices.collect(), links.collect()).unwrap();
    let layout = kyf_layout::layout(&document);
    let start = std::time::Instant::now();
    let export = write(&document, &layout, &Options::default()).unwrap();
    println!("{:?}, {} Mo", start.elapsed(), export.text.len() / 1_000_000);
    assert!(export.text.len() < drawio::MAX_BYTES);
    assert_eq!(export.report.count(Loss::PlainIcon), 20_000);
    let page = read_back(&export.text);
    assert_eq!(
        (page.report.taken.devices, page.report.taken.links),
        (20_000, 19_999)
    );
    assert!(
        page.document
            .devices()
            .iter()
            .all(|device| &*device.kind == "panneau-brassage")
    );
}
