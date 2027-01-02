//! Les zones, dans une image.

use super::*;
use kyf_scene::area::{AreaFrame, AreaTitle};

/// Une zone de 280 sur 160, son titre, et un câble qui passe dessous.
fn zoned(rounded: bool, locked: bool) -> Scene {
    let rect = Rect::from_points(Point::new(40.0, 20.0), Point::new(320.0, 180.0));
    let token = Token::VlanViolet;
    let title = AreaTitle::new(rect, "Salle <a> & co", token, locked);
    Scene {
        items: vec![
            item(Shape::Area(AreaFrame { rect, rounded, token })),
            line(Token::Text, 35.0, 2.0),
            item(Shape::Title(Box::new(title))),
        ],
        ..Scene::default()
    }
}

fn svg(scene: &Scene, theme: Theme) -> String {
    to_svg(scene, &view(1.0), SIZE, theme)
}

#[test]
fn une_zone_teinte_le_plan_et_son_titre_coupe_le_cable() {
    for theme in [Theme::Light, Theme::Dark] {
        let image = pixels(&zoned(false, false), &view(1.0), theme);
        let plan = theme.color(Token::Plan);
        assert_eq!(pixel(&image, 10, 150), plan, "dehors");
        let washed = theme.washed(&[Token::VlanViolet]);
        let inside = pixel(&image, 200, 150);
        let gap = inside.iter().zip(washed).map(|(a, b)| a.abs_diff(b)).max();
        assert!(washed != plan && gap <= Some(1), "{inside:?} {washed:?}");
        assert_eq!(
            pixel(&image, 200, 20),
            theme.color(Token::VlanViolet),
            "son trait"
        );
        // Entre son premier pixel et sa première lettre, le titre cache le câble ; plus loin, le câble continue.
        assert_eq!(pixel(&image, 47, 35), washed);
        assert_eq!(pixel(&image, 300, 35), theme.color(Token::Text));
    }
}

#[test]
fn en_contraste_eleve_une_zone_n_a_pas_de_fond() {
    let image = pixels(&zoned(false, false), &view(1.0), Theme::Contrast);
    assert_eq!(pixel(&image, 200, 150), Theme::Contrast.color(Token::Plan));
    assert_eq!(pixel(&image, 200, 20), Theme::Contrast.color(Token::VlanViolet));
    assert!(svg(&zoned(false, false), Theme::Contrast).contains("fill=\"none\""));
}

#[test]
fn les_coins_d_une_zone_arrondie_sont_ronds() {
    let plan = Theme::Light.color(Token::Plan);
    assert_ne!(
        pixel(&pixels(&zoned(false, false), &view(1.0), Theme::Light), 42, 177),
        plan
    );
    assert_eq!(
        pixel(&pixels(&zoned(true, false), &view(1.0), Theme::Light), 42, 177),
        plan
    );
}

/// Le cadenas dit ce qui se fait à l'écran : une image n'en a pas.
#[test]
fn une_image_n_a_ni_cadenas_ni_balise_de_trop() {
    let plain = svg(&zoned(false, false), Theme::Light);
    assert_eq!(svg(&zoned(false, true), Theme::Light), plain);
    assert!(plain.contains("Salle &lt;a&gt; &amp; co"), "{plain}");
}
