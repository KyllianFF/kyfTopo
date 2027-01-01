//! L'installateur livré, sur un vrai Windows : installer, réparer, mettre à jour, interrompre, retirer. Le registre et les dossiers sont
//! comparés à chaque fois.
//!
//! Il installe pour de vrai : il ne fait rien ailleurs que sur une machine jetable de GitHub, et seulement si `KYFTOPO_INSTALLE` vaut 1.
//! `KYFTOPO_INSTALLATEUR` : celui que `cargo xtask paquet` vient de faire.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "un essai, et ce qui l'aide : s'arrêter est sa façon d'échouer"
)]

fn main() {
    #[cfg(windows)]
    poste::main();
}

#[cfg(windows)]
#[path = "../../kyf_install/tests/vrai_poste/releve.rs"]
mod releve;

#[cfg(windows)]
mod poste {
    use super::releve::{assert_same, comes, photo, places, reg, start};
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    /// L'essai relancé sans les droits d'administrateur. Suit le fichier qui le permet.
    const LOWERED: &str = "sans-droits";
    const ALLOWED: [(&str, &str); 2] = [("GITHUB_ACTIONS", "true"), ("KYFTOPO_INSTALLE", "1")];
    const PARCEL: &str = "KYFTOPO_INSTALLATEUR";
    /// La tâche de Windows qui le relance. Elle part avec l'essai.
    const TASK: &str = "kyfTopo-essai";

    pub fn main() {
        let words: Vec<String> = std::env::args().skip(1).collect();
        if let [word, note] = &words[..]
            && word == LOWERED
        {
            return lowered(Path::new(note));
        }
        let is = |(name, value): (&str, &str)| std::env::var(name).is_ok_and(|found| found == value);
        if !ALLOWED.into_iter().all(is) {
            eprintln!(
                "vrai_installateur : refusé. Il installe pour de vrai : machine jetable de GitHub, avec KYFTOPO_INSTALLE=1."
            );
            std::process::exit(1);
        }
        let installer = PathBuf::from(std::env::var_os(PARCEL).unwrap());
        if kyf_windows::session().unwrap().is_some() {
            return whole(&installer);
        }
        println!("lancé en administrateur : refuser, puis recommencer sans ces droits");
        let before = photo();
        assert_eq!(run(&installer, &["--silencieux"]), 14);
        assert_same(&photo(), &before);
        lower(&installer);
    }

    /// Windows relance cet essai avec les droits ordinaires du même compte. Une tâche n'a pas nos variables : elles vont dans un fichier.
    fn lower(installer: &Path) {
        let note = std::env::temp_dir().join("kyftopo-permis.txt");
        let said = note.with_extension("dit");
        let _ = std::fs::remove_file(&said);
        let allowed = ALLOWED.map(|(name, value)| format!("{name}={value}\n")).concat();
        std::fs::write(&note, format!("{allowed}{}", installer.display())).unwrap();
        let own = std::env::current_exe().unwrap();
        let action = format!("\"{}\" {LOWERED} \"{}\"", own.display(), note.display());
        let tasks = places().windows.join(r"System32\schtasks.exe");
        let create = [
            "/create", "/tn", TASK, "/tr", &action, "/sc", "once", "/st", "00:00", "/rl", "LIMITED", "/it",
            "/f",
        ];
        assert_eq!(run(&tasks, &create), 0, "la tâche ne se crée pas");
        assert_eq!(run(&tasks, &["/run", "/tn", TASK]), 0, "la tâche ne part pas");
        let start = Instant::now();
        let end = loop {
            let text = std::fs::read_to_string(&said).unwrap_or_default();
            if let Some(end) = text.lines().last().filter(|line| line.starts_with("fini : ")) {
                println!("{text}");
                break end.to_owned();
            }
            assert!(
                start.elapsed() < Duration::from_secs(480),
                "sans réponse :\n{text}"
            );
            std::thread::sleep(Duration::from_millis(500));
        };
        run(&tasks, &["/delete", "/tn", TASK, "/f"]);
        let _ = std::fs::remove_file(note);
        assert_eq!(end, "fini : bon");
    }

