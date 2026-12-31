//! Ouvre la vraie fenêtre, l'agrandit par à-coups, et lit à l'écran la partie découverte pendant que l'image
//! suivante est retenue. Puis recommence sans la barre de titre de Windows, avec notre écouteur, et agrandit la fenêtre à tout l'écran.
//! Le contour de notre fenêtre doit être celui de la première, devant le même fond uni.
//! Dans les deux, un vrai clic droit sur la barre doit ouvrir le menu de Windows. Agrandie, notre fenêtre doit laisser son bord à une barre des
//! tâches cachée : l'essai la cache, puis lui rend son réglage.
//! Là, il demande aussi à la fenêtre ce que Windows lui demande sous la souris, clique sur Agrandir sans souris, et contrôle la sortie.
//!
//! Il prend l'écran : il ne tourne qu'avec `--ignored` et `KYFTOPO_BUREAU=1`, sur la machine Windows de la CI
//! (`.github/workflows/verification.yml`). Jamais sur un poste où quelqu'un travaille.

use std::process::ExitCode;

fn main() -> ExitCode {
    if !std::env::args().any(|word| word == "--ignored" || word == "--include-ignored") {
        println!("bureau : ignoré, il ouvre une fenêtre (voir l'en-tête du fichier).");
        return ExitCode::SUCCESS;
    }
    if std::env::var("KYFTOPO_BUREAU").as_deref() != Ok("1") {
        eprintln!("bureau : refusé. Il prend l'écran ; seule la CI pose KYFTOPO_BUREAU=1.");
        return ExitCode::FAILURE;
    }
    open()
}

#[cfg(not(windows))]
fn open() -> ExitCode {
    println!("bureau : rien à vérifier hors de Windows.");
    ExitCode::SUCCESS
}

#[cfg(windows)]
fn open() -> ExitCode {
    windows::open()
}

#[cfg(windows)]
mod windows {
    use eframe::egui::{Context, Theme, Ui, Vec2, ViewportCommand, WindowLevel, vec2};
    use kyf_desktop::app::{App, Sample};
    use kyf_desktop::theme;
    use kyf_windows::screen::{Backdrop, Place, Probe, Taskbar, above, call_taskbar, pixel, rim, spared};
    use kyf_windows::{Area, TitleBar, Zones};
    use std::process::ExitCode;
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    /// Petites : l'écran de la CI fait 1 024 sur 768.
    const SIZES: [Vec2; 4] = [
        vec2(500.0, 560.0),
        vec2(540.0, 590.0),
        vec2(640.0, 610.0),
        vec2(840.0, 660.0),
    ];
    /// Une couleur absente du plan.
    const WITNESS: [u8; 3] = [200, 0, 200];
    /// Le fond derrière les fenêtres. Leur contour le laisse voir : une ligne pleine, claire ou sombre, ne peut pas lui ressembler.
    const BEHIND: [u8; 3] = [0, 140, 60];
    /// Où lire ce fond, à droite de la fenêtre : assez loin pour que son ombre n'y soit plus, assez près pour rester dans l'écran.
    const ASIDE: i32 = 80;
    /// Le temps que Windows montre la fenêtre agrandie, l'image étant retenue.
    const HELD: Duration = Duration::from_millis(300);
    /// Le même, quand elle prend tout l'écran : Windows l'anime.
    const HELD_WHOLE: Duration = Duration::from_millis(700);
    /// Le temps que la fenêtre se pose.
    const SETTLED: Duration = Duration::from_millis(800);
    /// Le temps que Windows cache la barre des tâches, la montre ou la remette.
    const TASKBAR: Duration = Duration::from_secs(5);
    /// Le temps qu'elle remonte sous la souris.
    const RISES: Duration = Duration::from_millis(1500);
    /// Au-delà, quelque chose n'arrive pas.
    const LIMIT: Duration = Duration::from_secs(60);
    /// Les deux fenêtres ont eu tout leur temps : la fermeture de l'une d'elles est bloquée.
    const BLOCKED: Duration = Duration::from_secs(150);

