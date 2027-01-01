//! Le programme livré : ce qu'il contient, et d'où viennent ses bibliothèques (`docs/adr/0022-bibliotheques-de-windows.md`).
//!
//! Les bibliothèques témoins sont de vraies copies de celles de Windows, posées à côté du programme, dans le dossier courant et dans le PATH.
//! On suit alors tout ce qui se charge. Ici, c'est une copie de cet essai qui joue le programme, sans fenêtre. kyfTopo lui-même ne se lance
//! que dans `le_vrai_programme`, sur la machine Windows de la CI (`.github/workflows/verification.yml`), jamais sur un poste.
#![cfg(windows)]
#![allow(clippy::unwrap_used, reason = "un essai : ses fonctions d'aide aussi")]

use eframe::egui_wgpu::WgpuSetup;
use eframe::wgpu;
use kyf_windows::watch::{Watched, watch};
use pe::Program;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[path = "programme/pe.rs"]
mod pe;

/// Ce que doit faire la copie de cet essai.
const ROLE: &str = "KYFTOPO_ESSAI_ROLE";
/// Comme kyfTopo avant cette protection : wgpu choisit son compilateur, et Windows cherche partout.
const BEFORE: &str = "avant";
/// Comme `main` et `options`.
const AFTER: &str = "apres";
/// Rien : seul compte ce que Windows charge avant le programme.
const NOTHING: &str = "rien";

/// Celles que Windows n'a pas, ou pas toujours : un programme qui les cherche les prend où il peut.
const ABSENT: [&str; 4] = [
    "dxcompiler.dll",
    "dxil.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
];

/// Le programme à contrôler. La CI donne celui qu'elle livre : celui que les essais compilent n'a pas les mêmes options de ses paquets.
fn kyftopo() -> PathBuf {
    std::env::var_os("KYFTOPO_LIVRE").map_or_else(|| env!("CARGO_BIN_EXE_kyftopo").into(), PathBuf::from)
}

fn windows() -> PathBuf {
    std::env::var_os("SystemRoot").unwrap().into()
}

/// Trois dossiers à cet essai : celui du programme, le dossier courant et le PATH.
struct Places {
    root: PathBuf,
}

impl Places {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        for place in ["programme", "courant", "path"] {
            std::fs::create_dir_all(root.join(place)).unwrap();
        }
        // Le même chemin que celui que donnera Windows, sans sa marque.
        let root = root.canonicalize().unwrap();
        let root = root.to_str().unwrap().trim_start_matches(r"\\?\").into();
        Self { root }
    }

