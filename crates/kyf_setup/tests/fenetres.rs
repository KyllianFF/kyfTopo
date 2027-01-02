//! Les fenêtres de l'installateur et du désinstallateur, hors écran, avec un faux moteur. Rien ne s'ouvre, rien ne s'installe.
#![allow(clippy::unwrap_used, reason = "un essai : s'arrêter est sa façon d'échouer")]

#[path = "fenetres/scenes.rs"]
mod scenes;
#[path = "../../kyf_desktop/tests/window/spoken.rs"]
mod spoken;

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect, Theme, accesskit::Role};
use egui_kittest::{Harness, HarnessBuilder, kittest::NodeT, kittest::Queryable};
use kyf_install::{Removed, Situation, Stop, Version};
use kyf_setup::setup::{Act, News, Page, Setup};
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
            spoken::listen(ctx);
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

/// L'installateur entier, avec un faux moteur : ce que l'on presse change la page.
struct Live {
    view: View,
    setup: Setup,
    acts: Vec<Act>,
}

const STEP: f32 = 1.0 / 60.0;

fn live(setup: Setup) -> Harness<'static, Live> {
    let window = Live {
        view: View::default(),
        setup,
        acts: Vec::new(),
    };
    let mut harness = Harness::builder()
        .with_size([710.0, 520.0])
        .with_theme(Theme::Light)
        .with_step_dt(STEP)
        .with_context_setup(|ctx| {
            theme::install(ctx);
            spoken::listen(ctx);
        })
        .build_ui_state(
            |ui, live: &mut Live| {
                let sheet = kyf_setup::installing::sheet(&live.setup, &scenes::home());
                if let Some(act) = live.view.show(ui, &sheet) {
                    live.acts.push(act);
                    live.setup.press(act);
                }
            },
            window,
        );
    // Le temps de lire la page.
    wait(&mut harness, 1.0);
    harness
}

fn wait(window: &mut Harness<'static, Live>, seconds: f32) {
    window.run_steps((seconds / STEP).round() as usize);
}

fn button(window: &Harness<'static, Live>, name: &str) -> Pos2 {
    let all = window.get_all_by_role_and_label(Role::Button, name);
    let button = all.into_iter().find(|one| one.rect().top() > 1.0).unwrap();
    button.rect().center()
}

fn mouse(window: &mut Harness<'static, Live>, pos: Pos2, pressed: bool) {
    window.event(Event::PointerMoved(pos));
    window.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    window.step();
}

fn click(window: &mut Harness<'static, Live>, pos: Pos2) {
    mouse(window, pos, true);
    mouse(window, pos, false);
}