    /// Un menu a une marge invisible autour de lui.
    const NEAR: i32 = 24;

    /// Notre barre, en pixels du contenu.
    const BAR: Area = Area {
        left: 0,
        top: 0,
        right: 300,
        bottom: 40,
    };
    const MAXIMIZE: Area = Area {
        left: 400,
        top: 0,
        right: 446,
        bottom: 40,
    };
    /// Un point d'Agrandir.
    const ON_MAXIMIZE: (i32, i32) = (MAXIMIZE.left + 20, 20);

    /// Où cliquer du bouton droit, et si un menu doit s'ouvrir là. La barre de Windows est au-dessus du contenu.
    const CLICKS_WINDOWS: [((i32, i32), bool); 1] = [((200, -12), true)];
    /// La nôtre, puis à côté d'elle, comme sur un onglet, puis encore la nôtre.
    const CLICKS_OURS: [((i32, i32), bool); 3] = [((100, 20), true), ((350, 20), false), ((200, 30), true)];

    /// Ce que montre une série : le thème, et la couleur posée à la place de celle de l'application.
    ///
    /// Le témoin prouve que l'essai regarde bien la partie découverte, et que c'est ce réglage qui la peint : sans
    /// lui, une image étirée par Windows aurait aussi la couleur du plan.
    const SERIES: [(Theme, Option<[u8; 3]>); 3] = [
        (Theme::Light, None),
        (Theme::Dark, None),
        (Theme::Dark, Some(WITNESS)),
    ];

    #[derive(Default)]
    struct Report {
        lines: Vec<String>,
        faults: usize,
        /// Fenêtres allées jusqu'au bout.
        done: usize,
        /// Fenêtres dont la sortie est passée par `on_exit`.
        left: usize,
        /// Le contour en haut de la fenêtre de Windows, pour chaque série et chaque largeur.
        rims: Vec<(usize, i32, [[u8; 3]; 3])>,
    }

    enum Stage {
        /// La fenêtre prend la première taille, puis se pose.
        Settle {
            series: usize,
            since: Option<Instant>,
        },
        /// La taille `next` est demandée ; l'image qui la suit sera retenue.
        Grow {
            series: usize,
            next: usize,
        },
        /// Un clic droit est en cours. Le fil rend la place du menu ouvert.
        Click {
            turn: usize,
            running: Option<JoinHandle<Option<Area>>>,
        },
        /// Agrandie, la barre des tâches se cache.
        Hide {
            back: Vec2,
            old: Option<Area>,
            taskbar: Option<Taskbar>,
            since: Instant,
        },
        /// La souris est au bord où elle se cache.
        Rise {
            back: Vec2,
            old: Option<Area>,
            taskbar: Option<Taskbar>,
            since: Instant,
        },
        /// Elle a retrouvé son réglage.
        Show {
            back: Vec2,
            old: Option<Area>,
            since: Instant,
        },
        /// Tout l'écran est demandé, puis rendu. `back` : la taille d'avant, une fois l'image agrandie passée.
        Whole {
            back: Option<Vec2>,
            since: Instant,
        },
        Close,
    }

    struct Held {
        app: App,
        /// Notre écouteur, sur la fenêtre sans décorations.
        bar: Option<TitleBar>,
        /// Ce que l'on voit à travers le contour.
        _behind: Backdrop,
        /// Lui parle comme Windows.
        probe: Option<Probe>,
        stage: Stage,
        started: Instant,
        is_done: bool,
        /// Taille de la dernière image montrée, en pixels.
        shown: Vec2,
        report: Arc<Mutex<Report>>,
    }

