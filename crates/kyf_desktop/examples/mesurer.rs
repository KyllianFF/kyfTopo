//! Mesure la fluidité du plan sans ouvrir de fenêtre : `cargo run --release -p kyf_desktop --example mesurer`.
//!
//! Le parcours est celui du bouton « Lancer l'essai », puis un déplacement à 35 %, le zoom le plus chargé : tous
//! les noms y sont. L'image est rendue dans une texture, et la mesure attend la fin du dessin. Options : `--rapide`
//! (carte graphique seule), `--logiciel` (rendu logiciel seul), `--echelle 1.5`, `--peigne` (câbles rangés en peigne).

use eframe::egui::{self, Pos2, Rect, vec2};
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use kyf_app::model::{Cabling, Document, Link, Medium, ObjectId};
use kyf_app::samples;
use kyf_app::trial::{self, Summary};
use kyf_desktop::app::App;
use kyf_desktop::theme;
use kyf_scene::{Point, View};
use std::error::Error;
use std::time::Instant;

const WIDTH: u32 = 2560;
const HEIGHT: u32 = 1440;
const FRAMES: usize = 600;
/// Le rendu logiciel est lent : moins d’images, pour que chaque série reste sous la minute.
const SOFTWARE_FRAMES: usize = 150;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

struct Target {
    name: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    view: wgpu::TextureView,
    frames: usize,
}

impl Target {
    fn new(adapter: &wgpu::Adapter) -> Result<Self, Box<dyn Error>> {
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits {
                max_texture_dimension_2d: 8192,
                ..wgpu::Limits::default()
            },
            ..wgpu::DeviceDescriptor::default()
        }))?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Ok(Self {
            name: format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type),
            device,
            queue,
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            frames: if info.device_type == wgpu::DeviceType::Cpu {
                SOFTWARE_FRAMES
            } else {
                FRAMES
            },
        })
    }
}

/// Une application prête à dessiner dans une texture.
struct Bench<'a> {
    target: &'a Target,
    context: egui::Context,
    renderer: Renderer,
    app: App,
    scale: f32,
    frame: usize,
    /// Durée de l'ouverture : tracés, scène, index et dessins à préparer. En millisecondes.
    opening: f64,
}

/// Les temps d'une image, en millisecondes.
struct Times {
    build: f64,
    tessellate: f64,
    full: f64,
}

impl<'a> Bench<'a> {
    fn new(target: &'a Target, document: Document, scale: f32) -> Self {
        let context = egui::Context::default();
        theme::install(&context);
        let start = Instant::now();
        let app = App::open(document, String::new());
        let opening = start.elapsed().as_secs_f64() * 1000.0;
        Self {
            target,
            context,
            renderer: Renderer::new(
                &target.device,
                FORMAT,
                RendererOptions {
                    dithering: false,
                    ..RendererOptions::default()
                },
            ),
            app,
            scale,
            frame: 0,
            opening,
        }
    }

    fn size(&self) -> (f64, f64) {
        let scale = f64::from(self.scale);
        (f64::from(WIDTH) / scale, f64::from(HEIGHT) / scale)
    }

    fn draw(&mut self) -> Result<Times, Box<dyn Error>> {
        let (width, height) = self.size();
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32))),
            time: Some(self.frame as f64 / 60.0),
            max_texture_side: Some(8192),
            ..egui::RawInput::default()
        };
        if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            viewport.native_pixels_per_point = Some(self.scale);
        }
        self.frame += 1;
        let start = Instant::now();
        let mut output = self.context.run_ui(input, |ui| self.app.show(ui, None));
        let built = Instant::now();
        let jobs = self
            .context
            .tessellate(std::mem::take(&mut output.shapes), output.pixels_per_point);
        let tessellated = Instant::now();

        let Target {
            device, queue, view, ..
        } = self.target;
        for (id, images) in output.textures_delta.set.drain() {
            for image in images {
                self.renderer.update_texture(device, queue, id, &image);
            }
        }
        let screen = ScreenDescriptor {
            size_in_pixels: [WIDTH, HEIGHT],
            pixels_per_point: output.pixels_per_point,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.renderer
            .update_buffers(device, queue, &mut encoder, &jobs, &screen);
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    ..wgpu::RenderPassDescriptor::default()
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, &jobs, &screen);
        }
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely())?;
        for id in output.textures_delta.free.drain() {
            self.renderer.free_texture(&id);
        }
        let ms = |from: Instant, to: Instant| (to - from).as_secs_f64() * 1000.0;
        Ok(Times {
            build: ms(start, built),
            tessellate: ms(built, tessellated),
            full: ms(start, Instant::now()),
        })
    }

    fn series(&mut self, name: &str, view: impl Fn(&App, f64) -> View) -> Result<(), Box<dyn Error>> {
        let frames = self.target.frames;
        let mut times = Vec::with_capacity(frames);
        let mut painted = 0;
        for rank in 0..frames {
            let next = view(&self.app, rank as f64 / frames as f64);
            self.app.session_mut().set_view(next);
            times.push(self.draw()?);
            painted = painted.max(self.app.painted());
        }
        let print = |label: &str, read: fn(&Times) -> f64| {
            if let Some(summary) = Summary::new(times.iter().map(read)) {
                println!(
                    "  {name:<22} {label:<12} {:>7.2} {:>7.2} {:>7.2} {:>7.2}{}",
                    summary.median,
                    summary.p95,
                    summary.p99,
                    summary.worst,
                    if summary.holds(0.0) { "" } else { "   NON TENU" }
                );
            }
        };
        print("construire", |times| times.build);
        print("processeur", |times| times.build + times.tessellate);
        print("complet", |times| times.full);
        println!("  {name:<22} {painted} éléments au plus");
        Ok(())
    }
}

