//! Installer, mettre à jour, couper, annuler et retirer sur un vrai Windows, le registre comparé avant, après, et après le retrait.
//!
//! Il écrit dans le registre, le menu Démarrer et le Bureau : il ne fait rien ailleurs que sur une machine jetable de GitHub, et seulement
//! si `KYFTOPO_INSTALLE` vaut 1.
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
mod poste {
    use kyf_install::{
        Drafts, Engine, Fate, Flow, Kept, Machine, Order, Others, Package, Places, Progress, RELAY, REMOVE,
        Refusal, Situation, Stop, SystemMachine, Version, keep_own_program, relay, stand_guard,
    };
    use kyf_storage::{Disk, SystemDisk};
    use std::collections::BTreeSet;
    use std::ffi::OsString;
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    const NO_WINDOW: u32 = 0x0800_0000;
    /// Ce qui se lance à la demande de l'essai.
    const WAIT: &str = "attend";
    const LEAVE: &str = "retire";
    const CUT: &str = "coupe";

    pub fn main() {
        // Avant tout rôle : chacun installe ou retire pour de vrai. Un échec, et non un silence : chez GitHub, une variable oubliée
        // ferait croire que l'essai est passé.
        if !is_allowed() {
            eprintln!(
                "vrai_poste : refusé. Il installe pour de vrai : machine jetable de GitHub, avec KYFTOPO_INSTALLE=1."
            );
            std::process::exit(1);
        }
        let words: Vec<OsString> = std::env::args_os().skip(1).collect();
        let word = |rank: usize| words.get(rank).and_then(|word| word.to_str()).unwrap_or_default();
        match word(0) {
            // Le programme installé, ouvert : il attend que l'essai ferme son entrée.
            WAIT => {
                let _ = std::io::stdin().read_to_end(&mut Vec::new());
            }
            // Le désinstallateur, puis sa copie.
            LEAVE => relay([words[1].clone()]).unwrap(),
            RELAY => {
                stand_guard(words[1..].to_vec()).unwrap();
            }
            REMOVE => {
                let removed = engine().remove(word(1), Fate::Keep, &mut |_| {});
                let said = removed.map(|removed| format!("{:?}", removed.kept));
                // Lourd, comme le sera la fenêtre : la copie doit s'effacer quand même.
                std::mem::forget(std::hint::black_box(vec![7u8; 200 << 20]));
                std::fs::write(&words[2], format!("{said:?}")).unwrap();
            }
            // Une installation tuée net à cette avancée.
            CUT => {
                let (at, own) = (word(1).parse().unwrap(), own());
                let mut seen = 0;
                let _ = engine().install(&new(&own, &with(&own, "2")), &everything(), &mut |_| {
                    if seen == at {
                        std::process::abort();
                    }
                    seen += 1;
                    Flow::Go
                });
            }
            _ => whole(),
        }
    }

    fn is_allowed() -> bool {
        let is = |name: &str, value: &str| std::env::var(name).is_ok_and(|found| found == value);
        is("GITHUB_ACTIONS", "true") && is("KYFTOPO_INSTALLE", "1")
    }