    impl Held {
        fn step(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
            let density = ctx.pixels_per_point();
            let size = (ctx.content_rect().size() * density).round();
            let grown = size != self.shown;
            let resize = |to: Vec2| ctx.send_viewport_cmd(ViewportCommand::InnerSize(to / density));
            let is_active = ctx.input(|input| input.viewport().focused == Some(true));
            let stage = std::mem::replace(&mut self.stage, Stage::Close);
            self.stage = match stage {
                Stage::Settle { series, since } => {
                    let Some((theme, witness)) = SERIES.get(series).copied() else {
                        self.stage = Stage::Click {
                            turn: 0,
                            running: None,
                        };
                        return;
                    };
                    // Le contour n'est pas le même quand une autre fenêtre a le clavier.
                    if !is_active {
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                    match since {
                        None => {
                            ctx.set_theme(theme);
                            resize(SIZES[0]);
                            Stage::Settle {
                                series,
                                since: Some(Instant::now()),
                            }
                        }
                        // L'ouverture de la fenêtre est animée : on attend qu'elle soit finie.
                        Some(at) if at.elapsed() < SETTLED => Stage::Settle { series, since },
                        Some(_) => {
                            if let Some(color) = witness {
                                self.check(kyf_windows::set_background(frame, color), "témoin posé");
                            }
                            resize(SIZES[1]);
                            Stage::Grow { series, next: 1 }
                        }
                    }
                }
                Stage::Grow { series, next } if grown => {
                    self.look(frame, series, size, HELD);
                    self.check(is_active, &format!("fenêtre au premier plan, série {series}"));
                    self.line(frame, series, size);
                    match SIZES.get(next + 1) {
                        Some(to) => {
                            resize(*to);
                            Stage::Grow {
                                series,
                                next: next + 1,
                            }
                        }
                        None => Stage::Settle {
                            series: series + 1,
                            since: None,
                        },
                    }
                }
                Stage::Click { turn, running } => {
                    let clicks = if self.bar.is_some() {
                        &CLICKS_OURS[..]
                    } else {
                        &CLICKS_WINDOWS[..]
                    };
                    match (clicks.get(turn), running) {
                        (Some(((x, y), _)), None) => {
                            let running = self.probe.as_ref().and_then(|probe| probe.right_click(*x, *y));
                            self.check(running.is_some(), "de quoi faire un clic droit");
                            // Sans lui, le tour suivant.
                            let turn = turn + usize::from(running.is_none());
                            Stage::Click { turn, running }
                        }
                        (Some((at, opens)), Some(running)) if running.is_finished() => {
                            self.menu(*at, *opens, running.join().ok().flatten());
                            Stage::Click {
                                turn: turn + 1,
                                running: None,
                            }
                        }
                        (Some(_), running) => Stage::Click { turn, running },
                        (None, _) if self.bar.is_some() => {
                            self.places(size, false);
                            self.click();
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
                            Stage::Whole {
                                back: None,
                                since: Instant::now(),
                            }
                        }
                        (None, _) => Stage::Close,
                    }
                }
                Stage::Hide {
                    back,
                    old,
                    taskbar,
                    since,
                } => {
                    let now = self.content();
                    let wanted = now.and_then(spared);
                    if wanted.is_some() && now == wanted {
                        self.check(
                            true,
                            &format!("bord laissé à la barre cachée : {old:?}, puis {now:?}"),
                        );
                        now.map(call_taskbar);
                        Stage::Rise {
                            back,
                            old,
                            taskbar,
                            since: Instant::now(),
                        }
                    } else if since.elapsed() < TASKBAR {
                        Stage::Hide {
                            back,
                            old,
                            taskbar,
                            since,
                        }
                    } else {
                        // Sans barre à cacher, il n'y a rien à contrôler : on le dit.
                        if taskbar.is_none() || wanted.is_none() {
                            self.say(
                                "        barre des tâches cachée : pas essayé, ce poste n'en cache pas"
                                    .to_owned(),
                            );
                        } else {
                            self.check(
                                false,
                                &format!("bord laissé à la barre cachée : {now:?} pour {wanted:?}"),
                            );
                        }
                        drop(taskbar);
                        Stage::Show {
                            back,
                            old,
                            since: Instant::now(),
                        }
                    }
                }
                Stage::Rise {
                    back,
                    old,
                    taskbar,
                    since,
                } if since.elapsed() >= RISES => {
                    // Seulement dit : une machine sans personne ne la montre peut-être jamais.
                    let place = taskbar.as_ref().and_then(Taskbar::place);
                    self.say(format!("        barre des tâches, la souris au bord : {place:?}"));
                    drop(taskbar);
                    Stage::Show {
                        back,
                        old,
                        since: Instant::now(),
                    }
                }
                Stage::Show { back, old, since } => {
                    let now = self.content();
                    let is_back = now == old;
                    if is_back || since.elapsed() >= TASKBAR {
                        self.check(
                            is_back,
                            &format!("barre des tâches revenue : {now:?} pour {old:?}"),
                        );
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                        Stage::Whole {
                            back: Some(back),
                            since: Instant::now(),
                        }
                    } else {
                        Stage::Show { back, old, since }
                    }
                }
                Stage::Whole { back: None, .. } if grown => {
                    self.look(frame, SERIES.len() - 1, size, HELD_WHOLE);
                    Stage::Whole {
                        back: Some(self.shown),
                        since: Instant::now(),
                    }
                }
                Stage::Whole {
                    back: Some(back),
                    since,
                } if since.elapsed() >= SETTLED => {
                    let is_whole = ctx.input(|input| input.viewport().maximized == Some(true));
                    if is_whole {
                        self.whole(frame, size);
                        self.places(size, true);
                        Stage::Hide {
                            back,
                            old: self.content(),
                            taskbar: Taskbar::hide(),
                            since: Instant::now(),
                        }
                    } else {
                        self.check(size == back, &format!("rendue à {back:?} : {size:?}"));
                        Stage::Close
                    }
                }
                same => same,
            };
            self.shown = size;
        }

        /// Lit la partie découverte. L'image en cours n'est pas encore partie : l'écran montre l'ancienne, plus petite.
        fn look(&self, frame: &eframe::Frame, series: usize, size: Vec2, held: Duration) {
            std::thread::sleep(held);
            let (theme, _) = SERIES[series];
            let wanted = wanted(series);
            let old = self.shown;
            for share in [0.2, 0.5, 0.8] {
                let right = vec2(old.x + (size.x - old.x) * share, size.y * share);
                let below = vec2(old.x * share, old.y + (size.y - old.y) * share);
                for (side, place) in [("à droite", right), ("en bas", below)] {
                    let seen = pixel(frame, place.x as i32, place.y as i32);
                    self.check(
                        seen.is_some_and(|seen| close(seen, wanted)),
                        &format!(
                            "{theme:?}, {}x{} vers {}x{}, {side} : {seen:?} pour {wanted:?}",
                            old.x, old.y, size.x, size.y
                        ),
                    );
                }
            }
        }

        /// Windows met un contour translucide autour de toute fenêtre. Le nôtre doit être le même que celui d'une fenêtre ordinaire, et
        /// notre contenu commencer juste dessous : ni boutons de Windows dans le coin découvert, ni seconde ligne.
        fn line(&self, frame: &eframe::Frame, series: usize, size: Vec2) {
            let width = size.x as i32;
            // Sans ce fond, deux contours pareils ne diraient rien de ce qu'ils laissent voir.
            let beside = pixel(frame, width + ASIDE, size.y as i32 / 2);
            self.check(
                beside.is_some_and(|beside| close(beside, BEHIND)),
                &format!("fond uni à côté, série {series}, {width} : {beside:?} pour {BEHIND:?}"),
            );
            let [Some(a), Some(b), Some(c)] =
                [0.25, 0.5, 0.75].map(|share| rim(frame, (size.x * share) as i32))
            else {
                return self.check(false, &format!("contour illisible, série {series}"));
            };
            let ours = [a, b, c];
            if self.bar.is_none() {
                self.say(format!(
                    "        contour de Windows, série {series}, {width} : {ours:?}"
                ));
                let mut report = self.report.lock().unwrap_or_else(PoisonError::into_inner);
                return report.rims.push((series, width, ours));
            }
            // Une ligne de plus entre le contour et le contenu échapperait aux couleurs lues ci-dessous.
            let above = above(frame);
            self.check(
                above == Some(1),
                &format!("contenu une ligne sous le haut, série {series}, {width} : {above:?}"),
            );
            let theirs = self.rim_of_windows(series, width);
            let is_same = |theirs: [[u8; 3]; 3]| ours.iter().zip(theirs).all(|(a, b)| close(*a, b));
            self.check(
                theirs.is_some_and(is_same),
                &format!("contour en haut, série {series}, {width} : {ours:?} pour {theirs:?}"),
            );
            let wanted = wanted(series);
            // Le coin lui-même peut être arrondi.
            let (right, left) = (width - 12, self.shown.x as i32 + 2);
            let wrong = (left.max(right - 150)..right)
                .step_by(6)
                .flat_map(|x| [0, 1, 2, 3, 10, 20, 30].map(|y| (x, y)))
                .map(|(x, y)| (x, y, pixel(frame, x, y)))
                .find(|(.., seen)| !seen.is_some_and(|seen| close(seen, wanted)));
            self.check(
                wrong.is_none(),
                &format!("coin en haut à droite, série {series} : {wrong:?} pour {wanted:?}"),
            );
            // Sur notre image, rien ne tranche entre ses deux premières lignes : le trait de l'onglet en couvre deux.
            let strange = [0.25, 0.5, 0.75]
                .map(|share| (self.shown.x * share) as i32)
                .map(|x| (x, pixel(frame, x, 0), pixel(frame, x, 1)))
                .into_iter()
                .find(|(_, first, second)| !first.zip(*second).is_some_and(|(a, b)| close(a, b)));
            self.check(
                strange.is_none(),
                &format!("première ligne du contenu, série {series} : {strange:?}"),
            );
        }

        fn rim_of_windows(&self, series: usize, width: i32) -> Option<[[u8; 3]; 3]> {
            let report = self.report.lock().unwrap_or_else(PoisonError::into_inner);
            let mut rims = report.rims.iter();
            rims.find(|rim| (rim.0, rim.1) == (series, width))
                .map(|rim| rim.2)
        }

        /// Agrandie, elle tient dans l'écran : ses quatre coins s'y voient.
        fn whole(&self, frame: &eframe::Frame, size: Vec2) {
            let (right, bottom) = (size.x as i32 - 1, size.y as i32 - 1);
            for (x, y) in [(0, 0), (right, 0), (0, bottom), (right, bottom)] {
                let seen = pixel(frame, x, y);
                self.check(seen.is_some(), &format!("agrandie, coin {x} {y} : {seen:?}"));
            }
            // Rien de l'application n'est de la couleur du témoin : la dernière image couvre donc toute la fenêtre.
            let edge = pixel(frame, right - 2, bottom / 2);
            self.check(
                edge.is_some_and(|edge| !close(edge, WITNESS)),
                &format!("agrandie, bord droit : {edge:?}"),
            );
        }

        /// Dans la vraie fenêtre d'eframe, l'écouteur entend le premier. Agrandie, elle n'a plus de bord.
        fn places(&self, size: Vec2, is_whole: bool) {
            let (right, bottom) = (size.x as i32, size.y as i32);
            let edge = |edge, inside| if is_whole { inside } else { edge };
            for ((x, y), wanted) in [
                ((1, 1), edge(Place::TopLeft, Place::Bar)),
                ((100, 1), edge(Place::Top, Place::Bar)),
                ((1, 300), edge(Place::Left, Place::Content)),
                ((right - 2, 300), edge(Place::Right, Place::Content)),
                // Le contenu dépasse d'une ligne en bas : winit le descend d'autant en haut.
                ((200, bottom - 3), edge(Place::Bottom, Place::Content)),
                ((100, 20), Place::Bar),
                (ON_MAXIMIZE, Place::Maximize),
                ((350, 20), Place::Content),
                ((200, 300), Place::Content),
            ] {
                let seen = self.probe.as_ref().and_then(|probe| probe.place(x, y));
                self.check(
                    seen == Some(wanted),
                    &format!("agrandie {is_whole}, sous {x} {y} : {seen:?} pour {wanted:?}"),
                );
            }
        }

        fn content(&self) -> Option<Area> {
            self.probe.as_ref().and_then(Probe::content)
        }

        /// Le menu de Windows s'ouvre sous la souris, ou nulle part.
        fn menu(&self, (x, y): (i32, i32), opens: bool, menu: Option<Area>) {
            let at = self.content().map(|content| (content.left + x, content.top + y));
            let is_near = |menu: Area| {
                at.is_some_and(|at| (menu.left - at.0).abs() <= NEAR && (menu.top - at.1).abs() <= NEAR)
            };
            self.check(
                menu.map(is_near) == opens.then_some(true),
                &format!("clic droit en {at:?}, menu attendu {opens} : {menu:?}"),
            );
        }

        /// Un clic sur Agrandir, sans souris : l'application le relève, une seule fois.
        fn click(&self) {
            let (Some(bar), Some(probe)) = (&self.bar, &self.probe) else {
                return self.check(false, "de quoi cliquer sur Agrandir");
            };
            let was_clicked = bar.take_maximize_click();
            let is_sent = probe.click_maximize(ON_MAXIMIZE.0, ON_MAXIMIZE.1);
            let clicks = [bar.take_maximize_click(), bar.take_maximize_click()];
            self.check(
                !was_clicked && is_sent && clicks == [true, false],
                &format!("clic sur Agrandir : avant {was_clicked}, envoyé {is_sent}, relevé {clicks:?}"),
            );
        }

        fn check(&self, good: bool, what: &str) {
            self.say(format!("{} {what}", if good { "  bon  " } else { "FAUTE  " }));
            if !good {
                self.report.lock().unwrap_or_else(PoisonError::into_inner).faults += 1;
            }
        }

        fn say(&self, line: String) {
            self.report
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .lines
                .push(line);
        }
    }

