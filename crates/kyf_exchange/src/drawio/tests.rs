mod hostile;

use super::*;
use kyf_model::{AreaShape, CableShape, DeviceSize, LineStyle, Medium, PortMode, Position};

const SIEGE: &str = include_str!("../../../../testdata/drawio/siege.drawio");
const PACKED: &str = include_str!("../../../../testdata/drawio/siege-compresse.drawio");
const BARE: &str = include_str!("../../../../testdata/drawio/rectangles.xml");

/// Des styles courants.
const SWITCH: &str = "shape=mxgraph.cisco.switches.workgroup_switch;html=1;";
const ROUTER: &str = "shape=mxgraph.cisco.routers.router;html=1;";
const LINE: &str = "endArrow=none;html=1;";

fn escape(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    text.replace('"', "&quot;").replace('\n', "&#10;")
}

/// Une forme de 60 sur 60, sur le calque principal.
fn shape(id: &str, label: &str, style: &str, x: i32, y: i32) -> String {
    inside(id, "1", label, style, [x, y, 60, 60])
}

fn inside(id: &str, parent: &str, label: &str, style: &str, [x, y, width, height]: [i32; 4]) -> String {
    format!(
        r#"<mxCell id="{id}" value="{}" style="{style}" vertex="1" parent="{parent}"><mxGeometry x="{x}" y="{y}" width="{width}" height="{height}" as="geometry"/></mxCell>"#,
        escape(label)
    )
}

fn cable(id: &str, a: &str, b: &str, label: &str, style: &str) -> String {
    routed(id, a, b, label, style, "")
}

fn routed(id: &str, a: &str, b: &str, label: &str, style: &str, route: &str) -> String {
    let label = escape(label);
    format!(
        r#"<mxCell id="{id}" value="{label}" style="{style}" edge="1" parent="1" source="{a}" target="{b}"><mxGeometry relative="1" as="geometry">{route}</mxGeometry></mxCell>"#
    )
}

/// L'étiquette d'un câble, de −1 au départ à 1 à l'arrivée.
fn beside(id: &str, cable: &str, label: &str, x: f64) -> String {
    let label = escape(label);
    format!(
        r#"<mxCell id="{id}" value="{label}" style="edgeLabel;html=1;" vertex="1" connectable="0" parent="{cable}"><mxGeometry x="{x}" relative="1" as="geometry"/></mxCell>"#
    )
}

fn model(cells: &str) -> String {
    format!(r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>{cells}</root></mxGraphModel>"#)
}

fn page_of(cells: &[String]) -> OnePage {
    let import = read(model(&cells.concat()).as_bytes()).unwrap();
    assert_eq!(import.pages.len(), 1);
    import.split().remove(0)
}

fn code(text: &str) -> &'static str {
    read(text.as_bytes())
        .expect_err("le fichier devait être refusé")
        .code()
}

/// Un schéma en quelques lignes, pour le comparer d'un coup d'œil.
fn summary(page: &OnePage) -> Vec<String> {
    let document = &page.document;
    let port = |device: &kyf_model::Device, port: &kyf_model::Interface| {
        let vlans = port.vlans.as_ref().map(|vlans| {
            let tagged = vlans.tagged.as_ref().map(ToString::to_string).unwrap_or_default();
            let own = vlans.untagged.map_or(0, |own| own.number());
            format!(" {:?} {own} [{tagged}]", vlans.mode)
        });
        let address = port.address.as_deref().unwrap_or_default();
        format!(
            "{}:{}{address}{}",
            device.name,
            port.name,
            vlans.unwrap_or_default()
        )
    };
    let mut lines = Vec::new();
    for device in document.devices() {
        let address = device.address.as_deref().unwrap_or("-");
        lines.push(format!("{} {} {address}", device.kind, device.name));
    }
    for link in document.links() {
        let end = |end: &kyf_model::End| {
            let device = document.devices().iter().find(|device| device.id == end.device);
            let device = device.unwrap();
            match &end.interface {
                Some(id) => port(
                    device,
                    device.interfaces.iter().find(|port| port.id == *id).unwrap(),
                ),
                None => device.name.clone(),
            }
        };
        let speed = link.speed.map_or(0, |speed| speed.mbits());
        lines.push(format!(
            "{} -- {} {:?} {speed}",
            end(&link.a),
            end(&link.b),
            link.medium
        ));
    }
    for vlan in document.vlans() {
        lines.push(format!("VLAN {} {}", vlan.number.number(), vlan.name));
    }
    lines
}

/// Les raisons du compte rendu, et leur compte.
fn reasons(page: &OnePage) -> Vec<(Reason, usize)> {
    let notes = page.report.notes().iter();
    notes.map(|note| (note.reason, note.count)).collect()
}

fn texts(page: &OnePage, reason: Reason) -> Vec<&str> {
    let note = page.report.note(reason);
    let items = note.into_iter().flat_map(|note| &note.items);
    items.map(|item| item.text.as_str()).collect()
}

