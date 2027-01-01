//! Les zones, dans draw.io et Visio : sous tout le reste, à leur place, et jamais prises pour un équipement à la relecture.

use super::*;
use crate::{to_visio, visio};
use kyf_model::{Area, AreaKind, AreaShape, Extent};
use kyf_scene::theme::Theme;

/// Un site, une salle arrondie dedans, deux équipements et leur câble. Une dernière zone n'a pas de nom.
pub(crate) fn zoned() -> Document {
    let area = |name: &str, kind, [x, y, width, height]: [f64; 4]| {
        let mut area = Area::new(
            id(&format!("Zone-{name}")),
            Position { x, y },
            Extent { width, height },
        );
        (area.name, area.kind) = (name.to_owned(), kind);
        area
    };
    let mut room = area(
        "Salle <serveurs> & co",
        AreaKind::Room,
        [320.0, 0.0, 300.0, 240.0],
    );
    room.shape = AreaShape::Rounded;
    let devices = [("a", 0.0), ("b", 320.0)].map(|(name, x)| Device::new(id(name), "switch", name, at(x)));
    let link = Link::new(id("l"), id("a"), id("b"), Medium::Copper);
    Document::new("Zones", devices.to_vec(), vec![link])
        .unwrap()
        .with_areas(vec![
            room,
            area("", AreaKind::Zone, [0.0, 400.0, 100.0, 60.0]),
            area("Site de Lyrane", AreaKind::Site, [160.0, 0.0, 800.0, 500.0]),
        ])
        .unwrap()
}

/// Les valeurs d'une forme de draw.io : son style, sa place, puis ses données.
fn cells(text: &str) -> Vec<(String, String, [f64; 4])> {
    let xml = roxmltree::Document::parse(text).unwrap();
    let objects = xml.descendants().filter(|node| node.has_tag_name("object"));
    objects
        .filter(|node| node.attribute("id").unwrap().starts_with('z'))
        .map(|node| {
            let cell = node.first_element_child().unwrap();
            let place = cell.first_element_child().unwrap();
            let value = |name: &str| place.attribute(name).map_or(0.0, |value| value.parse().unwrap());
            (
                node.attribute("id").unwrap().to_owned(),
                cell.attribute("style").unwrap().to_owned(),
                ["x", "y", "width", "height"].map(value),
            )
        })
        .collect()
}

#[test]
fn les_zones_sont_dessous_et_a_leur_place_dans_draw_io() {
    let text = export(&zoned(), &Options::default()).text;
    check_syntax("zones", &text);
    let all = cells(&text);
    let ids: Vec<&str> = all.iter().map(|(id, ..)| id.as_str()).collect();
    // Un cadre sans nom n'a pas de titre.
    assert_eq!(ids, ["z1", "z2", "z3", "z1-titre", "z2-titre"], "{text}");
    // De la plus grande à la plus petite.
    assert_eq!(all[0].2, [-240.0, -250.0, 800.0, 500.0]);
    assert_eq!(all[1].2, [170.0, -120.0, 300.0, 240.0]);
    assert!(
        all[0].1.contains("arcSize=4;") && all[1].1.contains("arcSize=56;"),
        "{all:?}"
    );
    assert!(all[0].1.contains("fillOpacity=7;"), "{all:?}");
    let [title, frame] = [all[4].2, all[1].2];
    assert!(title[0] > frame[0] && title[0] < frame[0] + 30.0, "{title:?}");
    assert!(title[1] > frame[1] && title[1] < frame[1] + 30.0, "{title:?}");
    let place = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what}"));
    assert!(
        place("id=\"z3\"") < place("edge=\"1\""),
        "les cadres sont sous les câbles"
    );
    assert!(
        place("edge=\"1\"") < place("id=\"z1-titre\""),
        "les titres sont dessus"
    );
    assert!(place("id=\"z2-titre\"") < place("id=\"d1\""), "les icônes aussi");
    // Le nom d'un équipement a le fond de sa zone, pas celui du plan.
    let device = text.lines().find(|line| line.contains("id=\"d1\"")).unwrap();
    let plan = format!(
        "labelBackgroundColor={}",
        xml::Color(Theme::Light.color(kyf_scene::Token::Plan))
    );
    assert!(!device.contains(&plan), "{device}");
}

#[test]
fn en_contraste_eleve_une_zone_n_a_que_son_trait() {
    let options = Options {
        theme: Theme::Contrast,
        ..Options::default()
    };
    let all = cells(&export(&zoned(), &options).text);
    for (id, style, _) in all.iter().take(3) {
        assert!(
            style.contains("fillColor=none;") && !style.contains("fillOpacity"),
            "{id} {style}"
        );
    }
}

#[test]
fn une_zone_relue_n_est_pas_un_equipement_et_cela_se_dit() {
    use drawio::Reason::{CableColor, KyfrevExtra, Zone};
    let document = zoned();
    let text = export(&document, &Options::default()).text;
    let layout = kyf_layout::layout(&document);
    let bytes = to_visio::write(&document, &layout, &Options::default())
        .unwrap()
        .bytes;
    let [visio] = <[_; 1]>::try_from(visio::read(&bytes).unwrap().split()).unwrap();
    let pages = [read_back(&text), visio];
    for (page, names) in pages
        .iter()
        .zip([["Site de Lyrane", "Salle <serveurs> & co", ""], [""; 3]])
    {
        assert_eq!(page.document.devices().len(), 2);
        assert_eq!(page.document.links().len(), 1);
        let notes = page.report.notes();
        let zone = notes.iter().find(|note| note.reason == Zone).unwrap();
        assert_eq!(zone.count, 3);
        let said: Vec<&str> = zone.items.iter().map(|item| item.text.as_str()).collect();
        assert_eq!(said, names);
        assert!(
            notes
                .iter()
                .all(|note| [Zone, KyfrevExtra, CableColor].contains(&note.reason)),
            "{notes:?}"
        );
    }
}

#[test]
fn le_nom_d_une_zone_est_cherche_comme_les_autres() {
    let mut areas = zoned().areas().to_vec();
    areas[0].name = "Local de SW-Quokka 10.77.1.9".to_owned();
    let mut device = Device::new(id("a"), "switch", "SW-Quokka", at(0.0));
    device.address = Some("10.77.1.9".to_owned());
    let document = Document::new("", vec![device], Vec::new())
        .unwrap()
        .with_areas(areas)
        .unwrap();
    let options = Options {
        hide_names: true,
        hide_addresses: true,
        ..Options::default()
    };
    let export = export(&document, &options);
    assert_eq!(export.report.leaks.count(Place::AreaName), 1);
    assert!(
        export.text.contains("Site de Lyrane"),
        "masquer ne perd pas les zones"
    );
}

#[test]
fn cinq_mille_zones_s_ecrivent() {
    let areas = (0..5_000).map(|rank| {
        let place = Position {
            x: f64::from(rank % 100) * 120.0,
            y: f64::from(rank / 100) * 120.0,
        };
        let mut area = Area::new(
            id(&format!("z{rank}")),
            place,
            Extent {
                width: 100.0,
                height: 100.0,
            },
        );
        area.name = format!("Zone {rank}");
        area
    });
    let document = Document::new("", Vec::new(), Vec::new()).unwrap();
    let document = document.with_areas(areas.collect()).unwrap();
    let start = std::time::Instant::now();
    assert_eq!(cells(&export(&document, &Options::default()).text).len(), 10_000);
    let layout = kyf_layout::layout(&document);
    assert!(to_visio::write(&document, &layout, &Options::default()).is_ok());
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