    fn ground(theme: Theme) -> [u8; 3] {
        let ground = theme::color(theme::Palette::of(theme).scene, kyf_scene::Token::Plan);
        [ground.r(), ground.g(), ground.b()]
    }

    /// La couleur attendue dans la partie découverte.
    fn wanted(series: usize) -> [u8; 3] {
        let (theme, witness) = SERIES[series];
        witness.unwrap_or_else(|| ground(theme))
    }

    /// L'écran peut arrondir une couleur d'une unité.
    fn close(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2)
    }

    impl eframe::App for Held {
        fn clear_color(&self, visuals: &eframe::egui::Visuals) -> [f32; 4] {
            self.app.clear_color(visuals)
        }

        fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
            self.app.ui(ui, frame);
            let ctx = ui.ctx().clone();
            if self.started.elapsed() > LIMIT {
                self.check(false, "fini à temps");
                self.stage = Stage::Close;
            }
            self.step(&ctx, frame);
            if matches!(self.stage, Stage::Close) {
                if !std::mem::replace(&mut self.is_done, true) {
                    self.report.lock().unwrap_or_else(PoisonError::into_inner).done += 1;
                }
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            ctx.request_repaint();
        }

        /// Comme le fera l'application : l'écouteur part avant celui d'AccessKit.
        fn on_exit(&mut self) {
            let ours = |probe: &Option<Probe>| probe.as_ref()?.place(ON_MAXIMIZE.0, ON_MAXIMIZE.1);
            if let Some(bar) = self.bar.take() {
                let before = ours(&self.probe);
                drop(bar);
                // La fenêtre vit encore, et répond sans nous.
                let after = ours(&self.probe);
                self.check(
                    before == Some(Place::Maximize) && after.is_some_and(|after| after != Place::Maximize),
                    &format!("écouteur retiré à la sortie : {before:?}, puis {after:?}"),
                );
            }
            self.report.lock().unwrap_or_else(PoisonError::into_inner).left += 1;
        }
    }