/// Un grand réseau, complété jusqu'à `links` câbles.
fn dense(devices: usize, links: usize) -> Result<Document, Box<dyn Error>> {
    let base = samples::generated(devices)?;
    let mut all = base.links().to_vec();
    let count = base.devices().len();
    for rank in 0..links.saturating_sub(all.len()) {
        let from = rank * 7 % count;
        let to = (from + 5 + rank % 11) % count;
        if let (Some(a), Some(b)) = (base.devices().get(from), base.devices().get(to)) {
            let id = ObjectId::new(format!("extra-{rank}"));
            all.push(Link::new(id, a.id.clone(), b.id.clone(), Medium::MultiModeFiber));
        }
    }
    let document = Document::new("Grand réseau", base.devices().to_vec(), all)?;
    Ok(document
        .with_aggregates(base.aggregates().to_vec())?
        .with_cabling(base.cabling()))
}

fn main() -> Result<(), Box<dyn Error>> {
    let options: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| options.iter().any(|option| option == name);
    let (quick, software_only, combed) = (has("--rapide"), has("--logiciel"), has("--peigne"));
    let scale = options
        .iter()
        .position(|option| option == "--echelle")
        .and_then(|place| options.get(place + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(1.0_f32);

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    // Le moteur de la version livrée, même si d’autres sont compilés pour les essais.
    let backends = if cfg!(windows) {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::all()
    };
    let mut adapters = pollster::block_on(instance.enumerate_adapters(backends));
    // Le vrai matériel d'abord, le rendu logiciel de Windows ensuite.
    adapters.sort_by_key(|adapter| adapter.get_info().device_type == wgpu::DeviceType::Cpu);
    for adapter in &adapters {
        println!("Trouvé : {:?}", adapter.get_info().name);
    }
    if cfg!(debug_assertions) {
        println!("ATTENTION : version de mise au point, les durées ne valent rien.");
    }
    println!("{WIDTH} x {HEIGHT} pixels, échelle {scale}. Médiane, 95 %, 99 %, pire, en ms.");

    for adapter in &adapters {
        let software = adapter.get_info().device_type == wgpu::DeviceType::Cpu;
        if (software && quick) || (!software && software_only) {
            continue;
        }
        let target = Target::new(adapter)?;
        println!("\n{}", target.name);
        for document in [
            samples::generated(50)?,
            samples::generated(500)?,
            samples::generated(2000)?,
            dense(3000, 5000)?,
        ] {
            let cabling = Cabling {
                combed,
                ..document.cabling()
            };
            let document = document.with_cabling(cabling);
            println!(
                " {} équipements, {} câbles",
                document.devices().len(),
                document.links().len()
            );
            let mut bench = Bench::new(&target, document, scale);
            let (width, height) = bench.size();
            println!("  ouverture              {:>7.2}", bench.opening);
            println!("  première image         {:>7.2}", bench.draw()?.full);
            bench.series("parcours 10 à 400 %", |app, progress| {
                trial::view_at(app.session(), progress, width, height)
            })?;
            bench.series("déplacement à 35 %", |app, progress| {
                let zoom = 0.35;
                let middle = trial::view_at(app.session(), progress, 0.0, 0.0).origin;
                View {
                    zoom,
                    origin: Point::new(middle.x - width / 2.0 / zoom, middle.y - height / 2.0 / zoom),
                }
            })?;
        }
    }
    Ok(())
}
