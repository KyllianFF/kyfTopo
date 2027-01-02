//! Les deux programmes livrés, lus sans les lancer, puis entourés de bibliothèques témoins (`docs/adr/0022-bibliotheques-de-windows.md`).
//!
//! `les_vrais_programmes` les lance, et l'installateur ouvre sa fenêtre : chez GitHub seulement, jamais sur un poste.
#![cfg(windows)]
#![allow(clippy::unwrap_used, reason = "un essai : ses fonctions d'aide aussi")]

use coupures::Cuts;
use kyf_windows::watch::{Watched, watch};
use pe::Program;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use suite::Suite;

#[path = "vrai_installateur/coupures.rs"]
mod coupures;
#[path = "../../kyf_desktop/tests/programme/pe.rs"]
mod pe;
#[path = "vrai_installateur/suite.rs"]
mod suite;

/// Le cœur de Windows, déjà là dans tout programme. La même liste que pour kyfTopo.
const CORE: [&str; 4] = [
    "ntdll.dll",
    "kernel32.dll",
    "kernelbase.dll",
    "api-ms-win-core-synch-l1-2-0.dll",
];
/// Celles que Windows n'a pas, ou pas toujours.
const ABSENT: [&str; 4] = [
    "dxcompiler.dll",
    "dxil.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
];

/// Ceux à contrôler. La CI donne ceux qu'elle livre : ils n'ont pas les mêmes options de leurs paquets que ceux des essais.
fn programs() -> [(&'static str, PathBuf); 2] {
    let given = |name: &str, built: &str| std::env::var_os(name).map_or_else(|| built.into(), PathBuf::from);
    [
        (
            "Installer kyfTopo",
            given("KYFTOPO_INSTALLATEUR", env!("CARGO_BIN_EXE_installateur")),
        ),
        (
            "Désinstaller kyfTopo",
            given("KYFTOPO_DESINSTALLER", env!("CARGO_BIN_EXE_desinstaller")),
        ),
    ]
}

fn system() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32")
}

/// Le vrai essai ne tourne que chez GitHub : ce qui le mène se contrôle ici.
#[test]
fn une_partie_en_echec_n_arrete_pas_les_autres_et_se_redit_a_la_fin() {
    let (tidied, played) = (Cell::new(0), Cell::new(0));
    let tidy = || tidied.set(tidied.get() + 1);
    let suite = Suite::new(&tidy);
    suite.part("une", || played.set(played.get() + 1));
    suite.part("deux", || assert_eq!(1, 2, "pas égaux"));
    suite.skip("trois", "rien n'est installé");
    suite.part("quatre", || played.set(played.get() + 1));
    assert_eq!((played.get(), tidied.get()), (2, 1));
    let end = catch_unwind(AssertUnwindSafe(|| suite.end())).unwrap_err();
    let said = end.downcast_ref::<String>().unwrap();
    for text in ["2 en échec", "deux : ", "pas égaux", "trois : pas essayé"] {
        assert!(said.contains(text), "{said}");
    }
    assert!(!said.contains("quatre"), "{said}");

    let broken = || panic!("plus de place");
    let suite = Suite::new(&broken);
    suite.part("cinq", || panic!("non"));
    let end = catch_unwind(AssertUnwindSafe(|| suite.end())).unwrap_err();
    assert!(end.downcast_ref::<String>().unwrap().contains("plus de place"));
    Suite::new(&tidy).end();
}

/// Chez GitHub, la première installation a pris 6,9 s, et les suivantes une seule : deux arrêts sur seize tombaient avant la fin.
#[test]
fn les_arrets_se_repartissent_sur_la_duree_vraie() {
    let play = |first: u64, lasts: &dyn Fn(u32) -> u64| {
        let mut cuts = Cuts::new(Duration::from_millis(first), 16);
        let mut last = Duration::ZERO;
        while let Some(moment) = cuts.next_moment() {
            let whole = Duration::from_millis(lasts(cuts.tries()));
            let ended = (whole <= moment).then_some(whole);
            if ended.is_none() {
                last = last.max(moment);
            }
            cuts.note(moment, ended);
        }
        assert!(cuts.tries() <= 24);
        assert!(cuts.shortest() <= Duration::from_millis(first));
        (cuts.moments(), last.as_millis())
    };
    // Une machine lente au début, très lente, régulière, irrégulière, ou de plus en plus rapide.
    for (first, lasts) in [
        (6947, &(|_| 1000u64) as &dyn Fn(u32) -> u64),
        (60_000, &|_| 1000),
        (1000, &|_| 1000),
        (6947, &|rank| 900 + u64::from(rank * 7 % 5) * 150),
        (6947, &|rank| 3000 - u64::from(rank) * 100),
    ] {
        let (moments, last) = play(first, lasts);
        assert!(moments > 12, "{first} : {moments}");
        // Jusque près de la fin, et pas seulement au début.
        assert!(last > 500, "{first} : {last}");
    }
    // Plus lente ensuite : toutes arrêtées.
    assert_eq!(play(1000, &|_| 7000).0, 16);
    // Rien ne dure : l'essai finit quand même, et le dit.
    assert_eq!(play(1000, &|_| 0).0, 0);
}