    fn run(is_ours: bool, report: &Arc<Mutex<Report>>) -> eframe::Result {
        let mut options = kyf_desktop::options();
        options.viewport = options
            .viewport
            .with_inner_size(SIZES[0])
            // Les tailles sont en pixels : au-dessus de 103 %, le minimum de l'application dépasserait la première.
            .with_min_inner_size([200.0, 200.0])
            .with_position([20.0, 20.0])
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_decorations(!is_ours);
        let report = Arc::clone(report);
        eframe::run_native(
            "kyfTopo",
            options,
            Box::new(move |context| {
                theme::install(&context.egui_ctx);
                // Pas avant : winit doit d'abord régler l'échelle du programme.
                let behind = Backdrop::new(BEHIND).ok_or("pas de fond uni")?;
                // Ici, AccessKit est déjà posé.
                let bar = is_ours.then(|| TitleBar::install(context)).flatten();
                let held = Held {
                    app: App::with(Sample::Siege, String::new()),
                    bar,
                    _behind: behind,
                    probe: Probe::new(context),
                    stage: Stage::Settle {
                        series: 0,
                        since: None,
                    },
                    started: Instant::now(),
                    is_done: false,
                    shown: Vec2::ZERO,
                    report,
                };
                held.say(format!(
                    "fenêtre {}",
                    if is_ours {
                        "sans décorations"
                    } else {
                        "de Windows"
                    }
                ));
                held.check(held.bar.is_some() == is_ours, "écouteur posé");
                if let Some(bar) = &held.bar {
                    bar.set(Zones {
                        drag: vec![BAR],
                        maximize: Some(MAXIMIZE),
                        edge: 6,
                    });
                }
                Ok(Box::new(held))
            }),
        )
    }

