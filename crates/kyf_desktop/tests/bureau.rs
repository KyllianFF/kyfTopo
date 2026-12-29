//! Ouvre la vraie fenêtre, l'agrandit par à-coups, et lit à l'écran la partie découverte pendant que l'image
//! suivante est retenue.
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
    use kyf_windows::screen::pixel;
    use std::process::ExitCode;
    use std::sync::{Arc, Mutex, PoisonError};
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
    /// Le temps que Windows montre la fenêtre agrandie, l'image étant retenue.
    const HELD: Duration = Duration::from_millis(300);
    /// Au-delà, quelque chose n'arrive pas.
    const LIMIT: Duration = Duration::from_secs(60);
    /// Changements de taille chronométrés pour chaque rythme.
    const TIMED: usize = 40;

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
        done: bool,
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
        /// Les changements de taille chronométrés. `waiting` : le rythme normal est imposé.
        Time {
            waiting: bool,
            at: Instant,
            spent: Vec<f64>,
        },
        Close,
    }

    impl Stage {
        fn time(waiting: bool) -> Self {
            Self::Time {
                waiting,
                at: Instant::now(),
                spent: Vec::with_capacity(TIMED),
            }
        }
    }

    struct Held {
        app: App,
        stage: Stage,
        started: Instant,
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
            let stage = std::mem::replace(&mut self.stage, Stage::Close);
            self.stage = match stage {
                Stage::Settle { series, since } => {
                    let Some((theme, witness)) = SERIES.get(series).copied() else {
                        resize(SIZES[0]);
                        self.stage = Stage::time(true);
                        self.shown = size;
                        return;
                    };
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
                        Some(at) if at.elapsed() < Duration::from_millis(800) => {
                            Stage::Settle { series, since }
                        }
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
                    self.look(frame, series, size);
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
                Stage::Time {
                    waiting,
                    at,
                    mut spent,
                } => {
                    if waiting {
                        frame.set_wgpu_surface_config(eframe::SurfaceConfig::LOW_LATENCY);
                    }
                    if grown {
                        spent.push(at.elapsed().as_secs_f64() * 1e3);
                        resize(SIZES[spent.len() % 2]);
                    }
                    if spent.len() < TIMED {
                        // Sans nouvelle taille, le temps court toujours.
                        let at = if grown { Instant::now() } else { at };
                        Stage::Time { waiting, at, spent }
                    } else {
                        spent.sort_by(f64::total_cmp);
                        let name = if waiting { "avec attente" } else { "sans attente" };
                        self.say(format!(
                            "d'une taille à la suivante, {name} : {:.1} ms (médiane)",
                            spent[TIMED / 2]
                        ));
                        if waiting { Stage::time(false) } else { Stage::Close }
                    }
                }
                same => same,
            };
            self.shown = size;
        }

        /// Lit la partie découverte. L'image en cours n'est pas encore partie : l'écran montre l'ancienne, plus petite.
        fn look(&self, frame: &eframe::Frame, series: usize, size: Vec2) {
            std::thread::sleep(HELD);
            let (theme, witness) = SERIES[series];
            let ground = theme::background(theme);
            let wanted = witness.unwrap_or([ground.r(), ground.g(), ground.b()]);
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
                self.report.lock().unwrap_or_else(PoisonError::into_inner).done = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
    }

    pub fn open() -> ExitCode {
        let report = Arc::new(Mutex::new(Report::default()));
        let mut options = kyf_desktop::options();
        options.viewport = options
            .viewport
            .with_inner_size(SIZES[0])
            .with_position([20.0, 20.0])
            .with_window_level(WindowLevel::AlwaysOnTop);
        let kept = Arc::clone(&report);
        let ran = eframe::run_native(
            "kyfTopo",
            options,
            Box::new(move |context| {
                theme::install(&context.egui_ctx);
                Ok(Box::new(Held {
                    app: App::with(Sample::Siege, String::new()),
                    stage: Stage::Settle {
                        series: 0,
                        since: None,
                    },
                    started: Instant::now(),
                    shown: Vec2::ZERO,
                    report: kept,
                }))
            }),
        );
        let report = report.lock().unwrap_or_else(PoisonError::into_inner);
        for line in &report.lines {
            println!("{line}");
        }
        if let Err(error) = &ran {
            println!("fenêtre impossible à ouvrir : {error}");
        }
        println!("bureau : {} faute(s)", report.faults);
        if ran.is_ok() && report.done && report.faults == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }
}