#[test]
fn ils_ne_cherchent_leurs_bibliotheques_que_dans_system32() {
    for (name, path) in programs() {
        let program = Program::read(&path);
        assert_eq!(program.search(), 0x800, "{name}");
        let (first, late) = (program.first_imports(), program.late_imports());
        println!("{name}, au lancement : {first:?}\nau premier appel : {late:?}");
        // Une nouvelle venue se met dans `crates/kyf_windows/link.rs`.
        let early = |name: &&String| !CORE.contains(&name.as_str());
        assert_eq!(first.iter().find(early), None, "{name} : chargée avant `main`");
        for import in first.iter().chain(&late) {
            let is_engine = ["vcruntime", "msvcp", "ucrtbase", "api-ms-win-crt"];
            assert!(
                !is_engine.iter().any(|start| import.starts_with(start)),
                "{name} : {import}"
            );
            assert!(
                import.starts_with("api-ms-win-") || system().join(import).exists(),
                "{name} : {import} n'est pas donnée avec Windows"
            );
        }
    }
}

#[test]
fn ils_ont_leur_icone_leur_version_et_un_manifeste_sans_droit_de_plus() {
    let wide = |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    for (description, path) in programs() {
        let program = Program::read(&path);
        let resources = program.resources();
        let find = |kind: usize| {
            let mut all = resources.iter().filter(move |(own, ..)| *own == kind);
            let (.., content) = all.next().unwrap();
            assert!(all.next().is_none(), "une seule de type {kind}");
            *content
        };
        assert_eq!(usize::from(find(14)[4]), 9, "les neuf tailles de l'icône");
        let version = find(16);
        for text in [description, env!("CARGO_PKG_VERSION"), "kyfTopo"] {
            let text = wide(text);
            assert!(
                version.windows(text.len()).any(|part| part == text),
                "{description}"
            );
        }
        let manifest = std::str::from_utf8(find(24)).unwrap();
        assert!(manifest.contains(r#"level="asInvoker""#) && manifest.contains("PerMonitorV2"));
        // Sans ce mot, Windows devine : un nom comme « installateur » lui ferait demander les droits d'administrateur.
        assert_eq!(
            manifest.matches("requestedExecutionLevel").count(),
            1,
            "{manifest}"
        );
    }
}

fn names(watched: &Watched) -> BTreeSet<String> {
    let name = |path: &PathBuf| path.file_name().map(|name| name.to_string_lossy().to_lowercase());
    watched.libraries.iter().filter_map(name).collect()
}

/// Lancés pour de vrai, seuls puis entourés d'un témoin pour chaque bibliothèque qu'ils chargent. L'installateur regarde ce qui est déjà
/// là, et ne change rien. Le désinstallateur reçoit un mot inconnu : il s'arrête avant de se copier.
#[test]
#[ignore = "ouvre la fenêtre de l'installateur : seulement dans la CI"]
fn les_vrais_programmes() {
    assert_eq!(
        std::env::var("KYFTOPO_BUREAU").as_deref(),
        Ok("1"),
        "refusé : il prend l'écran. Seule la CI pose KYFTOPO_BUREAU=1."
    );
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("programmes-{}", std::process::id()));
    let windows = system().parent().unwrap().to_string_lossy().to_lowercase() + "\\";
    for ((name, path), word) in programs().into_iter().zip([None, Some("--inconnu")]) {
        let places =
            ["programme", "courant", "path"].map(|place| root.join(word.map_or("i", |_| "d")).join(place));
        for place in &places {
            std::fs::create_dir_all(place).unwrap();
        }
        let own = places[0].join("programme.exe");
        std::fs::copy(path, &own).unwrap();
        let play = || {
            let mut command = Command::new(&own);
            command.args(word).current_dir(&places[1]).env("PATH", &places[2]);
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let watched = watch(&mut command, Duration::from_secs(10)).unwrap();
            assert_eq!(watched.code, word.map(|_| 2), "{name}");
            assert_eq!(watched.icon, word.is_none(), "{name} : sa fenêtre, et son icône");
            let is_stranger = |path: &&PathBuf| !path.to_string_lossy().to_lowercase().starts_with(&windows);
            assert_eq!(
                watched.libraries.iter().find(is_stranger),
                None,
                "{name} : hors de Windows"
            );
            names(&watched)
        };
        let alone = play();
        println!("{name} : {alone:?}");
        for library in alone.iter().map(String::as_str).chain(ABSENT) {
            let real = system().join(library);
            let real = if real.exists() {
                real
            } else {
                system().join("version.dll")
            };
            for place in &places {
                std::fs::copy(&real, place.join(library)).unwrap();
            }
        }
        let surrounded = play();
        assert!(!surrounded.contains("dxcompiler.dll"), "{name}");
        assert_eq!(
            surrounded.contains("d3d12.dll"),
            word.is_none(),
            "{name} : il a bien dessiné"
        );
    }
    let _ = std::fs::remove_dir_all(root);
}