    fn tell(report: &Report) {
        for line in &report.lines {
            println!("{line}");
        }
    }

    pub fn open() -> ExitCode {
        let report = Arc::new(Mutex::new(Report::default()));
        let (finished, waiting) = channel::<()>();
        let told = Arc::clone(&report);
        // Une fermeture bloquée ne rend jamais la main : ce fil dit où l'on en était, puis arrête tout.
        std::thread::spawn(move || {
            if waiting.recv_timeout(BLOCKED) == Err(RecvTimeoutError::Timeout) {
                tell(&told.lock().unwrap_or_else(PoisonError::into_inner));
                println!("bureau : bloqué, la fenêtre ne rend pas la main");
                std::process::exit(1);
            }
        });
        // Celle de Windows, puis la nôtre. eframe rend la main entre les deux.
        let ran = [false, true].map(|is_ours| run(is_ours, &report));
        drop(finished);
        let report = report.lock().unwrap_or_else(PoisonError::into_inner);
        tell(&report);
        for error in ran.iter().filter_map(|ran| ran.as_ref().err()) {
            println!("fenêtre impossible à ouvrir : {error}");
        }
        println!(
            "bureau : {} faute(s), {} fenêtre(s) finie(s), {} sortie(s)",
            report.faults, report.done, report.left
        );
        let is_whole = report.done == ran.len() && report.left == ran.len();
        if ran.iter().all(Result::is_ok) && is_whole && report.faults == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }
}