    /// Ce que lance la tâche. Sans le fichier écrit par [`lower`], il ne fait rien.
    fn lowered(note: &Path) {
        let text = std::fs::read_to_string(note).unwrap_or_default();
        let allowed = ALLOWED.map(|(name, value)| format!("{name}={value}\n")).concat();
        let Some(installer) = text.strip_prefix(&allowed) else {
            std::process::exit(1);
        };
        let (installer, said) = (PathBuf::from(installer), note.with_extension("dit"));
        let why = said.clone();
        std::panic::set_hook(Box::new(move |panic| {
            std::fs::write(&why, panic.to_string()).unwrap()
        }));
        let done = std::panic::catch_unwind(|| {
            assert!(
                kyf_windows::session().unwrap().is_some(),
                "la tâche a gardé les droits d'administrateur"
            );
            whole(&installer);
        });
        let before = std::fs::read_to_string(&said).unwrap_or_default();
        let end = if done.is_ok() { "bon" } else { "échec" };
        std::fs::write(said, format!("{before}\nfini : {end}")).unwrap();
    }

    /// Lance un programme jusqu'au bout, et rend son code.
    fn run(program: &Path, words: &[&str]) -> i32 {
        start(program, words).wait().unwrap().code().unwrap_or(-1)
    }

    /// Ce que contient le dossier des fichiers temporaires.
    fn temporary() -> BTreeSet<PathBuf> {
        let all = std::fs::read_dir(std::env::temp_dir()).unwrap();
        all.map(|one| one.unwrap().path()).collect()
    }

    /// Le retrait, par la commande que Windows a notée. Il rend la main tout de suite : on attend que tout soit parti.
    fn leave(folder: &Path) {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\kyfTopo";
        let said = reg(&["query", key, "/v", "QuietUninstallString"]);
        let program = folder.join("desinstaller.exe");
        assert!(
            said.contains(&format!("\"{}\" --silencieux", program.display())),
            "{said}"
        );
        remove(folder);
    }

    /// Lance le désinstallateur de ce dossier, et attend que tout soit parti, sa copie aussi.
    fn remove(folder: &Path) {
        assert_eq!(run(&folder.join("desinstaller.exe"), &["--silencieux"]), 0);
        let has_relay = || {
            let mut all = std::fs::read_dir(folder.parent().unwrap()).unwrap();
            all.any(|one| {
                one.unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("kyfTopo-retrait-")
            })
        };
        assert!(
            comes(|| !folder.exists() && !has_relay()),
            "{} reste",
            folder.display()
        );
    }

    fn whole(installer: &Path) {
        let places = places();
        let folder = places.local_data.join(r"Programs\kyfTopo");
        let (program, inventory) = (folder.join("kyftopo.exe"), folder.join("installation.txt"));
        std::fs::create_dir_all(places.local_data.join("Programs")).unwrap();
        // Ce qui est à l'utilisateur, et que rien ici ne doit toucher.
        let own = [
            places.local_data.join(r"kyfTopo\versions\essai.txt"),
            std::env::temp_dir().join("essai-schema.kyftopo"),
        ];
        for path in &own {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"a garder").unwrap();
        }
        let (before, loose) = (photo(), temporary());
        let install = || run(installer, &["--silencieux", "--bureau"]);

        println!("un installateur vide, ou un mot inconnu : rien");
        assert_eq!(
            run(Path::new(env!("CARGO_BIN_EXE_installateur")), &["--silencieux"]),
            13
        );
        assert_eq!(run(installer, &["--silencieux", "--bureaux"]), 2);
        assert_eq!(
            run(
                installer,
                &["--silencieux", "--dossier", r"\\serveur.example\partage"]
            ),
            7
        );
        assert_same(&photo(), &before);