    /// Pose ces bibliothèques partout. Celle que Windows n'a pas est une copie d'une autre : elle se charge tout autant.
    fn plant(&self, names: impl IntoIterator<Item = String>) {
        let system = windows().join("System32");
        for name in names {
            let real = system.join(&name);
            let real = if real.exists() {
                real
            } else {
                system.join("version.dll")
            };
            for place in ["programme", "courant", "path"] {
                std::fs::copy(&real, self.root.join(place).join(&name)).unwrap();
            }
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(self.root.join("programme").join("programme.exe"));
        command
            .current_dir(self.root.join("courant"))
            .env("PATH", self.root.join("path"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// La copie de cet essai, dans ce rôle.
    fn play(&self, role: &str) -> Watched {
        let mut command = self.command();
        command
            .args(["--exact", "joue_le_programme", "--ignored"])
            .env(ROLE, role);
        let watched = watch(&mut command, Duration::from_secs(60)).unwrap();
        assert_eq!(
            watched.code,
            Some(0),
            "{role} : il échoue, ou dure plus d'une minute"
        );
        watched
    }

    /// Les témoins chargés, depuis le dossier de l'essai.
    fn planted(&self, watched: &Watched) -> BTreeSet<String> {
        let ours = watched
            .libraries
            .iter()
            .filter_map(|path| path.strip_prefix(&self.root).ok());
        ours.map(|path| path.to_string_lossy().to_lowercase()).collect()
    }
}

impl Drop for Places {
    fn drop(&mut self) {
        // Un dossier qui reste dans `target` ne change rien à l'essai.
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

/// Ce qui ne vient pas du dossier de Windows.
fn strangers(watched: &Watched) -> Vec<&PathBuf> {
    let windows = windows().to_string_lossy().to_lowercase() + "\\";
    let is_ours = |path: &&PathBuf| !path.to_string_lossy().to_lowercase().starts_with(&windows);
    watched.libraries.iter().filter(is_ours).collect()
}

#[test]
fn kyftopo_ne_cherche_ses_bibliotheques_que_dans_system32() {
    let program = Program::read(&kyftopo());
    assert_eq!(program.search(), 0x800);
    let imports = program.imports();
    println!("{imports:#?}");
    assert!(imports.iter().any(|name| name == "kernel32.dll"), "{imports:?}");
    // Le moteur C est dedans : un Windows neuf n'a pas le premier, et le second n'y sert plus.
    let engine = |name: &&String| {
        ["vcruntime", "msvcp", "ucrtbase", "api-ms-win-crt"]
            .iter()
            .any(|start| name.starts_with(start))
    };
    assert_eq!(imports.iter().find(engine), None);
    // Chacune est donnée avec Windows : une autre empêcherait kyfTopo de s'ouvrir ailleurs.
    let system = windows().join("System32");
    let given = |name: &&String| !name.starts_with("api-ms-win-") && !system.join(name).exists();
    assert_eq!(imports.iter().find(given), None);
}

#[test]
fn kyftopo_a_son_icone_sa_version_et_son_manifeste() {
    let program = Program::read(&kyftopo());
    let resources = program.resources();
    let find = |kind: usize| {
        let mut all = resources.iter().filter(move |(own, ..)| *own == kind);
        let (_, number, content) = all.next().unwrap();
        assert!(all.next().is_none(), "une seule de type {kind}");
        assert_eq!(*number, 1);
        *content
    };
    // La liste des images, puis les images elles-mêmes, à la taille que dit la liste.
    let group = find(14);
    let count = usize::from(group[4]);
    assert_eq!(count, 9);
    assert_eq!(resources.iter().filter(|(kind, ..)| *kind == 3).count(), count);
    for entry in group[6..].as_chunks::<14>().0 {
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let number = usize::from(u16::from_le_bytes(entry[12..].try_into().unwrap()));
        let image = resources
            .iter()
            .find(|(kind, own, _)| *kind == 3 && *own == number);
        assert_eq!(image.unwrap().2.len(), size);
    }
    let wide = |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let version = find(16);
    for text in ["ProductVersion", env!("CARGO_PKG_VERSION"), "kyfTopo"] {
        let text = wide(text);
        assert!(version.windows(text.len()).any(|part| part == text));
    }
    let manifest = std::str::from_utf8(find(24)).unwrap();
    assert!(manifest.contains(r#"level="asInvoker""#));
    assert!(manifest.contains("PerMonitorV2"));
}

/// Le risque est réel, et la protection le ferme. Le même programme, les mêmes témoins : avant, wgpu charge le `dxcompiler.dll` du dossier
/// courant ; après, plus rien ne vient d'un de ces dossiers.
#[test]
fn un_temoin_se_charge_avant_et_plus_apres() {
    let places = Places::new("temoins");
    let own = places.root.join("programme").join("programme.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &own).unwrap();
    let planted = ABSENT.iter().copied().chain([
        "d3d12.dll",
        "d3d12core.dll",
        "d3dcompiler_47.dll",
        "dcomp.dll",
        "dwmapi.dll",
        "dxgi.dll",
        "uxtheme.dll",
    ]);
    places.plant(planted.map(str::to_owned));
    let before = places.planted(&places.play(BEFORE));
    println!("avant : {before:#?}");
    assert!(before.contains(r"programme\dxcompiler.dll"), "{before:?}");

    // Ce que l'auteur d'un schéma reçu peut faire : rien à côté du programme, tout à côté du fichier.
    for place in ["programme", "courant"] {
        std::fs::remove_file(places.root.join(place).join("dxcompiler.dll")).unwrap();
        let before = places.planted(&places.play(BEFORE));
        let next = if place == "programme" { "courant" } else { "path" };
        assert!(before.contains(&format!(r"{next}\dxcompiler.dll")), "{before:?}");
    }

    places.plant(["dxcompiler.dll".to_owned()]);
    let after = places.play(AFTER);
    let names: BTreeSet<_> = after.libraries.iter().map(|path| name(path)).collect();
    assert!(names.contains("d3d12.dll"), "Direct3D a bien démarré : {names:?}");
    assert!(names.contains("d3dcompiler_47.dll"), "{names:?}");
    // Le programme d'essai n'a pas la protection de ses imports : voir l'essai suivant. Seuls ceux-là peuvent venir d'à côté de lui.
    let imports = Program::read(&own).imports();
    let late: Vec<_> = places
        .planted(&after)
        .into_iter()
        .filter(|path| !imports.contains(&name(Path::new(path))))
        .collect();
    assert_eq!(late, Vec::<String>::new());
}

/// Ce que Windows charge avant la première ligne du programme ne dépend que de `/DEPENDENTLOADFLAG`. Le même programme, avec et sans.
#[test]
fn les_imports_ne_se_prennent_pas_a_cote_du_programme() {
    let places = Places::new("imports");
    let source = std::env::current_exe().unwrap();
    let own = places.root.join("programme").join("programme.exe");
    let imports = Program::read(&source).imports();
    places.plant(
        imports
            .into_iter()
            .filter(|name| !name.starts_with("api-ms-win-")),
    );
    for (search, is_taken) in [(0, true), (0x800, false)] {
        std::fs::write(&own, Program::read(&source).with_search(search)).unwrap();
        let planted = places.planted(&places.play(NOTHING));
        println!("{search:#x} : {planted:#?}");
        assert_eq!(!planted.is_empty(), is_taken, "{search:#x} : {planted:?}");
    }
}

/// Le rôle du programme, dans une copie de cet essai. Lancé autrement, il ne fait rien.
#[test]
#[ignore = "lancé par les autres essais"]
fn joue_le_programme() {
    let descriptor = match std::env::var(ROLE).as_deref() {
        Ok(BEFORE) => wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        },
        Ok(AFTER) => {
            assert!(kyf_windows::only_system_libraries());
            let WgpuSetup::CreateNew(setup) = kyf_desktop::options().wgpu_options.wgpu_setup else {
                panic!("la fenêtre crée son propre moteur de dessin");
            };
            setup.instance_descriptor
        }
        _ => return,
    };
    drop(wgpu::Instance::new(descriptor));
}

/// kyfTopo, sa fenêtre ouverte, entouré d'un témoin pour chaque bibliothèque qu'il charge.
#[test]
#[ignore = "ouvre la fenêtre de kyfTopo : seulement dans la CI"]
fn le_vrai_programme() {
    assert_eq!(
        std::env::var("KYFTOPO_BUREAU").as_deref(),
        Ok("1"),
        "refusé : il prend l'écran. Seule la CI pose KYFTOPO_BUREAU=1."
    );
    let quiet = Duration::from_secs(10);
    let places = Places::new("kyftopo");
    std::fs::copy(kyftopo(), places.root.join("programme").join("programme.exe")).unwrap();
    let alone = watch(&mut places.command(), quiet).unwrap();
    let names: BTreeSet<_> = alone.libraries.iter().map(|path| name(path)).collect();
    println!("{} bibliothèques : {names:?}", names.len());
    places.plant(names.into_iter().chain(ABSENT.map(str::to_owned)));
    let surrounded = watch(&mut places.command(), quiet).unwrap();
    for (watched, when) in [(&alone, "seul"), (&surrounded, "entouré")] {
        assert_eq!(watched.code, None, "{when} : kyfTopo s'est fermé tout seul");
        assert!(watched.icon, "{when} : pas de fenêtre, ou pas l'icône de kyfTopo");
        let names: BTreeSet<_> = watched.libraries.iter().map(|path| name(path)).collect();
        // Il a bien dessiné.
        for needed in ["d3d12.dll", "d3dcompiler_47.dll", "dcomp.dll"] {
            assert!(names.contains(needed), "{when} : {needed} absente de {names:?}");
        }
        assert!(!names.contains("dxcompiler.dll"), "{when}");
        assert_eq!(
            strangers(watched),
            Vec::<&PathBuf>::new(),
            "{when} : hors de Windows"
        );
    }
}
