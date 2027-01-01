//! Les fenêtres de l'installateur et du désinstallateur, hors écran, avec un faux moteur. Rien ne s'ouvre, rien ne s'installe.
#![allow(clippy::unwrap_used, reason = "un essai : s'arrêter est sa façon d'échouer")]

#[path = "fenetres/scenes.rs"]
mod scenes;

use eframe::egui::{Key, Rect, Theme, accesskit::Role};
use egui_kittest::{Harness, HarnessBuilder, kittest::NodeT, kittest::Queryable};
use kyf_setup::sheet::Sheet;
use kyf_setup::view::View;
use kyf_ui::theme;

/// Une fenêtre, sa page, et ce que l'on y a pressé.
struct Window<A> {
    view: View,
    sheet: Sheet<A>,
    pressed: Vec<A>,
}

/// La taille de la planche, la petite, la petite avec le texte à 200 %, une très grande, et la plus petite permise.
const SIZES: [([f32; 2], f32); 6] = [
    ([710.0, 520.0], 1.0),
    ([470.0, 540.0], 1.0),
    ([470.0, 540.0], 2.0),
    ([710.0, 520.0], 1.5),
    ([3440.0, 1440.0], 1.0),
    ([470.0, 420.0], 1.0),
];

/// Une fenêtre de cette taille, en pixels de Windows. `scale` : son réglage « Taille du texte ».
fn builder<A: Copy + 'static>(
    theme: Theme,
    [width, height]: [f32; 2],
    scale: f32,
) -> HarnessBuilder<Window<A>> {
    Harness::builder()
        .with_size([width / scale, height / scale])
        .with_theme(theme)
        .with_step_dt(1.0 / 30.0)
        .with_max_steps(60)
        .with_render_cursor(false)
        .with_context_setup(move |ctx| {
            theme::install(ctx);
            ctx.set_zoom_factor(scale);
        })
}

fn open<A: Copy + 'static>(
    builder: HarnessBuilder<Window<A>>,
    sheet: Sheet<A>,
) -> Harness<'static, Window<A>> {
    let window = Window {
        view: View::default(),
        sheet,
        pressed: Vec::new(),
    };
    let mut harness = builder.build_ui_state(
        |ui, window: &mut Window<A>| {
            let pressed = window.view.show(ui, &window.sheet);
            window.pressed.extend(pressed);
        },
        window,
    );
    harness.run();
    harness
}

fn whole(size: [f32; 2], scale: f32) -> Rect {
    Rect::from_min_size(
        eframe::egui::Pos2::ZERO,
        eframe::egui::vec2(size[0], size[1]) / scale,
    )
}

/// Sur chaque page et à chaque taille, chaque bouton est entier dans la fenêtre, aucun n'en couvre un autre, et le premier a le clavier.
fn check<A: Copy + 'static>(name: &str, sheet: &Sheet<A>) {
    for (size, scale) in SIZES {
        let window = open(builder(Theme::Light, size, scale), sheet.clone());
        let mut places = Vec::new();
        for press in &sheet.presses {
            // « Fermer » est aussi le nom de la croix, tout en haut.
            let all = window.get_all_by_role_and_label(Role::Button, press.name);
            let button = all.into_iter().find(|one| one.rect().top() > 1.0).unwrap();
            let place = button.rect();
            assert!(
                whole(size, scale).expand(0.1).contains_rect(place),
                "{name}, {size:?} à {scale} : « {} » dépasse, {place:?}",
                press.name
            );
            assert!(
                places
                    .iter()
                    .all(|other: &Rect| !other.shrink(0.5).intersects(place)),
                "{name}, {size:?} à {scale} : « {} » en couvre un autre",
                press.name
            );
            places.push(place);
            let is_first = press.is_first && press.why_not.is_none();
            assert_eq!(
                button.is_focused(),
                is_first,
                "{name} : clavier sur « {} »",
                press.name
            );
            assert_eq!(
                button.accesskit_node().is_disabled(),
                press.why_not.is_some(),
                "{name} : « {} »",
                press.name
            );
        }
        // Aucun texte ne sort par le côté.
        for text in window.get_all_by(|node| matches!(node.role(), Role::Label | Role::Heading | Role::Link))
        {
            // Une annonce n'a pas de place à elle.
            let node = text.accesskit_node();
            let Some(bounds) = node.bounding_box() else {
                continue;
            };
            let right = bounds.x1 as f32 / window.ctx.pixels_per_point();
            assert!(
                right <= whole(size, scale).right() - 12.0,
                "{name}, {size:?} à {scale} : {:?} est coupé à droite, {right}",
                node.value().or(node.label())
            );
        }
        // Les boutons restent sous ce qui défile.
        for control in ["Réduire", "Fermer"] {
            let all = window.get_all_by_role_and_label(Role::Button, control);
            assert!(
                all.into_iter().any(|one| one.rect().top() < 1.0),
                "{name} : {control}"
            );
        }
    }
}

#[test]
fn chaque_page_de_l_installateur_tient_a_toutes_les_tailles() {
    for (name, sheet) in scenes::installer() {
        check(name, &sheet);
    }
}

#[test]
fn chaque_page_du_desinstallateur_tient_a_toutes_les_tailles() {
    for (name, sheet) in scenes::uninstaller() {
        check(name, &sheet);
    }
}

