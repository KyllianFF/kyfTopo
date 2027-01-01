//! Un vrai processus, le nôtre, tué pendant qu'il écrit (critères 10 et 17).

use crate::vrai_disque::{Folder, under};
use crate::write_draft;
use kyf_storage::{Disk, OpenFile, Recovery, SystemDisk, Work, leftovers};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const DISK: SystemDisk = SystemDisk;
/// Le dossier où le processus écrit. Sans elle, l'essai `ecrivain` ne fait rien.
const PLACE: &str = "KYFTOPO_ESSAI_ECRIVAIN";
/// Un peu plus d'un tampon de disque : une écriture coupée se verrait.
const LENGTH: usize = 200_000;

/// Un contenu reconnaissable : son numéro, répété partout. Coupé ou mélangé, il ne se relit pas.
fn content(number: u64) -> Vec<u8> {
    let words = LENGTH / 8;
    (0..words as u64)
        .flat_map(|at| (number ^ (at << 40)).to_le_bytes())
        .collect()
}

fn number(bytes: &[u8]) -> u64 {
    let number = u64::from_le_bytes(bytes[..8].try_into().unwrap());
    assert!(bytes == content(number), "fichier abîmé : {} octets", bytes.len());
    number
}

/// Écrit sans fin, et dit ce qui est enregistré. Lancé par l'essai suivant, dans son propre processus.
#[test]
fn ecrivain() {
    let Some(place) = std::env::var_os(PLACE) else {
        return;
    };
    let place = Path::new(&place);
    assert!(place.is_absolute() && place.is_dir());
    let versions = kyf_storage::Versions::new(under(place, "versions"));
    let mut recovery = Recovery::open(&DISK, &under(place, "reprise")).unwrap();
    let work = Work::start();
    let mut draft = recovery.draft(work);
    let (mut file, bytes) = OpenFile::open(&DISK, &under(place, "bureau.kyftopo"), work).unwrap();
    let mut out = std::io::stdout();
    for turn in number(&bytes) + 1.. {
        let bytes = content(turn);
        write_draft(&mut draft, &DISK, &bytes, turn).unwrap();
        writeln!(out, "copie {turn}").unwrap();
        // Une fois sur deux, la copie de reprise reste seule un moment.
        if turn % 2 == 0 {
            let saved = file.save(&DISK, &versions, &bytes, turn).unwrap();
            writeln!(out, "fichier {turn}").unwrap();
            assert!(draft.retire(&DISK, &saved));
        }
    }
}

fn start(place: &Path) -> Child {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "arret_force::ecrivain", "--nocapture"])
        .env(PLACE, place)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    command.spawn().unwrap()
}

/// Lance l'écrivain et le tue, autant de fois, puis encore, vingt fois plus au besoin, jusqu'à en couper un. Rend le nombre d'arrêts qui ont laissé un temporaire, donc tombés en pleine écriture.
fn kill(times: u64) -> usize {
    let folder = Folder::new();
    let path = folder.at("bureau.kyftopo");
    std::fs::write(&path, content(0)).unwrap();
    let mut torn = 0;
    for turn in 0..times * 20 {
        if turn >= times && torn > 0 {
            break;
        }
        let mut child = start(folder.root());
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut said = Vec::new();
        // Il écrit : on compte à partir de là.
        while !said.iter().any(|line: &String| line.starts_with("copie")) {
            let mut line = String::new();
            assert_ne!(
                out.read_line(&mut line).unwrap(),
                0,
                "l'écrivain s'est arrêté seul"
            );
            said.push(line);
        }
        // Une suite fixe d'attentes, de 0 à 40 ms.
        std::thread::sleep(Duration::from_micros(turn * 7_919 % 40_000));
        child.kill().unwrap();
        child.wait().unwrap();
        // La dernière ligne peut être coupée : elle ne compte que finie.
        said.extend(
            out.split(b'\n')
                .map_while(|line| line.ok())
                .map(|line| String::from_utf8_lossy(&line).into_owned()),
        );
        let last = |what: &str| {
            let numbers = said
                .iter()
                .filter_map(|line| line.trim_end().rsplit_once(what)?.1.trim().parse::<u64>().ok());
            numbers.max().unwrap_or(0)
        };

        let file = number(&std::fs::read(&path).unwrap());
        assert!(
            file >= last("fichier"),
            "« enregistré {} », et le fichier est à {file}",
            last("fichier")
        );
        let found = leftovers(&DISK, &folder.at("reprise")).unwrap();
        assert_eq!(found.unreadable, 0);
        assert!(found.found.len() <= 1, "le verrou d'un mort est rendu");
        let copy = found
            .found
            .first()
            .map_or(0, |copy| number(&copy.read(&DISK).unwrap()));
        assert!(
            file.max(copy) >= last("copie"),
            "copie {} perdue : fichier {file}, reprise {copy}",
            last("copie")
        );

        // Le compte des temporaires, puis tout est remis en ordre pour le tour suivant.
        let temporary = |entry: &kyf_storage::Entry| entry.name.ends_with(".tmp");
        let here = DISK.list(folder.root()).unwrap();
        let mut left: Vec<_> = here
            .iter()
            .filter(|entry| temporary(entry))
            .map(|entry| folder.at(&entry.name))
            .collect();
        for window in DISK.list(&folder.at("reprise")).unwrap() {
            let window = under(&folder.at("reprise"), &window.name);
            left.extend(
                DISK.list(&window)
                    .unwrap()
                    .iter()
                    .filter(|entry| temporary(entry))
                    .map(|entry| under(&window, &entry.name)),
            );
        }
        torn += usize::from(!left.is_empty());
        drop(found);
        left.iter().for_each(|path| std::fs::remove_file(path).unwrap());
        let _ = std::fs::remove_dir_all(folder.at("reprise"));
    }
    torn
}

#[test]
fn tue_cinquante_fois() {
    let torn = kill(50);
    assert!(torn > 0, "aucun arrêt n'est tombé pendant une écriture");
}

/// À la demande : `cargo test -p kyf_storage --release -- --ignored tue_mille_fois`.
#[test]
#[ignore = "long : à la demande, ou une fois par semaine"]
fn tue_mille_fois() {
    let torn = kill(1_000);
    println!("{torn} arrêts pendant une écriture");
    assert!(torn > 20, "{torn} arrêts seulement pendant une écriture");
}