#[test]
fn le_siege_se_lit_en_deux_pages() {
    let import = read(SIEGE.as_bytes()).unwrap();
    let names: Vec<_> = import.pages.iter().map(|page| page.name.as_str()).collect();
    assert_eq!(names, ["Siège", "Étage 1"]);
    let pages = import.split();
    let [siege, floor] = pages.as_slice() else {
        unreachable!()
    };
    // Le schéma a plusieurs pages : aucune ne lui donne son nom.
    assert_eq!(import.document.title(), "");
    assert_eq!(
        summary(siege),
        [
            "internet Internet -",
            "pare-feu FW-LYR-1 192.0.2.1/30",
            "switch SW-LYR-1 10.20.0.2/24",
            "serveur SRV-LYR-1 10.20.0.10",
            "point-acces AP-LYR-1 -",
            "Internet -- FW-LYR-1:WAN Copper 0",
            "FW-LYR-1:Gi0/1 Trunk 0 [10,20] -- SW-LYR-1:Gi1/0/48 Trunk 0 [10,20] Copper 0",
            "SW-LYR-1 -- SRV-LYR-1 MultiModeFiber 10000",
            "SW-LYR-1:Gi1/0/12 Access 30 [] -- AP-LYR-1 Copper 0",
            // Nommés sur l'autre page : les VLAN sont ceux de tout le schéma.
            "VLAN 10 Bureautique",
            "VLAN 20 Voix",
        ]
    );
    assert!(import.pages[0].vlans.is_empty() && import.pages[1].vlans.len() == 2);
    assert_eq!(
        reasons(siege),
        [
            (Reason::LooseCable, 1),
            (Reason::Properties, 1),
            (Reason::GuessedFiber, 1),
            (Reason::Arrow, 1),
            (Reason::CableColor, 1),
        ]
    );
    // Le nom de la donnée, jamais sa valeur.
    assert_eq!(texts(siege, Reason::Properties), ["garantie"]);
    let [zone] = siege.document.areas() else {
        panic!("{:?}", siege.document.areas());
    };
    assert_eq!(zone.name, "Site de Lyrane");
    assert_eq!((siege.document.notes().len(), siege.report.taken.notes), (1, 1));
    // Le serveur est reconnu à un mot de son image, la borne à un mot de son nom.
    let unsure: Vec<_> = siege
        .report
        .unsure()
        .iter()
        .map(|shape| (&*shape.name, shape.kind))
        .collect();
    assert_eq!(
        unsure,
        [("server tower", "serveur"), ("rectangle", "point-acces")]
    );

    // Trois câbles à angle sur cinq : c'est la forme du schéma, et les autres gardent la leur.
    assert_eq!(siege.document.cabling().shape, CableShape::Angled);
    let shapes: Vec<_> = siege.document.links().iter().map(|link| link.shape).collect();
    assert_eq!(shapes, [Some(CableShape::Straight), None, None, None]);
    let fiber = &siege.document.links()[2];
    assert_eq!(fiber.style, Some(LineStyle::Dashed));
    // Les points d'un câble rangé dans la zone se comptent depuis elle.
    assert_eq!(fiber.waypoints, [Position { x: 130.0, y: 335.0 }]);
    assert_eq!(
        siege.document.devices()[1].position,
        Position { x: 302.0, y: 232.0 }
    );

    assert_eq!(
        summary(floor),
        [
            "switch SW-ETAGE -",
            "pc PC-12 -",
            "SW-ETAGE: Access 10 [] -- PC-12: Access 10 [] Copper 0",
            "VLAN 10 Bureautique",
            "VLAN 20 Voix",
        ]
    );
    assert_eq!(floor.document.links()[0].shape, Some(CableShape::Curved));
    assert_eq!(reasons(floor), []);

    let taken = import.taken();
    assert_eq!((taken.devices, taken.links, taken.vlans), (7, 5, 2));
    assert_eq!((taken.ports, taken.addresses, taken.port_vlans), (4, 3, 5));
    assert_eq!((taken.areas, taken.notes), (1, 2));
}

#[test]
fn une_page_compressee_donne_le_meme_schema() {
    let (clear, packed) = (read(SIEGE.as_bytes()).unwrap(), read(PACKED.as_bytes()).unwrap());
    for (clear, packed) in clear.split().iter().zip(&packed.split()) {
        assert_eq!(clear.name, packed.name);
        assert_eq!(clear.document, packed.document);
        assert_eq!(clear.report, packed.report);
    }
}

#[test]
fn des_rectangles_relies_sont_des_equipements_les_autres_un_dessin() {
    let import = read(BARE.as_bytes()).unwrap();
    let page = &import.split()[0];
    assert_eq!(page.name, "Page 1");
    assert_eq!(
        summary(page),
        [
            "routeur Routeur -",
            "generique Machine bleue -",
            "Routeur -- Machine bleue Copper 0"
        ]
    );
    assert_eq!(reasons(page), [(Reason::TouchingCable, 1), (Reason::Drawing, 1)]);
    let title = &page.report.note(Reason::Drawing).unwrap().items[0];
    assert_eq!(title.text, "Titre");
    assert_eq!(title.object, None);
    assert_eq!(title.area.unwrap().corner, Position { x: 300.0, y: 0.0 });
    let cable = &page.report.note(Reason::TouchingCable).unwrap().items[0];
    assert_eq!(cable.object.as_ref(), Some(&page.document.links()[0].id));
    assert_eq!(Reason::TouchingCable.level(), Level::Approximate);
    assert_eq!(Reason::Drawing.level(), Level::Left);
    let unsure = page.report.unsure();
    assert_eq!(unsure.len(), 2);
    assert_eq!(unsure[1].devices, [page.document.devices()[1].id.clone()]);
}

