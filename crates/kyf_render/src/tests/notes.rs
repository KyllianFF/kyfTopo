//! Les textes et les notes, dans une image.

use super::*;
use kyf_scene::note::{NoteFrame, NoteLook};

const TEXT: &str = "Réseau       Via\n10.0.0.0/8   192.0.2.1 <ici> & là";

/// Une note en (40, 20), large de 250, par-dessus un câble.
fn noted(look: NoteLook, text: &str) -> Scene {
    let frame = NoteFrame::new(Point::new(40.0, 20.0), 250.0, look, text);
    Scene {
        items: vec![line(Token::Text, 35.0, 2.0), item(Shape::Note(Box::new(frame)))],
        ..Scene::default()
    }
}

#[test]
fn une_note_cache_le_cable_et_garde_ses_couleurs() {
    for theme in [Theme::Light, Theme::Dark, Theme::Contrast] {
        for look in [NoteLook::Info, NoteLook::Warning, NoteLook::Routing] {
            let image = pixels(&noted(look, "Oui"), &view(1.0), theme);
            let (ground, line) = (look.ground().unwrap(), look.line().unwrap());
            assert_eq!(pixel(&image, 250, 35), theme.color(ground), "{look:?} {theme:?}");
            assert_eq!(pixel(&image, 200, 20), theme.color(line), "{look:?} {theme:?}");
        }
        // Un texte n'a pas de fond : le câble se voit dessous.
        let image = pixels(&noted(NoteLook::Text, "Oui"), &view(1.0), theme);
        assert_eq!(pixel(&image, 250, 35), theme.color(Token::Text));
    }
}

#[test]
fn le_svg_garde_les_colonnes_et_ne_laisse_pas_sortir_une_balise() {
    let svg = to_svg(&noted(NoteLook::Routing, TEXT), &view(1.0), SIZE, Theme::Light);
    assert!(
        svg.contains("xml:space=\"preserve\"") && svg.contains(">Réseau       Via<"),
        "{svg}"
    );
    assert!(svg.contains("&lt;ici&gt; &amp;"), "{svg}");
    assert!(!svg.contains("\u{202e}"));
}

/// Les colonnes sont aux mêmes pixels, que la ligne ait des espaces ou des lettres devant.
#[test]
fn les_colonnes_s_alignent_dans_l_image() {
    let text = "x            |\nxxxxxxxxxxxxx|";
    let image = pixels(&noted(NoteLook::Routing, text), &view(1.0), Theme::Light);
    let ground = Theme::Light.color(Token::Plan);
    let last = |y: std::ops::Range<u32>| {
        let mut all = (80..280).filter(|x| y.clone().any(|y| pixel(&image, *x, y) != ground));
        all.next_back()
    };
    let (first, second) = (last(30..44), last(48..62));
    assert!(first.is_some_and(|x| x > 160), "{first:?}");
    assert_eq!(first, second);
}

#[test]
fn de_loin_une_note_n_a_plus_que_son_cadre() {
    let scene = noted(NoteLook::Warning, "Ne pas couper");
    for zoom in [0.1, 1.0, 4.0] {
        let svg = to_svg(&scene, &view(zoom), SIZE, Theme::Light);
        assert_eq!(svg.contains("Ne pas couper"), zoom > 0.5, "{zoom}");
    }
}