/// « Pour tous » n'est pas encore fait : la fenêtre n'en parle pas, même grisé.
#[test]
fn pour_tous_n_est_pas_propose() {
    for (name, sheet) in scenes::installer() {
        if name == "18-pour-tous" {
            continue;
        }
        let said = format!("{sheet:?}").to_lowercase();
        assert!(
            !said.contains("pour tous") && !said.contains("pour qui"),
            "{name}"
        );
    }
}

/// Aucune page ne montre le nom du compte, et aucune ne reste sans sortie.
#[test]
fn chaque_page_a_une_sortie_et_tait_le_compte() {
    let installer = scenes::installer().into_iter();
    let installer = installer.map(|(name, sheet)| (name, format!("{sheet:?}"), sheet.presses.len()));
    let uninstaller = scenes::uninstaller().into_iter();
    let uninstaller = uninstaller.map(|(name, sheet)| (name, format!("{sheet:?}"), sheet.presses.len()));
    for (name, said, presses) in installer.chain(uninstaller) {
        assert!(!said.contains("Compte"), "{name}");
        // Un retrait commencé va au bout : il n'a pas de bouton.
        assert!(presses > 0 || name == "53-pendant", "{name}");
    }
}

#[test]
fn entree_presse_le_premier_bouton() {
    let (_, sheet) = scenes::installer().swap_remove(0);
    let mut window = open(builder(Theme::Light, [710.0, 520.0], 1.0), sheet);
    window.key_press(Key::Enter);
    window.run();
    assert_eq!(window.state().pressed, [kyf_setup::setup::Act::Install]);
}

/// Tab atteint tout ce qui se presse, dans la plus petite fenêtre aussi : ce qui a défilé revient sous les yeux.
#[test]
fn tout_s_atteint_au_clavier() {
    let (_, sheet) = scenes::installer().swap_remove(1);
    let mut window = open(builder(Theme::Light, [470.0, 420.0], 1.0), sheet);
    let names = [
        "Changer…",
        "Menu Démarrer",
        "Bureau",
        "Ouvrir les fichiers .kyftopo avec kyfTopo",
        "Proposer kyfTopo pour .drawio et .vsdx",
        "Retour",
        "Installer",
    ];
    let mut reached = Vec::new();
    for _ in 0..14 {
        window.key_press(Key::Tab);
        window.run();
        for name in names {
            let node = window.get_by_label(name);
            if node.is_focused() && !reached.contains(&name) {
                assert!(
                    whole([470.0, 420.0], 1.0).contains_rect(node.rect()),
                    "{name} : {:?}",
                    node.rect()
                );
                reached.push(name);
            }
        }
    }
    assert_eq!(reached.len(), names.len(), "{reached:?}");
}

#[test]
fn une_case_se_dit_et_se_presse() {
    use kyf_setup::setup::{Act, Choice};
    let (_, sheet) = scenes::installer().swap_remove(1);
    let mut window = open(builder(Theme::Light, [710.0, 520.0], 1.0), sheet);
    let desk = window.get_by_role_and_label(Role::CheckBox, "Bureau");
    assert_eq!(
        desk.accesskit_node().toggled(),
        Some(eframe::egui::accesskit::Toggled::False)
    );
    desk.click();
    window.run();
    assert_eq!(window.state().pressed, [Act::Toggle(Choice::Desktop)]);
}

/// Windows seulement : il y a toujours un rendu logiciel (WARP), alors que les machines Linux de la CI n'ont rien.
#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::{Mutex, PoisonError};

    /// Un rendu à la fois : WARP s'arrête net quand deux essais dessinent ensemble.
    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn la_fenetre_se_dessine() {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        for theme in [Theme::Light, Theme::Dark] {
            let (_, sheet) = scenes::installer().swap_remove(2);
            let mut window = open(builder(theme, [710.0, 520.0], 1.0).wgpu(), sheet);
            let image = window.render().unwrap();
            let surface = theme::Palette::now(&window.ctx).surface.to_array();
            assert_eq!(image.get_pixel(700, 440).0, surface);
            assert!(image.pixels().filter(|pixel| pixel.0 != surface).count() > 50_000);
        }
    }

    /// Chaque page, claire, foncée et en contraste élevé, à la taille de la planche, petite, et avec le texte à 200 %. Écrit dans le dossier
    /// que nomme `KYFTOPO_CAPTURES`. `KYFTOPO_PAGES` : le début des noms voulus.
    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_pages() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let only = std::env::var("KYFTOPO_PAGES").unwrap_or_default();
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        for (name, sheet) in scenes::installer() {
            if name.starts_with(&only) {
                write(&folder, name, &sheet);
            }
        }
        for (name, sheet) in scenes::uninstaller() {
            if name.starts_with(&only) {
                write(&folder, name, &sheet);
            }
        }
    }

    fn write<A: Copy + 'static>(folder: &std::path::Path, name: &str, sheet: &Sheet<A>) {
        for (theme, is_contrast, tone) in [
            (Theme::Light, false, "clair"),
            (Theme::Dark, false, "fonce"),
            (Theme::Dark, true, "contraste"),
        ] {
            for (size, scale, kind) in [
                ([710.0, 520.0], 1.0, "planche"),
                ([470.0, 540.0], 1.0, "petite"),
                ([470.0, 540.0], 2.0, "texte-200"),
            ] {
                let mut window = open(builder(theme, size, scale).wgpu(), sheet.clone());
                theme::set_contrast(&window.ctx, is_contrast);
                window.run();
                let image = window.render().unwrap();
                image
                    .save(folder.join(format!("{name}-{kind}-{tone}.png")))
                    .unwrap();
            }
        }
    }
}