#[test]
fn chaque_bibliotheque_donne_un_type() {
    for (style, kind, is_sure) in [
        ("shape=mxgraph.cisco.routers.router;", "routeur", true),
        (
            "shape=mxgraph.cisco.switches.layer_3_switch;",
            "switch-coeur",
            true,
        ),
        (
            "shape=mxgraph.cisco.wireless.wireless_lan_controller;",
            "controleur-wifi",
            true,
        ),
        ("shape=mxgraph.cisco19.rect;prIcon=asa_5500;", "pare-feu", true),
        (
            "shape=mxgraph.cisco_safe.architecture.firewall;",
            "pare-feu",
            false,
        ),
        ("shape=mxgraph.networks.switch;", "switch", true),
        ("shape=mxgraph.networks.ups_enterprise;", "onduleur", true),
        ("shape=mxgraph.office.servers.file_server;", "serveur", false),
        (
            "shape=mxgraph.rack.cisco.cisco_nexus_9500;",
            "switch-coeur",
            false,
        ),
        (
            "shape=mxgraph.aws4.resourceIcon;resIcon=mxgraph.aws4.vpn_gateway;",
            "passerelle-vpn",
            true,
        ),
        (
            "shape=mxgraph.aws4.resourceIcon;resIcon=mxgraph.aws4.lambda;",
            "generique",
            false,
        ),
        ("shape=mxgraph.azure.virtual_machine;", "machine-virtuelle", true),
        (
            "shape=image;image=img/lib/azure2/networking/Firewalls.svg;",
            "pare-feu",
            false,
        ),
        (
            "shape=image;image=img/lib/azure2/databases/SQL_Database.svg;",
            "generique",
            false,
        ),
        (
            "image;image=img/lib/clip_art/computers/Laptop_128x128.png;",
            "portable",
            true,
        ),
        ("ellipse;shape=cloud;", "cloud", true),
    ] {
        let page = page_of(&[shape("a", "Un nom", style, 0, 0)]);
        let devices = page.document.devices();
        assert_eq!(devices.len(), 1, "{style}");
        assert_eq!(&*devices[0].kind, kind, "{style}");
        let is_doubtful = page.report.unsure().iter().any(|shape| shape.kind == kind);
        assert_eq!(!is_doubtful, is_sure, "{style}");
    }
    for (style, reason) in [
        ("shape=mxgraph.flowchart.internal_storage;", Reason::Drawing),
        ("shape=mxgraph.cisco.buildings.branch_office;", Reason::Drawing),
        ("shape=image;image=data:image/png,AAAA;", Reason::Picture),
        (
            "shape=image;image=https://exemple.invalid/logo.png;",
            Reason::Picture,
        ),
        ("rhombus;", Reason::Drawing),
        ("line;", Reason::Drawing),
        // Tournés, un texte et un cadre n'ont pas de place sûre.
        ("text;rotation=90;", Reason::FreeText),
        ("swimlane;rotation=45;", Reason::Zone),
    ] {
        let page = page_of(&[shape("a", "Un nom", style, 0, 0)]);
        assert!(page.document.devices().is_empty(), "{style}");
        assert_eq!(reasons(&page), [(reason, 1)], "{style}");
    }
    for (style, is_zone) in [
        ("text;", false),
        ("strokeColor=none;fillColor=none;", false),
        ("swimlane;rotation=0;", true),
        ("shape=mxgraph.aws4.group;grIcon=mxgraph.aws4.group_vpc;", true),
    ] {
        let page = page_of(&[shape("a", "Un nom", style, 0, 0)]);
        assert_eq!(reasons(&page), [], "{style}");
        let names = page.document.areas().iter().map(|area| &area.name);
        let texts = page.document.notes().iter().map(|note| &note.text);
        let own: Vec<&String> = if is_zone { names.collect() } else { texts.collect() };
        assert_eq!(own, ["Un nom"], "{style}");
    }
}

#[test]
fn les_reperes_imbriques_se_cumulent() {
    let page = page_of(&[
        inside("z", "1", "Salle", "swimlane;", [100, 100, 800, 800]),
        inside("g", "z", "", "group;", [10, 20, 300, 300]),
        inside("a", "g", "SW-A", SWITCH, [5, 5, 40, 40]),
        r#"<mxCell id="b" value="SW-B" style="shape=mxgraph.cisco.switches.workgroup_switch;" vertex="1" parent="z"><mxGeometry x="0.5" y="1" width="40" height="40" relative="1" as="geometry"><mxPoint x="-20" y="-20" as="offset"/></mxGeometry></mxCell>"#.to_owned(),
    ]);
    let positions: Vec<_> = page
        .document
        .devices()
        .iter()
        .map(|device| device.position)
        .collect();
    assert_eq!(
        positions,
        [Position { x: 135.0, y: 145.0 }, Position { x: 500.0, y: 900.0 }]
    );
    assert_eq!(reasons(&page), [(Reason::Grouping, 1)]);
    let [room] = page.document.areas() else {
        panic!("{:?}", page.document.areas());
    };
    // Sa place est celle de son centre.
    assert_eq!(
        (&*room.name, room.position),
        ("Salle", Position { x: 500.0, y: 500.0 })
    );
    assert_eq!((room.size.width, room.size.height), (800.0, 800.0));
}

#[test]
fn la_taille_suit_celle_des_autres() {
    let page = page_of(&[
        inside("a", "1", "a", SWITCH, [0, 0, 60, 60]),
        inside("b", "1", "b", SWITCH, [100, 0, 60, 60]),
        inside("c", "1", "c", SWITCH, [200, 0, 20, 20]),
        inside("d", "1", "d", SWITCH, [300, 0, 200, 200]),
        inside("e", "1", "e", SWITCH, [600, 0, 70, 50]),
    ]);
    let sizes: Vec<_> = page.document.devices().iter().map(|device| device.size).collect();
    use DeviceSize::{Large, Normal, Small};
    assert_eq!(sizes, [Normal, Normal, Small, Large, Normal]);
}