        println!("sa fenêtre ouverte, son fichier ne se remplace pas");
        let mut window = start(installer, &[]);
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(window.try_wait().unwrap(), None, "la fenêtre s'est fermée");
        let aside = installer.with_extension("autre");
        assert!(std::fs::rename(installer, &aside).is_err(), "renommé");
        assert!(
            std::fs::File::options().write(true).open(installer).is_err(),
            "ouvert en écriture"
        );
        window.kill().unwrap();
        window.wait().unwrap();
        assert_same(&photo(), &before);

        println!("installer");
        let clock = Instant::now();
        assert_eq!(install(), 0);
        let whole = clock.elapsed();
        println!("en {whole:?}");
        let installed = photo();
        for name in ["kyftopo.exe", "desinstaller.exe", "AVIS-DE-LICENCE.txt"] {
            assert!(folder.join(name).is_file(), "{name}");
        }
        for place in [&places.start_menu, &places.desktop] {
            assert!(place.join("kyfTopo.lnk").is_file());
        }

        println!("réparer");
        std::fs::remove_file(folder.join("AVIS-DE-LICENCE.txt")).unwrap();
        assert_eq!(install(), 0);
        assert_same(&photo(), &installed);

        println!("mettre à jour, puis refuser une version plus ancienne");
        let note = std::fs::read_to_string(&inventory).unwrap();
        let version = format!("version {}\n", env!("CARGO_PKG_VERSION"));
        assert!(note.contains(&version), "{note}");
        std::fs::write(&inventory, note.replace(&version, "version 0.0.1\n")).unwrap();
        assert_eq!(install(), 0);
        assert_same(&photo(), &installed);
        assert_eq!(std::fs::read_to_string(&inventory).unwrap(), note);
        std::fs::write(&inventory, note.replace(&version, "version 99.0.0\n")).unwrap();
        assert_eq!(install(), 5);
        std::fs::write(&inventory, &note).unwrap();
        assert_same(&photo(), &installed);

        println!("kyfTopo ouvert : attendre, sans le fermer");
        let mut open = start(&program, &[]);
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(install(), 4);
        assert_eq!(open.try_wait().unwrap(), None, "kyfTopo s'est fermé");
        open.kill().unwrap();
        open.wait().unwrap();
        // Un antivirus peut encore le lire.
        assert!(comes(|| install() == 0));
        assert_same(&photo(), &installed);

        println!("interrompre, puis réparer ou retirer");
        let mut cuts = 0;
        for at in 0..16u32 {
            leave(&folder);
            assert_same(&photo(), &before);
            let mut cut = start(installer, &["--silencieux", "--bureau"]);
            std::thread::sleep(whole * at / 16);
            let _ = cut.kill();
            cuts += usize::from(!cut.wait().unwrap().success());
            // Le désinstallateur n'est peut-être pas encore là.
            if at % 2 == 1 && folder.join("desinstaller.exe").exists() && inventory.exists() {
                remove(&folder);
                assert_same(&photo(), &before);
            }
            assert!(comes(|| install() == 0), "au {at}e arrêt");
            assert_same(&photo(), &installed);
        }
        println!("{cuts} installations arrêtées net sur 16");
        assert!(cuts > 5, "{cuts}");

        println!("retirer");
        leave(&folder);
        assert_same(&photo(), &before);
        for path in &own {
            assert_eq!(std::fs::read(path).unwrap(), b"a garder", "{}", path.display());
        }
        let more = temporary();
        let ours: Vec<_> = more
            .difference(&loose)
            .filter(|path| path.to_string_lossy().contains("kyf"))
            .collect();
        assert!(
            ours.iter().all(|path| path.ends_with("kyftopo-permis.dit")),
            "{ours:?}"
        );
        println!("vrai_installateur : tout est bon");
    }
}