fn key(window: &mut Harness<'static, Live>, key: Key, pressed: bool) {
    window.event(Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    window.step();
}

fn press(window: &mut Harness<'static, Live>, name: Key) {
    key(window, name, true);
    key(window, name, false);
}

/// Les pages où le bouton principal commence un travail, et laisse sa place à « Annuler ».
const STARTS: [(Situation, &str); 4] = [
    (Situation::Fresh, "Installer"),
    (Situation::Update(Version(0, 1, 0)), "Mettre à jour"),
    (Situation::Interrupted, "Reprendre"),
    (Situation::Same, "Réparer"),
];

/// Un double-clic, lent ou rapide, ne vaut qu'un clic : le second tombe sur un bouton qui vient d'arriver là.
#[test]
fn un_double_clic_ne_presse_qu_une_fois() {
    for (situation, name) in STARTS {
        for between in [0.02, 0.1, 0.3, 0.45] {
            let mut window = live(scenes::found(scenes::survey(situation)));
            let pos = button(&window, name);
            click(&mut window, pos);
            wait(&mut window, between);
            click(&mut window, pos);
            wait(&mut window, 1.0);
            assert_eq!(window.state().acts, [Act::Install], "« {name} », {between} s");
            assert!(!window.state().setup.is_cancelling, "« {name} », {between} s");
            // Plus tard, « Annuler » sert.
            let pos = button(&window, "Annuler");
            click(&mut window, pos);
            assert!(window.state().setup.is_cancelling);
        }
    }
}

/// Le même, sur « Annuler » : « Recommencer » arrive à sa place.
#[test]
fn un_double_clic_sur_annuler_ne_relance_pas() {
    let mut window = live(scenes::found(scenes::survey(Situation::Fresh)));
    window.state_mut().setup.press(Act::Install);
    wait(&mut window, 1.0);
    let pos = button(&window, "Annuler");
    click(&mut window, pos);
    window
        .state_mut()
        .setup
        .hear(News::Installed(Err(Stop::Cancelled)));
    wait(&mut window, 0.1);
    for _ in 0..2 {
        click(&mut window, pos);
        let again = button(&window, "Recommencer");
        click(&mut window, again);
    }
    wait(&mut window, 1.0);
    assert_eq!(window.state().acts, [Act::Cancel]);
    assert_eq!(window.state().setup.page, Page::Stopped(Stop::Cancelled));
}

/// Enfoncé sur une page et relâché sur la suivante, où le même bouton est au même endroit : il ne vaut pour aucune.
#[test]
fn un_clic_ne_vaut_que_pour_sa_page() {
    let mut window = live(scenes::found(scenes::survey(Situation::Same)));
    window.state_mut().setup.press(Act::Install);
    wait(&mut window, 1.0);
    let pos = button(&window, "Annuler");
    mouse(&mut window, pos, true);
    window
        .state_mut()
        .setup
        .hear(News::Forgotten(Ok(Removed { kept: vec![] })));
    window.state_mut().setup.page = Page::Update(Version(0, 1, 0));
    wait(&mut window, 1.0);
    let pos = button(&window, "Annuler");
    mouse(&mut window, pos, false);
    wait(&mut window, 0.2);
    assert_eq!(window.state().acts, []);
    assert!(!window.state().setup.is_over);
}

/// Entrée ou Espace, pressée deux fois de suite : la page suivante n'en reçoit rien, même si son bouton a déjà le clavier.
#[test]
fn une_touche_pressee_deux_fois_ne_presse_qu_une_fois() {
    for name in [Key::Enter, Key::Space] {
        let mut window = live(scenes::found(scenes::survey(Situation::Fresh)));
        press(&mut window, name);
        press(&mut window, Key::Tab);
        for _ in 0..4 {
            press(&mut window, name);
        }
        wait(&mut window, 1.0);
        assert_eq!(window.state().acts, [Act::Install], "{name:?}");
    }
}

/// Tenue, Windows la répète, bien après l'arrivée de la page : « Recommencer », qui vient de prendre le clavier, ne relance rien. Relâchée puis
/// pressée, elle sert.
#[test]
fn une_touche_tenue_ne_passe_pas_a_la_page_suivante() {
    for name in [Key::Enter, Key::Space] {
        let mut window = live(scenes::found(scenes::survey(Situation::Fresh)));
        window.state_mut().setup.press(Act::Install);
        window.state_mut().setup.press(Act::Cancel);
        wait(&mut window, 1.0);
        key(&mut window, name, true);
        window
            .state_mut()
            .setup
            .hear(News::Installed(Err(Stop::Cancelled)));
        for _ in 0..40 {
            wait(&mut window, 0.03);
            key(&mut window, name, true);
        }
        assert_eq!(window.state().acts, [], "{name:?}");
        key(&mut window, name, false);
        press(&mut window, name);
        assert_eq!(window.state().acts, [Act::Install], "{name:?}");
    }
}

/// Une touche tenue ne vaut qu'une fois, même si la page ne change pas : trente kyfTopo ne se lancent pas. Relâchée puis pressée, elle sert.
#[test]
fn une_touche_tenue_ne_presse_qu_une_fois_sur_la_meme_page() {
    for name in [Key::Enter, Key::Space] {
        let mut open = scenes::survey(Situation::Same);
        open.is_open = true;
        let mut window = live(scenes::found(open));
        window.state_mut().setup.press(Act::Install);
        window.state_mut().setup.take_tasks();
        wait(&mut window, 1.0);
        for _ in 0..30 {
            key(&mut window, name, true);
            wait(&mut window, 0.03);
        }
        assert_eq!(window.state().acts, [Act::Open], "{name:?}");
        key(&mut window, name, false);
        press(&mut window, name);
        assert_eq!(window.state().acts, [Act::Open; 2], "{name:?}");
        // La première demande n'est pas finie.
        let tasks = window.state_mut().setup.take_tasks();
        assert_eq!(tasks.len(), 1, "{name:?} {tasks:?}");
    }
}

/// Un échec arrivé sous le bas de la page se montre, et le lecteur d'écran le dit, même si la page ne change pas.
#[test]
fn un_lancement_rate_vient_sous_les_yeux() {
    use kyf_setup::leaving::{Act, Leaving, News};
    let mut window = Harness::builder()
        .with_size([470.0, 420.0])
        .with_step_dt(STEP)
        .with_context_setup(|ctx| {
            theme::install(ctx);
            spoken::listen(ctx);
        })
        .build_ui_state(
            |ui, (view, leaving): &mut (View, Leaving)| {
                let sheet = kyf_setup::removing::sheet(leaving, &scenes::home());
                view.show(ui, &sheet);
            },
            (View::default(), scenes::asked(&[Act::ToggleKeep])),
        );
    for _ in 0..2 {
        window.state_mut().1.press(Act::Open);
        window.run_steps(60);
        window.state_mut().1.hear(News::Ran(false));
        window.run_steps(60);
        let said = window
            .get_all_by_role(Role::Status)
            .filter_map(|node| node.accesskit_node().label());
        assert!(
            said.into_iter()
                .any(|said| said.contains("pas pu lancer kyfTopo"))
        );
        let strip = window.get_all_by_label_contains("pas pu lancer kyfTopo");
        let lowest = strip.map(|node| node.rect()).filter(|rect| rect.top() > 1.0);
        let lowest = lowest.map(|rect| rect.bottom()).fold(0.0, f32::max);
        let foot = window.get_by_label("Désinstaller et supprimer").rect().top();
        assert!(lowest > 1.0 && lowest < foot, "{lowest} sous {foot}");
    }
}

/// Le même échec à la fin d'une installation, dans la plus petite fenêtre : il se voit, il se dit, et le bouton sert encore.
#[test]
fn un_lancement_rate_se_voit_a_la_fin_de_l_installation() {
    let mut window = live(scenes::installed());
    window.set_size(egui::vec2(470.0, 420.0));
    window.state_mut().setup.take_tasks();
    window.run_steps(60);
    for times in 1..3 {
        window.get_by_label("Ouvrir kyfTopo").click();
        window.run_steps(60);
        let tasks = window.state_mut().setup.take_tasks();
        assert_eq!(tasks.len(), 1, "{times} {tasks:?}");
        window.state_mut().setup.hear(News::Ran(false));
        window.run_steps(60);
        let said = window
            .get_all_by_role(Role::Status)
            .filter_map(|node| node.accesskit_node().label());
        assert!(
            said.into_iter()
                .any(|said| said.contains("pas pu lancer kyfTopo"))
        );
        let strip = window.get_all_by_label_contains("pas pu lancer kyfTopo");
        let lowest = strip.map(|node| node.rect()).filter(|rect| rect.top() > 1.0);
        let lowest = lowest.map(|rect| rect.bottom()).fold(0.0, f32::max);
        let foot = window.get_by_label("Ouvrir kyfTopo").rect().top();
        assert!(lowest > 1.0 && lowest < foot, "{lowest} sous {foot}");
    }
}

/// Avec le texte à 200 %, le bandeau est plus haut que la place : c'est son début qui se voit.
#[test]
fn un_lancement_rate_se_voit_aussi_en_grand() {
    let same = scenes::found(scenes::survey(Situation::Same));
    let waiting = scenes::waiting();
    for (setup, name) in [
        (scenes::installed(), "Ouvrir kyfTopo"),
        (same, "Ouvrir kyfTopo"),
        (waiting, "Aller à kyfTopo"),
    ] {
        let mut window = live(setup);
        window.set_size(egui::vec2(470.0, 540.0));
        window.run_steps(2);
        window.ctx.set_zoom_factor(2.0);
        window.run_steps(60);
        assert_eq!(window.ctx.content_rect().width(), 235.0);
        window.get_by_label(name).click();
        window.run_steps(60);
        window.state_mut().setup.hear(News::Ran(false));
        window.run_steps(60);
        let strips = window.get_all_by_label_contains("pas pu lancer kyfTopo");
        let tops: Vec<f32> = strips.map(|node| node.rect().top()).collect();
        // Sous le plan, au-dessus des boutons. Le lecteur d'écran a le sien, hors de la page : tout en haut.
        assert!(tops.iter().any(|top| (59.0..150.0).contains(top)), "{tops:?}");
    }
}

/// Décocher « Garder… » change les boutons : la case se recoche aussitôt, mais « supprimer », qui vient d'arriver, attend.
#[test]
fn la_case_des_donnees_se_recoche_aussitot() {
    use kyf_setup::leaving::{Act, Leaving};
    let mut window = Harness::builder()
        .with_size([710.0, 520.0])
        .with_step_dt(STEP)
        .with_context_setup(|ctx| {
            theme::install(ctx);
            spoken::listen(ctx);
        })
        .build_ui_state(
            |ui, (view, leaving, acts): &mut (View, Leaving, Vec<Act>)| {
                let sheet = kyf_setup::removing::sheet(leaving, &scenes::home());
                if let Some(act) = view.show(ui, &sheet) {
                    acts.push(act);
                    leaving.press(act);
                }
            },
            (View::default(), scenes::asked(&[]), Vec::new()),
        );
    window.run_steps(60);
    let keep = "Garder mes réglages, mes versions et mes brouillons";
    for keeps in [false, true, false] {
        window.get_by_role_and_label(Role::CheckBox, keep).click();
        window.run_steps(4);
        assert_eq!(window.state().1.keeps, keeps);
    }
    let erase = |window: &mut Harness<'static, _>| {
        window.get_by_label("Désinstaller et supprimer").click();
        window.run_steps(2);
    };
    erase(&mut window);
    assert_eq!(window.state().2, [Act::ToggleKeep; 3]);
    window.run_steps(40);
    erase(&mut window);
    assert_eq!(window.state().2.last(), Some(&Act::Remove));
}

#[test]
fn entree_presse_le_premier_bouton() {
    let (_, sheet) = scenes::installer().swap_remove(0);
    let mut window = open(builder(Theme::Light, [710.0, 520.0], 1.0), sheet);
    window.run_steps(30);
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
    window.run_steps(30);
    window.get_by_role_and_label(Role::CheckBox, "Bureau").click();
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
                // Comme pour de vrai, un échec arrive sur une page déjà là.
                let mut calm = sheet.clone();
                calm.trouble = None;
                let mut window = open(builder(theme, size, scale).wgpu(), calm);
                theme::set_contrast(&window.ctx, is_contrast);
                window.run();
                window.state_mut().sheet.trouble = sheet.trouble;
                window.run();
                let image = window.render().unwrap();
                image
                    .save(folder.join(format!("{name}-{kind}-{tone}.png")))
                    .unwrap();
            }
        }
    }
}