#[test]
fn un_equipement_prend_son_nom_ou_il_est_ecrit() {
    let own = page_of(&[shape("a", "10.0.0.1<br>SW-1<br>Baie 3<br>U12", SWITCH, 0, 0)]);
    assert_eq!(summary(&own), ["switch SW-1 10.0.0.1"]);
    assert_eq!(texts(&own, Reason::DeviceText), ["Baie 3", "U12"]);

    let two = page_of(&[shape("a", "10.0.0.1<br>10.0.0.2<br>SW-1", SWITCH, 0, 0)]);
    assert_eq!(summary(&two), ["switch SW-1 10.0.0.1"]);
    assert_eq!(texts(&two, Reason::DeviceText), ["10.0.0.2"]);

    // Dans un texte rangé avec lui.
    let child = page_of(&[
        shape("a", "", SWITCH, 0, 0),
        inside("t", "a", "SW-2<br>10.0.0.2", "text;html=1;", [0, 60, 60, 20]),
    ]);
    assert_eq!(summary(&child), ["switch SW-2 10.0.0.2"]);
    assert_eq!(reasons(&child), []);

    // Dans le même groupe.
    let group = page_of(&[
        inside("g", "1", "", "group;", [0, 0, 100, 100]),
        inside("a", "g", "", SWITCH, [0, 0, 60, 60]),
        inside("t", "g", "SW-3", "text;", [0, 60, 60, 20]),
    ]);
    assert_eq!(summary(&group), ["switch SW-3 -"]);
    assert_eq!(reasons(&group), [(Reason::Grouping, 1)]);

    // Dans ses données. Une adresse qui n'en est pas une reste une donnée.
    let data = r#"<object id="a" label="" nom="SW-4" ip="à demander" secret="motdepasse"><mxCell style="shape=mxgraph.cisco.switches.workgroup_switch;" vertex="1" parent="1"><mxGeometry width="60" height="60" as="geometry"/></mxCell></object>"#;
    let data = page_of(&[data.to_owned()]);
    assert_eq!(summary(&data), ["switch SW-4 -"]);
    assert_eq!(texts(&data, Reason::Properties), ["ip, secret"]);

    let nothing = page_of(&[shape("a", "", SWITCH, 0, 0)]);
    assert_eq!(summary(&nothing), ["switch Switch -"]);
    assert_eq!(reasons(&nothing), [(Reason::UnnamedDevice, 1)]);

    let long = page_of(&[shape("a", &"é".repeat(300), SWITCH, 0, 0)]);
    assert_eq!(long.document.devices()[0].name.chars().count(), 120);
    assert_eq!(reasons(&long), [(Reason::ShortenedText, 1)]);
}

