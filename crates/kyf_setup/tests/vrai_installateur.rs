//! L'installateur et le désinstallateur livrés, sur un vrai Windows, sans fenêtre puis avec : installer, réparer, mettre à jour, interrompre,
//! attendre kyfTopo ouvert, retirer. Le registre et les dossiers sont comparés à chaque fois.
//!
//! Il installe pour de vrai : il ne fait rien ailleurs que sur une machine jetable de GitHub (`releve::is_disposable`), et seulement si
//! `KYFTOPO_INSTALLE` vaut 1. `KYFTOPO_INSTALLATEUR` et `KYFTOPO_DESINSTALLER` : ceux que `cargo xtask paquet` vient de faire.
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
    use super::releve::{
        ALLOWED, IS_BUILT_THERE, assert_same, comes, is_allowed, is_disposable, photo, places, reg, start,
    };
    use kyf_install::{Engine, Fate, Stop, SystemMachine};
    use kyf_storage::{Fingerprint, SystemDisk};
    use kyf_windows::watch::{Watched, watch_family};
    use std::collections::BTreeSet;
    use std::os::windows::process::CommandExt;
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    /// L'essai relancé sans les droits d'administrateur. Suit le fichier qui le permet.
    const LOWERED: &str = "sans-droits";
    /// L'essai à la place de kyfTopo, ouvert dans une autre séance. Suit le fichier où il le dit.
    const WAIT: &str = "attend";
    /// Les titres des deux fenêtres.
    const INSTALLS: &str = "Installer kyfTopo";
    const REMOVES: &str = "Désinstaller kyfTopo";
    const READER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vrai_installateur/page.ps1");
    const NO_WINDOW: u32 = 0x0800_0000;
    /// Celles que Windows n'a pas, ou pas toujours.
    const ABSENT: [&str; 4] = [
        "dxcompiler.dll",
        "dxil.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
    ];

    /// Les programmes livrés.
    struct Given {
        installer: PathBuf,
        uninstaller: PathBuf,
    }

    pub fn main() {
        let words: Vec<String> = std::env::args().skip(1).collect();
        let own = std::env::current_exe().unwrap();
        // À la place de kyfTopo, et lancé comme lui, sans un mot : par le désinstallateur.
        if words.is_empty() && own.ends_with("kyftopo.exe") {
            return wait(&launched());
        }
        if let [word, note] = &words[..] {
            match word.as_str() {
                LOWERED => return lowered(Path::new(note)),
                WAIT => return wait(Path::new(note)),
                _ => {}
            }
        }
        if !is_allowed() {
            eprintln!(
                "vrai_installateur : refusé. Il installe pour de vrai : machine jetable de GitHub, avec KYFTOPO_INSTALLE=1."
            );
            std::process::exit(1);
        }
        let given = |name: &str| PathBuf::from(std::env::var_os(name).unwrap());
        let given = Given {
            installer: given("KYFTOPO_INSTALLATEUR"),
            uninstaller: given("KYFTOPO_DESINSTALLER"),
        };
        or_tidy(&given, || everywhere(&given));
    }

    /// Fait ce travail. S'il échoue, retire ce qu'il a installé, puis échoue de même.
    fn or_tidy(given: &Given, work: impl FnOnce()) {
        let Err(panic) = catch_unwind(AssertUnwindSafe(work)) else {
            return;
        };
        println!("échec : retirer ce qui est installé");
        // Ce qui tourne encore retiendrait les fichiers.
        for note in [elsewhere(), launched()] {
            let _ = std::fs::write(note.with_extension("fin"), "");
        }
        let installer = given.installer.file_name().unwrap_or_default().to_string_lossy();
        for name in [
            "kyftopo.exe",
            "desinstaller.exe",
            "kyfTopo-retrait-*",
            &*installer,
        ] {
            let filter = format!("IMAGENAME eq {name}");
            let taskkill = places().windows.join(r"System32\taskkill.exe");
            let _ = Command::new(taskkill).args(["/f", "/fi", &filter]).output();
        }
        // Le moteur lui-même : il sait finir ce qui est à moitié fait, et le désinstallateur n'est peut-être pas là.
        let folder = places().local_data.join(r"Programs\kyfTopo");
        let engine = Engine::new(&SystemDisk, &SystemMachine);
        let mut last = None;
        let is_gone = comes(|| {
            last = Some(engine.remove(&folder.to_string_lossy(), Fate::Keep, &mut |_| {}));
            matches!(last, Some(Ok(_) | Err(Stop::NotInstalled)))
        });
        println!(
            "retiré : {is_gone}, {last:?}. Son dossier reste : {}",
            folder.exists()
        );
        resume_unwind(panic);
    }

    fn everywhere(given: &Given) {
        // D'une autre séance de Windows, et d'un autre compte : celui du système.
        let folder = places().local_data.join(r"Programs\kyfTopo");
        let action = format!(
            "\"{}\" {WAIT} \"{}\"",
            folder.join("kyftopo.exe").display(),
            elsewhere().display()
        );
        let away = Task::new("kyfTopo-essai-ailleurs", &action, &["/ru", "SYSTEM"]);
        if kyf_windows::session().unwrap().is_some() {
            println!(
                "::warning::E19 n'est pas prouvé ici : Windows ne sépare pas les droits de ce compte, et rien ne se lance « en tant \
                 qu'administrateur »."
            );
            return whole(given, &|| away.start());
        }
        raised(given);
        lower(given, &away);
    }

    /// Une tâche de Windows, qui part avec l'essai, même s'il échoue. Elle ne peut naître que sur une machine jetable.
    struct Task(&'static str);

    impl Task {
        fn new(name: &'static str, action: &str, who: &[&str]) -> Self {
            assert!(is_allowed(), "jamais ailleurs que chez GitHub");
            // D'abord celle-ci : même à moitié créée, elle sera retirée.
            let task = Self(name);
            let words = [
                "/create", "/tn", name, "/tr", action, "/sc", "once", "/st", "00:00", "/f",
            ];
            assert_eq!(tasks(&[&words[..], who].concat()), 0, "{name} ne se crée pas");
            task
        }

        fn start(&self) {
            assert_eq!(tasks(&["/run", "/tn", self.0]), 0, "{} ne part pas", self.0);
        }
    }

    impl Drop for Task {
        fn drop(&mut self) {
            for words in [&["/end", "/tn", self.0][..], &["/delete", "/tn", self.0, "/f"]] {
                let _ = tasks(words);
            }
        }
    }

    fn tasks(words: &[&str]) -> i32 {
        run(&places().windows.join(r"System32\schtasks.exe"), words)
    }

    /// Où kyfTopo, dans l'autre séance, dit la sienne. Le même nom, en `.fin` : il doit se fermer.
    fn elsewhere() -> PathBuf {
        std::env::temp_dir().join("kyftopo-ailleurs.txt")
    }

    /// Où le dit celui que lance la fenêtre du désinstallateur.
    fn launched() -> PathBuf {
        std::env::temp_dir().join("kyftopo-lance.txt")
    }

    /// Il ne fait qu'attendre. Le compte du système n'a pas nos variables.
    fn wait(note: &Path) {
        if !IS_BUILT_THERE {
            std::process::exit(1);
        }
        std::fs::write(note, format!("{:?}", kyf_windows::session())).unwrap();
        let start = Instant::now();
        while !note.with_extension("fin").exists() && start.elapsed() < Duration::from_secs(180) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Lancés « en tant qu'administrateur », les deux refusent, avec et sans fenêtre. Rien ne change.
    fn raised(given: &Given) {
        println!("lancés en administrateur : refuser");
        let before = photo();
        for (program, title) in [(&given.installer, INSTALLS), (&given.uninstaller, REMOVES)] {
            assert_eq!(run(program, &["--silencieux"]), 14, "{title}");
            let mut window = start(program, &[]);
            page(title, "sans droits d'administrateur", Some("Fermer"));
            assert!(window.wait().unwrap().success(), "{title}");
        }
        assert_same(&photo(), &before);
    }

    fn permit() -> String {
        ALLOWED.map(|(name, value)| format!("{name}={value}\n")).concat()
    }

    /// Windows relance cet essai avec les droits ordinaires du même compte. Une tâche n'a pas nos variables : elles vont dans un fichier.
    fn lower(given: &Given, away: &Task) {
        println!("puis recommencer sans ces droits");
        let note = std::env::temp_dir().join("kyftopo-permis.txt");
        let (said, asks) = (note.with_extension("dit"), note.with_extension("demande"));
        for path in [&said, &asks] {
            let _ = std::fs::remove_file(path);
        }
        let Given {
            installer,
            uninstaller,
        } = given;
        let paths = format!("{}\n{}", installer.display(), uninstaller.display());
        std::fs::write(&note, permit() + &paths).unwrap();
        let own = std::env::current_exe().unwrap();
        let action = format!("\"{}\" {LOWERED} \"{}\"", own.display(), note.display());
        let task = Task::new("kyfTopo-essai", &action, &["/rl", "LIMITED", "/it"]);
        task.start();
        let start = Instant::now();
        let end = loop {
            // Il n'a pas le droit de lancer un programme dans une autre séance : il le demande.
            if asks.exists() {
                away.start();
                std::fs::remove_file(&asks).unwrap();
            }
            let text = std::fs::read_to_string(&said).unwrap_or_default();
            if let Some(end) = text.lines().last().filter(|line| line.starts_with("fini : ")) {
                println!("{text}");
                break end.to_owned();
            }
            assert!(
                start.elapsed() < Duration::from_secs(900),
                "sans réponse :\n{text}"
            );
            std::thread::sleep(Duration::from_millis(500));
        };
        let _ = std::fs::remove_file(note);
        assert_eq!(end, "fini : bon");
    }

    /// Ce que lance la tâche. Sans le fichier écrit par [`lower`], ou ailleurs que chez GitHub, il ne fait rien.
    fn lowered(note: &Path) {
        let text = std::fs::read_to_string(note).unwrap_or_default();
        let paths = text.strip_prefix(&permit()).filter(|_| is_disposable());
        let Some((installer, uninstaller)) = paths.and_then(|paths| paths.split_once('\n')) else {
            std::process::exit(1);
        };
        let given = Given {
            installer: installer.into(),
            uninstaller: uninstaller.into(),
        };
        let (said, asks) = (note.with_extension("dit"), note.with_extension("demande"));
        let why = said.clone();
        std::panic::set_hook(Box::new(move |panic| {
            let before = std::fs::read_to_string(&why).unwrap_or_default();
            let _ = std::fs::write(&why, format!("{before}{panic}\n"));
        }));
        let done = catch_unwind(|| {
            assert!(
                kyf_windows::session().unwrap().is_some(),
                "la tâche a gardé les droits d'administrateur"
            );
            or_tidy(&given, || whole(&given, &|| std::fs::write(&asks, "").unwrap()));
        });
        let before = std::fs::read_to_string(&said).unwrap_or_default();
        let end = if done.is_ok() { "bon" } else { "échec" };
        std::fs::write(said, format!("{before}\nfini : {end}")).unwrap();
    }

    /// Lance un programme jusqu'au bout, et rend son code.
    fn run(program: &Path, words: &[&str]) -> i32 {
        start(program, words).wait().unwrap().code().unwrap_or(-1)
    }

    /// Attend cette phrase dans la fenêtre qui a ce titre, puis y presse ce bouton, comme le ferait un lecteur d'écran.
    fn page(title: &str, phrase: &str, button: Option<&str>) {
        let shell = places()
            .windows
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut words = vec![
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            READER,
        ];
        words.extend(["-Titre", title, "-Phrase", phrase]);
        words.extend(button.into_iter().flat_map(|button| ["-Bouton", button]));
        let out = Command::new(shell)
            .args(words)
            .creation_flags(NO_WINDOW)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "« {title} », attendu « {phrase} » puis {button:?} : {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Ce que contient le dossier des fichiers temporaires, sans ce que cet essai y met lui-même.
    fn temporary() -> BTreeSet<PathBuf> {
        let all = std::fs::read_dir(std::env::temp_dir()).unwrap();
        let all = all.flatten().map(|one| one.path());
        all.filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            !name.starts_with("kyftopo-") && !name.starts_with("__PSScriptPolicyTest")
        })
        .collect()
    }

    /// Ce qui apparaît dans ce dossier pendant un travail, même effacé aussitôt.
    fn appears(work: impl FnOnce()) -> BTreeSet<PathBuf> {
        let (before, is_done) = (temporary(), AtomicBool::new(false));
        std::thread::scope(|scope| {
            let eye = scope.spawn(|| {
                let mut all = BTreeSet::new();
                while !is_done.load(Ordering::Relaxed) {
                    all.append(&mut temporary());
                    std::thread::sleep(Duration::from_millis(2));
                }
                all.append(&mut temporary());
                all
            });
            // Un échec ne laisse pas ce fil tourner.
            let done = catch_unwind(AssertUnwindSafe(work));
            is_done.store(true, Ordering::Relaxed);
            let all = eye.join().unwrap();
            if let Err(panic) = done {
                resume_unwind(panic);
            }
            all.difference(&before).cloned().collect()
        })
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
        vanishes(folder);
    }

    fn has_relay(folder: &Path) -> bool {
        let mut all = std::fs::read_dir(folder.parent().unwrap()).unwrap();
        all.any(|one| {
            let name = one.unwrap().file_name();
            name.to_string_lossy().starts_with("kyfTopo-retrait-")
        })
    }

    #[track_caller]
    fn vanishes(folder: &Path) {
        assert!(
            comes(|| !folder.exists() && !has_relay(folder)),
            "{} reste",
            folder.display()
        );
    }

    /// Ouvre le désinstallateur installé, puis l'annule. Chaque programme de la suite est suivi : lui, sa copie, et celui qui a la fenêtre.
    fn watched(folder: &Path) -> Watched {
        std::thread::scope(|scope| {
            let hand = scope.spawn(|| page(REMOVES, "Ce qui part", Some("Annuler")));
            let mut command = Command::new(folder.join("desinstaller.exe"));
            let watched = watch_family(&mut command, Duration::from_secs(60)).unwrap();
            hand.join().unwrap();
            watched
        })
    }

    /// Le désinstallateur avec sa fenêtre, seul puis entouré d'un témoin pour chaque bibliothèque qu'il charge, à côté de lui et de sa copie.
    fn libraries(folder: &Path) {
        let windows = places().windows;
        let is_stranger = |path: &&PathBuf| {
            let (path, windows) = (path.to_string_lossy(), windows.to_string_lossy());
            !path.to_lowercase().starts_with(&(windows.to_lowercase() + "\\"))
        };
        let check = |watched: &Watched| {
            assert_eq!(watched.code, Some(0), "{watched:?}");
            let name = |path: &PathBuf| path.file_name().unwrap().to_string_lossy().into_owned();
            let programs: Vec<_> = watched.programs.iter().map(name).collect();
            let relays = programs
                .iter()
                .filter(|name| name.starts_with("kyfTopo-retrait-"));
            assert_eq!(relays.count(), 2, "la copie, puis la fenêtre : {programs:?}");
            assert_eq!(
                watched.libraries.iter().find(is_stranger),
                None,
                "hors de Windows"
            );
            let all = watched.libraries.iter().map(|path| name(path).to_lowercase());
            all.collect::<BTreeSet<_>>()
        };
        let alone = check(&watched(folder));
        assert!(alone.contains("d3d12.dll"), "il a bien dessiné : {alone:?}");
        let system = windows.join("System32");
        let mut witnesses = Vec::new();
        for library in alone.iter().map(String::as_str).chain(ABSENT) {
            let real = system.join(library);
            let real = if real.exists() {
                real
            } else {
                system.join("version.dll")
            };
            for place in [folder, folder.parent().unwrap()] {
                let witness = place.join(library);
                std::fs::copy(&real, &witness).unwrap();
                witnesses.push(witness);
            }
        }
        check(&watched(folder));
        for witness in witnesses {
            assert!(
                comes(|| std::fs::remove_file(&witness).is_ok()),
                "{}",
                witness.display()
            );
        }
    }

    /// `open_elsewhere` : lance le programme installé dans une autre séance de Windows.
    fn whole(given: &Given, open_elsewhere: &dyn Fn()) {
        let installer = &given.installer;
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
        assert!(!folder.exists(), "kyfTopo est déjà là");
        let before = photo();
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

        println!("avec sa fenêtre : son fichier ne se remplace pas, et un clic installe");
        let mut window = start(installer, &[]);
        page(INSTALLS, "Dessinez vos schémas", None);
        let is_kept = || {
            let aside = installer.with_extension("autre");
            assert!(std::fs::rename(installer, &aside).is_err(), "renommé");
            let open = std::fs::File::options().write(true).open(installer);
            assert!(open.is_err(), "ouvert en écriture");
        };
        is_kept();
        assert_same(&photo(), &before);
        page(INSTALLS, "Dessinez vos schémas", Some("Installer"));
        page(INSTALLS, "Il est dans le menu Démarrer", None);
        is_kept();
        assert!(program.is_file() && places.start_menu.join("kyfTopo.lnk").is_file());
        page(INSTALLS, "kyfTopo est installé", Some("Fermer"));
        assert!(window.wait().unwrap().success());

        println!("le désinstallateur avec sa fenêtre : les bibliothèques de Windows seules");
        let installed = photo();
        libraries(&folder);
        // Sa copie, suivie de près, a pu rester : le passage suivant la retire.
        println!("puis un clic retire tout, lui et sa copie compris");
        let mut first = start(&folder.join("desinstaller.exe"), &[]);
        assert!(first.wait().unwrap().success(), "il laisse la suite à sa copie");
        page(REMOVES, "Ce qui part", None);
        if !has_relay(&folder) {
            panic!("la fenêtre n'est pas celle de la copie");
        }
        assert_same(
            &photo()
                .into_iter()
                .filter(|line| !line.contains("kyfTopo-retrait-"))
                .collect(),
            &installed,
        );
        page(REMOVES, "Ce qui part", Some("Désinstaller"));
        page(REMOVES, "kyfTopo est retiré", Some("Fermer"));
        vanishes(&folder);
        assert_same(&photo(), &before);

        println!("rien ne passe par les fichiers temporaires, même un instant");
        // Un autre programme de la machine peut y écrire au même moment : ce qui est à nous y serait à chaque fois.
        let is_clean = (0..3).any(|_| {
            let seen = appears(|| {
                assert_eq!(install(), 0);
                remove(&folder);
            });
            println!("apparu : {seen:?}");
            seen.is_empty()
        });
        assert!(is_clean);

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

        println!("réparer : un fichier et un raccourci effacés reviennent");
        std::fs::remove_file(folder.join("AVIS-DE-LICENCE.txt")).unwrap();
        std::fs::remove_file(places.start_menu.join("kyfTopo.lnk")).unwrap();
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

        let new = std::fs::read(&program).unwrap();
        // Met un autre programme à la place de kyfTopo, et le note comme le ferait l'installation : il est alors reconnu.
        let replace = |bytes: &[u8], version_now: &str| {
            assert!(
                comes(|| std::fs::write(&program, bytes).is_ok()),
                "{}",
                program.display()
            );
            let print = |bytes: &[u8]| Fingerprint::of(bytes).to_string();
            let changed = note.replace(&print(&new), &print(bytes));
            assert_ne!(changed, note);
            std::fs::write(&inventory, changed.replace(&version, version_now)).unwrap();
        };

        println!("ouvert dans une autre séance : la fenêtre attend, puis reprend seule");
        let note_away = elsewhere();
        let end = note_away.with_extension("fin");
        for path in [&note_away, &end] {
            let _ = std::fs::remove_file(path);
        }
        replace(
            &std::fs::read(std::env::current_exe().unwrap()).unwrap(),
            &version,
        );
        open_elsewhere();
        let there = || std::fs::read_to_string(&note_away).unwrap_or_default();
        assert!(comes(|| !there().is_empty()), "rien ne s'est ouvert ailleurs");
        assert_ne!(there(), format!("{:?}", kyf_windows::session()), "la même séance");
        assert_eq!(install(), 4);
        let mut window = start(installer, &[]);
        page(INSTALLS, "C'est la même version", Some("Réparer"));
        page(INSTALLS, "En attente de la fermeture", None);
        std::fs::write(&end, "").unwrap();
        page(INSTALLS, "kyfTopo est réparé", Some("Fermer"));
        assert!(window.wait().unwrap().success());
        for path in [&note_away, &end] {
            let _ = std::fs::remove_file(path);
        }
        assert_same(&photo(), &installed);

        println!("kyfTopo lancé par le désinstallateur : la copie part quand même, avant lui");
        let (note_launched, draft) = (
            launched(),
            places.local_data.join(r"kyfTopo\reprise\0123456789abc"),
        );
        let end = note_launched.with_extension("fin");
        for path in [&note_launched, &end] {
            let _ = std::fs::remove_file(path);
        }
        std::fs::create_dir_all(&draft).unwrap();
        std::fs::write(draft.join("schema-1.kyftopo"), b"un travail").unwrap();
        replace(
            &std::fs::read(std::env::current_exe().unwrap()).unwrap(),
            &version,
        );
        assert_eq!(run(&folder.join("desinstaller.exe"), &[]), 0);
        let keep = "Garder mes réglages, mes versions et mes brouillons";
        page(REMOVES, "Ce qui part", Some(keep));
        page(
            REMOVES,
            "Un brouillon n'a pas été repris.",
            Some("Le reprendre d'abord"),
        );
        assert!(comes(|| note_launched.exists()), "kyfTopo ne s'est pas lancé");
        assert!(has_relay(&folder), "la fenêtre est celle de la copie");
        page(REMOVES, "Ce qui part", Some("Annuler"));
        assert!(comes(|| !has_relay(&folder)), "kyfTopo ouvert retient la copie");
        let is_open = || kyf_windows::hold_program(&program).is_ok_and(|held| held.is_none());
        assert!(is_open() && !end.exists(), "il s'est fermé avant");
        std::fs::write(&end, "").unwrap();
        assert!(comes(|| !is_open()));
        std::fs::remove_dir_all(&draft).unwrap();
        for path in [&note_launched, &end] {
            let _ = std::fs::remove_file(path);
        }
        assert!(comes(|| install() == 0));
        assert_same(&photo(), &installed);

        println!("interrompre une mise à jour : le programme est toujours entier, l'ancien ou le nouveau");
        let old = [&new[..], b"ancien"].concat();
        let (mut olds, mut news) = (0, 0);
        for at in 0..12u32 {
            replace(&old, "version 0.0.1\n");
            let mut cut = start(installer, &["--silencieux"]);
            std::thread::sleep(whole * at / 12);
            let _ = cut.kill();
            cut.wait().unwrap();
            let found = std::fs::read(&program).unwrap();
            olds += usize::from(found == old);
            news += usize::from(found == new);
            assert_eq!(olds + news, at as usize + 1, "au {at}e arrêt, ni l'un ni l'autre");
            assert!(comes(|| install() == 0), "au {at}e arrêt");
            assert_same(&photo(), &installed);
        }
        println!("l'ancien {olds} fois, le nouveau {news} fois");
        assert!(olds > 2, "{olds}");

        println!("interrompre une installation, puis réparer ou retirer");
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
        println!("vrai_installateur : tout est bon");
    }
}
