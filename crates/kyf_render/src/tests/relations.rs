//! Les relations d'une image.

use super::*;
use crate::svg::Color;
use kyf_scene::relation::{Relation, STEPS};
use std::sync::Arc;

/// Un arc à plat, du bord gauche au bord droit, dont la flèche est à droite.
fn arc(word: Option<&str>) -> Relation {
    let word = word.map(|text| {
        let line = Line::new(text, Face::Regular, TEXT_SIZE, Token::Text);
        Label::beside(
            Owner::Cable,
            Point::new(200.0, 60.0),
            Side::Center,
            0.0,
            vec![line].into(),
            0.55,
        )
    });
    Relation {
        relations: Arc::from([0]),
        ends: [0, 1],
        centers: [Point::new(0.0, 100.0), Point::new(400.0, 100.0)],
        bend: Point::new(200.0, 20.0),
        stops: [[0.1, 0.9]; STEPS.len() + 1],
        arrows: [false, true],
        word,
    }
}

/// Un câble passe dessus : l'arc est écrit avant lui. Son mot, lui, vient après tout.
#[test]
fn un_arc_passe_sous_les_cables_et_son_mot_dessus() {
    let scene = Scene {
        items: vec![line(Token::Fiber, 60.0, 6.0)],
        relations: vec![arc(Some("utilise"))],
    };
    let svg = to_svg(&scene, &view(1.0), SIZE, Theme::Light);
    let at = |text: &str| svg.find(text).unwrap_or_else(|| panic!("{text} : {svg}"));
    let (dashes, word) = (at("stroke-dasharray=\"4 4\""), at("utilise"));
    let cable = at(&Color(Theme::Light.color(Token::Fiber)).to_string());
    assert!(dashes < cable && cable < word);
    // Une flèche ouverte : un trait, jamais un triangle plein.
    assert!(!svg.contains("<polygon") && svg.matches("stroke-width=\"1.75\"").count() == 1);
    let image = pixels(&scene, &view(1.0), Theme::Light);
    assert_eq!(pixel(&image, 20, 60), Theme::Light.color(Token::Fiber));
}

/// Le trait et ses tirets ont la même taille à tous les zooms ; le mot disparaît sous 55 %, la flèche reste.
#[test]
fn le_trait_ne_grossit_pas_et_le_mot_s_efface_de_loin() {
    let scene = Scene {
        items: Vec::new(),
        relations: vec![arc(Some("utilise"))],
    };
    for (zoom, has_word) in [(0.5, false), (0.56, true), (1.0, true), (1.5, true)] {
        let svg = to_svg(&scene, &view(zoom), SIZE, Theme::Dark);
        assert!(
            svg.contains("stroke-width=\"1.5\" stroke-dasharray=\"4 4\""),
            "{zoom}"
        );
        assert!(svg.contains("stroke-width=\"1.75\""), "{zoom}");
        assert_eq!(svg.contains("utilise"), has_word, "{zoom}");
    }
}

/// Une zone passe dessous, un câble dessus : un arc reste lisible au milieu d'une zone.
#[test]
fn un_arc_passe_sur_une_zone() {
    use kyf_scene::area::AreaFrame;
    let rect = Rect::from_points(Point::new(5.0, 5.0), Point::new(395.0, 195.0));
    let token = Token::VlanViolet;
    let zone = item(Shape::Area(AreaFrame {
        rect,
        rounded: false,
        token,
    }));
    for items in [vec![zone.clone()], vec![zone, line(Token::Fiber, 60.0, 6.0)]] {
        let scene = Scene {
            items,
            relations: vec![arc(Some("utilise"))],
        };
        let svg = to_svg(&scene, &view(1.0), SIZE, Theme::Light);
        let at = |text: &str| svg.find(text).unwrap_or_else(|| panic!("{text} : {svg}"));
        let (area, dashes) = (
            at(&Color(Theme::Light.color(token)).to_string()),
            at("stroke-dasharray=\"4 4\""),
        );
        assert!(area < dashes && dashes < at("utilise"));
        if let Some(cable) = svg.find(&Color(Theme::Light.color(Token::Fiber)).to_string()) {
            assert!(dashes < cable);
        }
    }
}