#[test]
fn un_repere_ne_se_remplace_que_si_l_auteur_le_demande() {
    let object = |more: &str| {
        format!(
            r#"<object id="a" label="%code%" code="SW-9"{more}><mxCell style="shape=mxgraph.cisco.switches.workgroup_switch;" vertex="1" parent="1"/></object>"#
        )
    };
    assert_eq!(summary(&page_of(&[object("")])), ["switch %code% -"]);
    assert_eq!(
        summary(&page_of(&[object(r#" placeholders="1""#)])),
        ["switch SW-9 -"]
    );
}

#[test]
fn un_cadre_avec_des_ports_est_un_equipement() {
    let page = page_of(&[
        inside("a", "1", "SW-1", "swimlane;", [0, 0, 200, 80]),
        inside("a1", "a", "Gi1/0/1", "rounded=0;", [0, 40, 40, 40]),
        inside("a2", "a", "Gi1/0/2", "rounded=0;", [50, 40, 40, 40]),
        shape("b", "RTR-1", ROUTER, 0, 300),
        cable("c", "a2", "b", "", LINE),
        cable("d", "a2", "b", "", LINE),
    ]);
    assert_eq!(
        summary(&page),
        [
            "switch SW-1 -",
            "routeur RTR-1 -",
            "SW-1:Gi1/0/2 -- RTR-1 Copper 0",
            "SW-1:Gi1/0/2 -- RTR-1 Copper 0"
        ]
    );
    let ports: Vec<_> = page.document.devices()[0]
        .interfaces
        .iter()
        .map(|port| &*port.name)
        .collect();
    assert_eq!(ports, ["Gi1/0/1", "Gi1/0/2"]);
    assert_eq!(reasons(&page), [(Reason::SharedPort, 1)]);
}

#[test]
fn les_etiquettes_d_un_cable_disent_ses_ports_ses_vlan_et_son_debit() {
    let read = |labels: &[(&str, f64)], own: &str| {
        let mut cells = vec![
            shape("a", "A", SWITCH, 0, 0),
            shape("b", "B", SWITCH, 0, 300),
            cable("c", "a", "b", own, LINE),
        ];
        let beside = |(rank, (label, x)): (usize, &(&str, f64))| beside(&format!("l{rank}"), "c", label, *x);
        cells.extend(labels.iter().enumerate().map(beside));
        let page = page_of(&cells);
        let left: Vec<String> = texts(&page, Reason::CableText)
            .iter()
            .map(ToString::to_string)
            .collect();
        (summary(&page)[2].clone(), left)
    };
    let none: Vec<String> = Vec::new();
    assert_eq!(
        read(
            &[("Gi0/1<br>10.0.0.1/30", -0.9), ("eth0 (10.0.0.2/30)", 0.9)],
            "OS2 1G"
        ),
        (
            "A:Gi0/110.0.0.1/30 -- B:eth010.0.0.2/30 SingleModeFiber 1000".to_owned(),
            none.clone()
        )
    );
    assert_eq!(
        read(&[("VLAN 10", -0.9), ("Trunk 10,20 natif 99", 0.9)], ""),
        ("A: Access 10 [] -- B: Trunk 99 [10,20] Copper 0".to_owned(), none)
    );
    // Au milieu, un port ne dit pas son bout ; et deux débits se contredisent.
    assert_eq!(
        read(
            &[("Gi0/1", 0.0), ("1G", 0.0), ("10G", -0.9), ("Liaison louée", 0.9)],
            ""
        ),
        (
            "A -- B Copper 1000".to_owned(),
            ["Gi0/1", "10G", "Liaison louée"].map(str::to_owned).to_vec()
        )
    );
    // Un deuxième port au même bout, un deuxième nom pour un VLAN.
    assert_eq!(
        read(
            &[("Gi0/1", -0.9), ("Gi0/2", -0.8)],
            "VLAN 10 : Voix<br>VLAN 10 : Données"
        )
        .1,
        ["VLAN 10 : Données", "Gi0/2"]
    );
}

#[test]
fn un_cable_sans_ses_deux_bouts_est_compte_jamais_invente() {
    let ends = |source: &str, target: &str| {
        format!(
            r#"<mxCell id="c" style="endArrow=none;" edge="1" parent="1"><mxGeometry relative="1" as="geometry"><mxPoint {source} as="sourcePoint"/><mxPoint {target} as="targetPoint"/></mxGeometry></mxCell>"#
        )
    };
    let two = [shape("a", "A", SWITCH, 0, 0), shape("b", "B", SWITCH, 200, 0)];
    let with = |more: String| page_of(&[two[0].clone(), two[1].clone(), more]);

    let touching = with(ends(r#"x="64" y="30""#, r#"x="200" y="30""#));
    assert_eq!(touching.document.links().len(), 1);
    assert_eq!(reasons(&touching), [(Reason::TouchingCable, 1)]);
    for page in [
        with(ends(r#"x="80" y="30""#, r#"x="200" y="30""#)),
        with(ends("", r#"x="200" y="30""#)),
        with(cable("c", "a", "absent", "", LINE)),
        with(r#"<mxCell id="c" edge="1" parent="1" source="a"/>"#.to_owned()),
    ] {
        // Le cas « x=0, y=0 » touche l'équipement A : il se relie.
        let count = page.document.links().len() + page.report.count(Reason::LooseCable);
        assert_eq!(count, 1);
    }

    // Deux équipements l'un sur l'autre : rien ne dit lequel.
    let both = page_of(&[
        shape("a", "A", SWITCH, 0, 0),
        shape("b", "B", SWITCH, 20, 20),
        shape("d", "D", SWITCH, 300, 0),
        ends(r#"x="40" y="40""#, r#"x="300" y="30""#),
    ]);
    assert_eq!(reasons(&both), [(Reason::LooseCable, 1)]);

    for (end, reason) in [
        (shape("x", "Un texte", "text;", 0, 300), Reason::CableToDrawing),
        (
            inside("x", "1", "Zone", "rounded=0;", [-50, -50, 500, 500]),
            Reason::CableToDrawing,
        ),
        (cable("x", "a", "b", "", LINE), Reason::CableToDrawing),
    ] {
        let page = page_of(&[
            two[0].clone(),
            two[1].clone(),
            end,
            cable("c", "a", "x", "", LINE),
        ]);
        assert_eq!(page.report.count(reason), 1);
        assert_eq!(page.document.devices().len(), 2);
    }
}

#[test]
fn un_cable_vers_un_groupe_va_a_son_seul_equipement() {
    let group = |more: String| {
        page_of(&[
            inside("g", "1", "", "group;", [0, 0, 100, 100]),
            inside("a", "g", "SW-1", SWITCH, [0, 0, 60, 60]),
            more,
            shape("b", "SW-2", SWITCH, 300, 0),
            cable("c", "g", "b", "", LINE),
        ])
    };
    let one = group(String::new());
    assert_eq!(summary(&one)[2], "SW-1 -- SW-2 Copper 0");
    assert_eq!(one.report.count(Reason::GroupedCable), 1);
    let two = group(inside("a2", "g", "SW-3", SWITCH, [0, 70, 60, 60]));
    assert!(two.document.links().is_empty());
    assert_eq!(two.report.count(Reason::CableToDrawing), 1);
}

#[test]
fn une_boucle_ne_se_garde_que_si_elle_se_voit() {
    let a = || shape("a", "A", SWITCH, 0, 0);
    let bare = page_of(&[a(), cable("c", "a", "a", "", LINE)]);
    assert_eq!(reasons(&bare), [(Reason::LoopCable, 1)]);
    let route = r#"<Array as="points"><mxPoint x="100" y="100"/></Array>"#;
    let seen = page_of(&[a(), routed("c", "a", "a", "", LINE, route)]);
    assert_eq!(seen.document.links().len(), 1);
}

#[test]
fn ce_qui_est_cache_ou_range_se_compte() {
    let hidden = r#"<mxCell id="k" value="Brouillon" parent="0" visible="0"/><mxCell id="n" value="Notes" parent="0"/>"#;
    let page = page_of(&[
        hidden.to_owned(),
        inside("a", "k", "SW-1", SWITCH, [0, 0, 60, 60]),
        inside("b", "n", "SW-2", SWITCH, [0, 0, 60, 60]),
        inside("s", "1", "Replié", "swimlane;", [0, 0, 60, 60]).replace("vertex", r#"collapsed="1" vertex"#),
        "<inconnu/>".to_owned(),
    ]);
    assert_eq!(summary(&page), ["switch SW-2 -"]);
    assert_eq!(
        reasons(&page),
        [
            (Reason::Unknown, 1),
            (Reason::Hidden, 1),
            (Reason::Grouping, 2),
            (Reason::FoldedGroup, 1),
        ]
    );
    assert_eq!(page.document.areas()[0].name, "Replié");
    assert_eq!(texts(&page, Reason::Hidden), ["SW-1"]);
}

#[test]
fn un_export_de_kyfrev_garde_ses_types_et_ses_ports() {
    let device = |id: &str, name: &str, kind: &str, y: i32| {
        format!(
            r#"<object id="{id}" label="{name}" nom="{name}" type="{kind}"><mxCell style="shape=image;image=data:image/svg+xml,AAAA;" vertex="1" parent="1"><mxGeometry y="{y}" width="56" height="56" as="geometry"/></mxCell></object>"#
        )
    };
    let page = page_of(&[
        device("a", "HV-1", "proxmox", 0),
        device("b", "NAS-1", "nas", 200),
        r#"<object id="l" label="" support="fibre-monomode" portA="ens1" portB="LAN 1"><mxCell style="endArrow=none;" edge="1" parent="1" source="a" target="b"/></object>"#.to_owned(),
        r#"<object id="l-vlan" label="VLAN 10" decor="vlan" pour="l"><mxCell vertex="1" parent="1"/></object>"#.to_owned(),
        r#"<object id="r" label="sauvegarde" genre="stockage"><mxCell edge="1" parent="1" source="a" target="b"/></object>"#.to_owned(),
    ]);
    assert_eq!(
        summary(&page),
        [
            "proxmox HV-1 -",
            "nas NAS-1 -",
            "HV-1:ens1 -- NAS-1:LAN 1 SingleModeFiber 0"
        ]
    );
    assert!(page.report.unsure().is_empty());
    assert_eq!(
        reasons(&page),
        [
            (Reason::KyfrevExtra, 1),
            (Reason::Relation, 1),
            (Reason::Properties, 1)
        ]
    );
    assert_eq!(texts(&page, Reason::Properties), ["genre"]);
}

#[test]
fn un_identifiant_ne_sert_qu_une_fois_dans_le_fichier() {
    let import = read(SIEGE.as_bytes()).unwrap();
    let mut ids = std::collections::HashSet::new();
    let document = &import.document;
    let pages = document.pages().iter().map(|page| &page.id);
    let devices = document.devices().iter().map(|device| &device.id);
    let links = document.links().iter().map(|link| &link.id);
    let vlans = document.vlans().iter().map(|vlan| &vlan.id);
    let areas = document.areas().iter().map(|area| &area.id);
    let notes = document.notes().iter().map(|note| &note.id);
    let all = pages.chain(devices).chain(links).chain(vlans);
    for id in all.chain(areas).chain(notes) {
        assert!(ids.insert(id.clone()), "{id}");
    }
    // Ce qu'un fichier rend : chaque objet dit sa page.
    assert!(*document.explicit() == **document);
}

#[test]
fn la_lecture_dit_ou_elle_en_est_et_s_arrete() {
    let mut seen = Vec::new();
    read_with(SIEGE.as_bytes(), |progress| {
        seen.push(progress.clone());
        true
    })
    .unwrap();
    let steps: Vec<_> = seen
        .iter()
        .map(|one| (one.page, one.pages, &*one.name, one.shapes))
        .collect();
    assert_eq!(steps, [(1, 2, "Siège", 0), (2, 2, "Étage 1", 16)]);
    let stopped = read_with(SIEGE.as_bytes(), |progress| progress.page < 2);
    assert_eq!(stopped.unwrap_err(), ImportError::Stopped);
}

#[test]
fn ce_qui_n_est_pas_un_dessin_est_refuse_avec_un_code() {
    for (text, expected) in [
        ("", "XCH-003"),
        ("{}", "XCH-003"),
        ("<svg/>", "XCH-003"),
        ("<mxfile/>", "XCH-003"),
        ("<mxlibrary>[]</mxlibrary>", "XCH-012"),
        ("<mxfile>", "XCH-002"),
        ("<mxGraphModel/>", "XCH-010"),
        ("<mxfile><diagram>%%%</diagram></mxfile>", "XCH-010"),
        ("<mxfile><diagram>AAAA</diagram></mxfile>", "XCH-010"),
        ("<mxfile><diagram>&lt;svg/&gt;</diagram></mxfile>", "XCH-010"),
        ("<mxfile><diagram>&lt;svg&gt;</diagram></mxfile>", "XCH-002"),
    ] {
        assert_eq!(code(text), expected, "{text}");
    }
    assert_eq!(read(b"<mxfile>\xff</mxfile>").unwrap_err().code(), "XCH-003");
    let broken = read(b"<mxfile><diagram>&lt;a&gt;</diagram>\n<diagram>%%%</diagram></mxfile>").unwrap_err();
    assert!(
        broken
            .to_string()
            .starts_with("XCH-002 : fichier illisible, page 1, ligne 1"),
        "{broken}"
    );
}

/// Une page illisible est nommée, et les autres sont reprises.
#[test]
fn une_page_illisible_n_arrete_pas_les_autres() {
    let whole = |name: &str| {
        format!(
            r#"<diagram name="{name}">{}</diagram>"#,
            model(&shape("a", name, SWITCH, 0, 0))
        )
    };
    for broken in ["%%%", "AAAA", "&lt;svg/&gt;", "&lt;a&gt;", "<svg/>%%%"] {
        let file = format!(
            r#"<mxfile>{}<diagram name="Cave">{broken}</diagram>{}</mxfile>"#,
            whole("Rez"),
            whole("Étage")
        );
        let import = read(file.as_bytes()).unwrap();
        let names: Vec<_> = import.pages.iter().map(|page| &*page.name).collect();
        assert_eq!(names, ["Rez", "Étage"], "{broken}");
        let devices = import.document.devices().iter();
        let devices: Vec<_> = devices
            .map(|one| (&*one.name, one.page.as_ref().unwrap().as_str()))
            .collect();
        assert_eq!(devices, [("Rez", "p1"), ("Étage", "p3")], "{broken}");
        let note = import.apart.note(Reason::UnreadPage).unwrap();
        assert_eq!((note.count, &*note.items[0].text), (1, "Cave"), "{broken}");
    }
    // Un fichier piégé, lui, est refusé en entier.
    let trapped = format!(
        "<mxfile>{}<diagram>&lt;!DOCTYPE a&gt;&lt;a/&gt;</diagram></mxfile>",
        whole("Rez")
    );
    assert_eq!(code(&trapped), "XCH-007");
}

/// Un même numéro sur deux pages est un même VLAN. Un second nom se dit.
#[test]
fn les_vlan_des_pages_se_rejoignent() {
    let page = |text: &str| format!("<diagram>{}</diagram>", model(&shape("t", text, "text;", 0, 0)));
    let file = format!(
        "<mxfile>{}{}{}</mxfile>",
        page("VLAN 10 : Voix"),
        page("VLAN 10 : Voix"),
        page("VLAN 10 : Téléphones")
    );
    let import = read(file.as_bytes()).unwrap();
    let [vlan] = import.document.vlans() else {
        panic!("{:?}", import.document.vlans());
    };
    assert_eq!(&*vlan.name, "Voix");
    // Chaque page garde le sien : réunies autrement, elles en décident autrement.
    let joined = |pages: &[usize]| {
        let pages = pages.iter().map(|rank| &*import.pages[*rank].vlans);
        let Joined { vlans, renamed } = Joined::of(pages);
        (
            vlans.into_iter().map(|vlan| vlan.name).collect::<Vec<_>>(),
            renamed,
        )
    };
    let said = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    assert_eq!(joined(&[0, 1, 2]), (said(&["Voix"]), said(&["10 Téléphones"])));
    assert_eq!(joined(&[2, 1]), (said(&["Téléphones"]), said(&["10 Voix"])));
    assert_eq!(joined(&[2]), (said(&["Téléphones"]), Vec::new()));
    assert_eq!(joined(&[]), (Vec::new(), Vec::new()));
}

/// Un rectangle n'est une zone que s'il entoure un équipement ; une autre forme reste un dessin.
#[test]
fn un_rectangle_autour_d_un_equipement_est_une_zone() {
    let around = |style: &str| {
        page_of(&[
            inside("r", "1", "Baie 3", style, [0, 0, 400, 300]),
            inside("a", "1", "SW-1", SWITCH, [100, 100, 60, 60]),
        ])
    };
    for (style, shape) in [
        ("rounded=0;whiteSpace=wrap;html=1;", AreaShape::Rectangle),
        ("rounded=1;html=1;", AreaShape::Rounded),
        ("html=1;dashed=1;fillColor=#eeeeee;", AreaShape::Rectangle),
    ] {
        let page = around(style);
        let [area] = page.document.areas() else {
            panic!("{style} {:?}", page.report);
        };
        assert_eq!((&*area.name, area.shape), ("Baie 3", shape), "{style}");
        assert_eq!(page.report.notes(), [], "{style}");
    }
    for style in [
        "ellipse;",
        "shape=hexagon;",
        "rhombus;",
        "rounded=0;rotation=30;",
        "triangle;html=1;",
    ] {
        let page = around(style);
        assert!(page.document.areas().is_empty(), "{style}");
        assert_eq!(reasons(&page), [(Reason::Zone, 1)], "{style}");
    }
    let alone = page_of(&[inside("r", "1", "Titre", "rounded=0;", [0, 0, 400, 300])]);
    assert_eq!(reasons(&alone), [(Reason::Drawing, 1)]);
}

/// Un titre trop long se coupe, et un texte garde ses lignes.
#[test]
fn un_texte_libre_garde_ses_lignes() {
    let long = "x".repeat(5_000);
    let page = page_of(&[
        inside("t", "1", "Accès<br>de nuit", "text;html=1;", [10, 20, 200, 60]),
        inside("u", "1", &long, "text;", [10, 120, 0, 0]),
        inside("z", "1", &long, "swimlane;", [500, 0, 200, 200]),
    ]);
    let [first, second] = page.document.notes() else {
        panic!("{:?}", page.report);
    };
    assert_eq!(&*first.text, "Accès\nde nuit");
    assert_eq!(
        (first.position, first.size.map(|size| size.width)),
        (Position { x: 10.0, y: 20.0 }, Some(200.0))
    );
    assert_eq!((second.text.len(), second.size), (4_000, None));
    assert_eq!(page.document.areas()[0].name.len(), 120);
    assert_eq!(reasons(&page), [(Reason::ShortenedText, 2)]);
}

#[test]
fn une_etiquette_qui_repete_ses_donnees_ne_se_devine_pas() {
    let device = |label: &str, name: &str, ip: &str| {
        format!(
            r#"<object id="a" label="{label}" nom="{name}" ip="{ip}" type="switch"><mxCell style="html=1;" vertex="1" parent="1"><mxGeometry width="56" height="56" as="geometry"/></mxCell></object>"#
        )
    };
    // Un nom qui ressemble à une adresse, et une adresse qui n'en est pas une.
    let page = page_of(&[device("10.0.0.1&lt;br&gt;DHCP", "10.0.0.1", "DHCP")]);
    assert_eq!(summary(&page), ["switch 10.0.0.1 DHCP"]);
    assert!(reasons(&page).is_empty(), "{:?}", reasons(&page));
    // L'étiquette a été retouchée : c'est elle qui compte, et la donnée est citée.
    let page = page_of(&[device("SW-9", "SW-1", "DHCP")]);
    assert_eq!(summary(&page), ["switch SW-9 -"]);
    assert_eq!(texts(&page, Reason::Properties), ["nom, ip"]);
}

#[test]
fn les_donnees_d_un_cable_de_kyftopo_se_lisent() {
    let cable = |data: &str, style: &str| {
        format!(
            r#"<object id="c" label="" {data}><mxCell style="endArrow=none;{style}" edge="1" parent="1" source="a" target="b"/></object>"#
        )
    };
    let page = |data: &str, style: &str| {
        page_of(&[
            shape("a", "A", SWITCH, 0, 0),
            shape("b", "B", SWITCH, 200, 0),
            cable(data, style),
        ])
    };
    let read = page(
        r#"support="fibre-multimode" vlanA="Hybride 10 natif 5" vlanB="Access 10" debit="2500 Mb/s""#,
        "dashed=1;dashPattern=14 3;",
    );
    let link = &read.document.links()[0];
    // Les tirets sont ceux de la fibre multimode, pas un choix.
    assert_eq!((link.medium, link.style), (Medium::MultiModeFiber, None));
    assert_eq!(link.speed.map(|speed| speed.mbits()), Some(2_500));
    let modes = read
        .document
        .devices()
        .iter()
        .map(|device| device.interfaces[0].vlans.clone().unwrap().mode);
    assert_eq!(modes.collect::<Vec<_>>(), [PortMode::Hybrid, PortMode::Access]);
    assert!(reasons(&read).is_empty(), "{:?}", reasons(&read));
    // Une donnée illisible est citée, jamais devinée. D'autres tirets sont un choix.
    let read = page(
        r#"support="cuivre" vlanA="tous" debit="vite""#,
        "dashed=1;dashPattern=14 3;",
    );
    assert_eq!(read.document.links()[0].style, Some(LineStyle::Dashed));
    assert_eq!(texts(&read, Reason::Properties), ["vlanA, debit"]);
}

#[test]
fn une_legende_de_kyftopo_nomme_ses_vlan() {
    let line = |id: &str, label: &str| {
        format!(
            r##"<object id="{id}" label="{label}" vlan="10" nom="Voix (hall)" couleur="#c81e5a"><mxCell style="text;html=1;" vertex="1" parent="1"/></object>"##
        )
    };
    let page = page_of(&[line("a", "VLAN 10 : Voix (hall)")]);
    let vlan = &page.document.vlans()[0];
    assert_eq!((vlan.number.number(), &*vlan.name), (10, "Voix (hall)"));
    assert_eq!(vlan.color, kyf_model::Color::parse("#c81e5a"));
    assert!(reasons(&page).is_empty());
    // Retouchée, elle se lit comme un autre texte.
    let page = page_of(&[line("a", "VLAN 10 : Données")]);
    assert_eq!(
        (&*page.document.vlans()[0].name, page.document.vlans()[0].color),
        ("Données", None)
    );
}

#[test]
fn une_page_vide_reste_une_page() {
    let import = read(b"\xef\xbb\xbf<mxfile><diagram name=\"Rien\"/><diagram/></mxfile>").unwrap();
    let names: Vec<_> = import.pages.iter().map(|page| &*page.name).collect();
    assert_eq!(names, ["Rien", "Page 2"]);
    assert!(import.document.devices().is_empty());
    assert_eq!(import.pages[0].report, Report::default());
}

/// Une plaque qui n'est qu'un nom est dite par l'équipement. Un cadre qui l'entoure ou le range est une zone, même s'il le nomme.
#[test]
fn une_plaque_donne_son_nom_et_un_cadre_reste_une_zone() {
    let rectangle = "rounded=0;html=1;";
    let group = inside("g", "1", "", "group;", [0, 0, 400, 400]);
    let switch = |parent: &str, x: i32, y: i32| inside("a", parent, "", SWITCH, [x, y, 60, 60]);
    let title = |parent: &str, area: [i32; 4]| inside("r", parent, "Baie 3", rectangle, area);
    let around = [50, 50, 200, 200];
    let grouping = (Reason::Grouping, 1);
    for (cells, said) in [
        (
            vec![
                group.clone(),
                switch("g", 100, 100),
                title("g", [100, 170, 60, 20]),
            ],
            vec![grouping],
        ),
        // Derrière l'icône, puis la rangeant.
        (
            vec![group.clone(), title("g", around), switch("g", 100, 100)],
            vec![grouping],
        ),
        (
            vec![group.clone(), title("g", around), switch("r", 10, 10)],
            vec![grouping],
        ),
        // Rangé dans l'équipement, dessous ou autour.
        (vec![switch("1", 100, 100), title("a", [0, 70, 60, 20])], vec![]),
        (
            vec![switch("1", 100, 100), title("a", [-50, -50, 200, 200])],
            vec![],
        ),
    ] {
        let page = page_of(&cells);
        assert_eq!(summary(&page), ["switch Baie 3 -"]);
        assert_eq!(reasons(&page), said);
        let is_frame = cells.iter().any(|cell| cell.contains(r#"width="200""#));
        assert_eq!(page.document.areas().len(), usize::from(is_frame));
    }
}

/// Une plaque qui nomme un VLAN le fait aussi à côté d'une icône sans nom.
#[test]
fn une_plaque_de_vlan_nomme_son_vlan() {
    let page = page_of(&[
        inside("g", "1", "", "group;", [0, 0, 400, 400]),
        inside("a", "g", "", SWITCH, [100, 100, 60, 60]),
        inside(
            "r",
            "g",
            "VLAN 10 : Voix",
            "rounded=0;html=1;",
            [100, 170, 90, 20],
        ),
    ]);
    assert_eq!(summary(&page), ["switch VLAN 10 : Voix -", "VLAN 10 Voix"]);
}