    fn engine() -> Engine<'static, SystemDisk, SystemMachine> {
        Engine::new(&SystemDisk, &SystemMachine)
    }

    fn places() -> Places {
        SystemMachine.places().unwrap()
    }

    /// Cet essai sert de programme et de désinstallateur.
    fn own() -> Vec<u8> {
        std::fs::read(std::env::current_exe().unwrap()).unwrap()
    }

    /// Le même programme, avec une autre empreinte : Windows ne lit pas ce qui suit la fin.
    fn with(own: &[u8], more: &str) -> Vec<u8> {
        [own, more.as_bytes()].concat()
    }

    fn old<'a>(own: &'a [u8], program: &'a [u8]) -> Package<'a> {
        Package {
            version: Version(0, 1, 0),
            uninstaller: own,
            notices: b"avis",
            program,
        }
    }

    fn new<'a>(own: &'a [u8], program: &'a [u8]) -> Package<'a> {
        Package {
            version: Version(0, 2, 0),
            notices: b"nouveaux avis",
            ..old(own, program)
        }
    }

    fn everything() -> Order {
        let mut order = Order::default();
        order.choices.desktop = true;
        order
    }

    fn install(package: &Package<'_>) -> Result<Situation, Stop> {
        let done = engine().install(package, &everything(), &mut |_: Progress| Flow::Go)?;
        assert_eq!(done.kept, []);
        Ok(done.before)
    }

    fn reg(words: &[&str]) -> String {
        let out = Command::new(places().windows.join(r"System32\reg.exe"))
            .args(words)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Chaque valeur du registre où un installateur pourrait écrire, avec sa clé devant, et chaque fichier des dossiers touchés.
    fn photo() -> BTreeSet<String> {
        let mut all = BTreeSet::new();
        for root in [
            r"HKCU\Software\Classes",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts",
            r"HKCU\Environment",
            r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall",
            r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run",
            r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        ] {
            let mut key = String::new();
            for line in reg(&["query", root, "/s"])
                .lines()
                .filter(|line| !line.trim().is_empty())
            {
                if line.starts_with("HKEY_") {
                    key = line.to_owned();
                    all.insert(key.clone());
                } else {
                    all.insert(format!("{key} :: {}", line.trim()));
                }
            }
        }
        // Ce que l'Explorateur note pour lui-même pendant l'essai.
        all.retain(|line| !line.contains(r"\Local Settings"));
        let places = places();
        for folder in [
            &places.start_menu,
            &places.desktop,
            &places.local_data.join("Programs"),
            &places.local_data.join(r"Programs\kyfTopo"),
        ] {
            for entry in std::fs::read_dir(folder).into_iter().flatten() {
                let path = entry.unwrap().path();
                let size = path
                    .metadata()
                    .map_or(0, |found| if found.is_file() { found.len() } else { 0 });
                all.insert(format!("{} ({size})", path.display()));
            }
        }
        all
    }

    #[track_caller]
    fn assert_same(found: &BTreeSet<String>, expected: &BTreeSet<String>) {
        let more: Vec<_> = found.difference(expected).collect();
        let less: Vec<_> = expected.difference(found).collect();
        assert!(
            more.is_empty() && less.is_empty(),
            "en plus : {more:#?}\nen moins : {less:#?}"
        );
    }

    fn start(program: &Path, words: &[&str]) -> Child {
        Command::new(program)
            .args(words)
            .stdin(Stdio::piped())
            .creation_flags(NO_WINDOW)
            .spawn()
            .unwrap()
    }

    fn comes(mut is_true: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while !is_true() {
            if start.elapsed() > Duration::from_secs(30) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        true
    }

    /// Le désinstallateur installé, lancé comme le fait Windows. Il s'efface lui-même, et sa copie aussi.
    fn leave(folder: &Path) -> String {
        let said = std::env::temp_dir().join("kyftopo-retrait.txt");
        let _ = std::fs::remove_file(&said);
        let mut uninstaller = start(&folder.join("desinstaller.exe"), &[LEAVE, said.to_str().unwrap()]);
        assert!(uninstaller.wait().unwrap().success());
        assert!(comes(
            || std::fs::read_to_string(&said).is_ok_and(|text| !text.is_empty())
        ));
        let programs = places().local_data.join("Programs");
        let is_relay = |path: PathBuf| path.to_string_lossy().contains("kyfTopo-retrait-");
        let has_relay = || {
            std::fs::read_dir(&programs)
                .unwrap()
                .any(|one| is_relay(one.unwrap().path()))
        };
        assert!(comes(|| !has_relay()), "la copie du désinstallateur reste");
        std::fs::read_to_string(said).unwrap()
    }

    fn whole() {
        let _own = keep_own_program().unwrap();
        let places = places();
        let folder = places.local_data.join(r"Programs\kyfTopo");
        let program = folder.join("kyftopo.exe");
        std::fs::create_dir_all(places.local_data.join("Programs")).unwrap();
        // draw.io et Visio, comme s'ils étaient là.
        for words in [
            [r"HKCU\Software\Classes\.drawio", "/ve", "draw.io"],
            [r"HKCU\Software\Classes\.vsdx", "/ve", "Visio.Drawing.15"],
        ] {
            reg(&["add", words[0], words[1], "/d", words[2], "/f"]);
        }
        reg(&[
            "add",
            r"HKCU\Software\Classes\.vsdx\OpenWithProgids",
            "/v",
            "Visio.Drawing.15",
            "/t",
            "REG_NONE",
            "/f",
        ]);
        let own = own();
        let (first, second) = (with(&own, "1"), with(&own, "2"));
        let (old, new) = (old(&own, &first), new(&own, &second));
        let before = photo();

        println!("installer");
        assert_eq!(install(&old), Ok(Situation::Fresh));
        let installed = photo();
        for line in installed.difference(&before) {
            let ours = [
                "Uninstall\\kyfTopo",
                "kyfTopo.Schema.1",
                r"Applications\kyftopo.exe",
                r"Classes\.kyftopo",
            ];
            let parents = [
                r"Classes\Applications",
                r"Classes\.drawio\OpenWithProgids",
                r"CurrentVersion\Uninstall",
            ];
            let is_ours =
                ours.iter().any(|part| line.contains(part)) || parents.iter().any(|end| line.ends_with(end));
            let is_file = line.contains("kyfTopo.lnk") || line.contains(r"Programs\kyfTopo");
            assert!(is_ours || is_file, "{line}");
        }
        assert_eq!(
            before.difference(&installed).collect::<Vec<_>>(),
            Vec::<&String>::new()
        );
        assert_eq!(SystemMachine.others(&folder).unwrap(), Others::default());
        for place in [&places.start_menu, &places.desktop] {
            assert_eq!(
                SystemMachine.shortcut_target(&place.join("kyfTopo.lnk")),
                Some(program.clone())
            );
        }

        println!("ouvert : attendre");
        let mut open = start(&program, &[WAIT]);
        assert!(engine().is_open(&folder));
        assert_eq!(install(&new), Err(Stop::Open));
        drop(open.stdin.take());
        open.wait().unwrap();
        // Un antivirus peut encore le lire.
        assert!(comes(|| !engine().is_open(&folder)));
        assert_same(&photo(), &installed);

        println!("annuler");
        for at in 0..8 {
            let mut seen = 0;
            let done = engine().install(&new, &everything(), &mut |_| {
                seen += 1;
                if seen > at { Flow::Cancel } else { Flow::Go }
            });
            if done.is_ok() {
                break;
            }
            assert_eq!(done, Err(Stop::Cancelled));
            assert_same(&photo(), &installed);
        }

        println!("couper à chaque avancée, puis réparer");
        assert!(matches!(
            install(&new),
            Ok(Situation::Update(_) | Situation::Same)
        ));
        let updated = photo();
        for at in 0..12 {
            assert_eq!(leave(&folder), r#"Ok("[]")"#);
            assert_same(&photo(), &before);
            assert_eq!(install(&old), Ok(Situation::Fresh));
            let mut cut = start(&std::env::current_exe().unwrap(), &[CUT, &at.to_string()]);
            cut.wait().unwrap();
            // Une fois sur deux, réparer ; sinon, retirer aussitôt ce qui est à moitié fait.
            if at % 2 == 0 {
                install(&new).unwrap();
                assert_same(&photo(), &updated);
            }
        }
        assert_eq!(install(&old), Err(Stop::Newer(new.version)));

        println!("couper une première installation, puis réparer ou retirer");
        install(&new).unwrap();
        let mut cuts = 0;
        for at in 0..12 {
            assert_eq!(leave(&folder), r#"Ok("[]")"#);
            assert_same(&photo(), &before);
            let mut cut = start(&std::env::current_exe().unwrap(), &[CUT, &at.to_string()]);
            cuts += usize::from(!cut.wait().unwrap().success());
            if at % 2 == 1 {
                // Le désinstallateur n'est peut-être pas encore là : le moteur, lui, sait finir.
                match engine().remove(folder.to_str().unwrap(), Fate::Keep, &mut |_| {}) {
                    Ok(removed) => assert_eq!(removed.kept, []),
                    Err(stop) => assert_eq!(stop, Stop::NotInstalled),
                }
                assert_same(&photo(), &before);
            }
            install(&new).unwrap();
            assert_same(&photo(), &updated);
        }
        assert!(cuts > 5, "{cuts}");

        println!("effacer le dossier à la main, réinstaller ailleurs, retirer");
        assert_eq!(leave(&folder), r#"Ok("[]")"#);
        assert_same(&photo(), &before);
        let chosen = places.local_data.join(r"Programs\Essai\kyfTopo");
        let order = Order {
            folder: Some(chosen.to_string_lossy().into_owned()),
            ..everything()
        };
        engine().install(&old, &order, &mut |_| Flow::Go).unwrap();
        // Un antivirus peut encore y lire.
        assert!(comes(|| std::fs::remove_dir_all(chosen.parent().unwrap()).is_ok()));
        assert_eq!(install(&new), Ok(Situation::Gone));
        for place in [&places.start_menu, &places.desktop] {
            let target = SystemMachine.shortcut_target(&place.join("kyfTopo.lnk"));
            assert_eq!(target, Some(program.clone()));
        }
        assert_eq!(leave(&folder), r#"Ok("[]")"#);
        // Rien de plus qu'avant. Une clé vide qui contenait les nôtres a pu partir avec elles.
        let after = photo();
        assert_eq!(
            after.difference(&before).collect::<Vec<_>>(),
            Vec::<&String>::new()
        );
        let less: Vec<_> = before.difference(&after).collect();
        assert!(
            less.iter()
                .all(|line| line.starts_with("HKEY_") && !line.contains(" :: ")),
            "{less:#?}"
        );
        for key in less {
            reg(&["add", key, "/f"]);
        }
        assert_same(&photo(), &before);
        install(&new).unwrap();

        println!("une fenêtre ouverte garde ses copies de reprise");
        let alive = places.local_data.join(r"kyfTopo\reprise\abcdef0123456");
        std::fs::create_dir_all(&alive).unwrap();
        std::fs::write(alive.join("schema-1.kyftopo"), b"un travail").unwrap();
        let lock = SystemDisk.lock(&alive.join("lock"), true).unwrap().unwrap();
        let asked = engine().survey_removal(folder.to_str().unwrap()).unwrap();
        assert!(asked.data.is_used);
        let fate = Fate::Erase {
            drafts: asked.data.drafts,
        };
        let refused = engine().remove(folder.to_str().unwrap(), fate, &mut |_| {});
        assert_eq!(refused, Err(Stop::Open));
        assert!(alive.join("schema-1.kyftopo").exists());
        drop(lock);

        println!("retirer sans toucher au reste");
        for name in ["schema.kyftopo", "notes.txt"] {
            std::fs::write(folder.join(name), b"a garder").unwrap();
        }
        let data = places.local_data.join("kyfTopo");
        let (outside, draft) = (
            data.with_file_name("kyfTopo-dehors"),
            data.join(r"reprise\0123456789abc"),
        );
        for folder in [&outside, &draft, &data.join("versions")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(outside.join("a.txt"), b"a garder").unwrap();
        std::fs::write(draft.join("schema-1.kyftopo"), b"un travail").unwrap();
        let junction = data.join(r"versions\lien");
        let made = Command::new(places.windows.join(r"System32\cmd.exe"))
            .args(["/d", "/c", "mklink", "/j"])
            .args([&junction, &outside])
            .output()
            .unwrap();
        assert!(made.status.success());
        let asked = engine().survey_removal(folder.to_str().unwrap()).unwrap();
        assert!(asked.data.drafts.count() > 1);
        let erase = |drafts| engine().remove(folder.to_str().unwrap(), Fate::Erase { drafts }, &mut |_| {});
        let count = asked.data.drafts.count();
        assert_eq!(erase(Drafts::default()), Err(Stop::Drafts(count)));
        let removed = erase(asked.data.drafts).unwrap();
        assert_eq!(removed.kept, [Kept::PersonalData, Kept::Folder]);
        assert!(!draft.exists() && !alive.exists() && junction.exists());
        for kept in [
            folder.join("schema.kyftopo"),
            folder.join("notes.txt"),
            outside.join("a.txt"),
        ] {
            assert_eq!(std::fs::read(&kept).unwrap(), b"a garder", "{}", kept.display());
        }

        println!("un dossier occupé, puis tout rendre");
        assert_eq!(install(&old), Err(Stop::Refused(Refusal::Occupied)));
        std::fs::remove_dir(&junction).unwrap();
        for folder in [&folder, &outside] {
            assert!(comes(|| std::fs::remove_dir_all(folder).is_ok()));
        }
        assert_same(&photo(), &before);
        println!("vrai_poste : tout est bon");
    }
}
