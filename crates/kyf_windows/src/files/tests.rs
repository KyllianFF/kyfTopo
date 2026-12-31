use super::*;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TEMPORARY, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};

/// Un outil lancé ne montre aucune fenêtre.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PREFIX: &str = "kyftopo-windows-";

/// Un dossier à cet essai, retiré à la fin : dans celui que donne `KYFTOPO_ESSAI_DISQUE`, sinon parmi les fichiers temporaires du
/// système. Jamais dans un dossier synchronisé : un nuage recevrait tout ce qui s'y écrit.
struct Folder(PathBuf);

/// Un chemin sous ce dossier, vérifié avant toute écriture et tout ménage. Un nom peut mener ailleurs : `join` lit « a:b » comme le
/// lecteur A:, et Windows lit NUL comme un appareil. Les noms de cette sorte ne s'essaient qu'en mémoire.
fn under(root: &Path, name: &str) -> PathBuf {
    for part in name.split(['/', '\\']) {
        let stem = part.split('.').next().unwrap().trim_end().to_uppercase();
        let device =
            ["", "CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) && !part.starts_with(".ecriture-");
        let odd = part.contains(':') || part.ends_with(['.', ' ']);
        assert!(!device && !odd, "un nom qui mène hors du dossier d'essai");
    }
    let path = root.join(name);
    assert!(path.starts_with(root) && path != root);
    path
}

/// Un nuage marque ses dossiers : épinglé, libéré, ou point d'analyse. Ceux du dessus comptent aussi.
fn is_synced(place: &Path) -> bool {
    let marks = FILE_ATTRIBUTE_PINNED | FILE_ATTRIBUTE_UNPINNED | FILE_ATTRIBUTE_REPARSE_POINT;
    let place = fs::canonicalize(place).unwrap();
    place.ancestors().any(|folder| attributes(folder) & marks != 0)
}

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "{PREFIX}{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let place = std::env::var_os("KYFTOPO_ESSAI_DISQUE").map_or_else(std::env::temp_dir, PathBuf::from);
        assert!(!is_synced(&place), "dossier synchronisé : en choisir un autre");
        let folder = under(&place, &name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn at(&self, name: &str) -> PathBuf {
        under(&self.0, name)
    }

    fn file(&self, name: &str, content: &str) -> PathBuf {
        let path = self.at(name);
        fs::write(&path, content).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Un chemin entier, et un nom à nous : rien d'autre ne s'efface.
        let ours = self.0.file_name().and_then(|name| name.to_str());
        if self.0.is_absolute() && ours.is_some_and(|name| name.starts_with(PREFIX)) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// Règle les droits d'un fichier avec l'outil de Windows, par numéros de groupes : aucun nom de compte.
fn icacls(path: &Path, arguments: &[&str]) {
    let tool = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\icacls.exe");
    let done = Command::new(tool)
        .arg(path)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    assert!(done.status.success(), "icacls");
}

fn attributes(path: &Path) -> u32 {
    fs::metadata(path).unwrap().file_attributes()
}

/// Crée un fichier comme le fait l'écriture sûre : neuf, ouvert à nous seuls, puis habillé.
fn dressed(dress: &Dress, path: &Path) -> bool {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)
        .unwrap();
    dress.put_on(&file, path).unwrap()
}

#[test]
fn les_droits_reserves_sont_recopies() {
    let folder = Folder::new();
    let (old, new) = (folder.file("ancien", "a"), folder.at("neuf"));
    // Tout le monde, et les invités en lecture ; plus rien ne vient du dossier.
    icacls(
        &old,
        &["/inheritance:r", "/grant:r", "*S-1-1-0:F", "*S-1-5-32-546:R"],
    );
    let dress = Dress::of(&old).unwrap();
    assert_ne!(dress.rights.control() & SE_DACL_PROTECTED, 0);
    assert!(dressed(&dress, &new));
    assert_eq!(Dress::of(&new).unwrap(), dress);
}

#[test]
fn les_droits_du_dossier_plus_un_sont_recopies() {
    let folder = Folder::new();
    let (old, new) = (folder.file("ancien", "a"), folder.at("neuf"));
    let plain = Dress::of(&old).unwrap();
    icacls(&old, &["/grant", "*S-1-5-32-546:R"]);
    let dress = Dress::of(&old).unwrap();
    assert_ne!(dress.rights, plain.rights);
    assert!(dressed(&dress, &new));
    let found = Dress::of(&new).unwrap();
    assert_eq!(found.rights, dress.rights);
    // Le lien avec le dossier reste : un changement de ses droits atteindra encore le fichier.
    let tied = SE_DACL_AUTO_INHERITED | SE_DACL_PROTECTED;
    assert_eq!(found.rights.control() & tied, dress.rights.control() & tied);
}

/// Déplacé, un fichier garde les droits de son ancien dossier. Les recalculer l'ouvrirait à d'autres.
#[test]
fn les_droits_venus_d_un_autre_dossier_restent() {
    let folder = Folder::new();
    let private = folder.at("prive");
    fs::create_dir(&private).unwrap();
    icacls(&private, &["/inheritance:r", "/grant:r", "*S-1-1-0:(OI)(CI)F"]);
    fs::write(under(&private, "schema"), "a").unwrap();
    let (old, new) = (folder.at("ancien"), folder.at("neuf"));
    fs::rename(under(&private, "schema"), &old).unwrap();
    let ordinary = Dress::of(&folder.file("ordinaire", "a")).unwrap();
    let dress = Dress::of(&old).unwrap();
    assert_ne!(dress.rights, ordinary.rights);
    assert!(dressed(&dress, &new));
    assert_eq!(Dress::of(&new).unwrap().rights, dress.rights);
}

#[test]
fn l_epinglage_et_cache_suivent_mais_pas_temporaire() {
    let folder = Folder::new();
    let (old, new) = (folder.file("ancien", "a"), folder.at("neuf"));
    let given = FILE_ATTRIBUTE_PINNED | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_TEMPORARY;
    set_attributes(&OpenOptions::new().write(true).open(&old).unwrap(), given).unwrap();
    assert_eq!(attributes(&old) & given, given);
    assert!(dressed(&Dress::of(&old).unwrap(), &new));
    assert_eq!(
        attributes(&new) & given,
        FILE_ATTRIBUTE_PINNED | FILE_ATTRIBUTE_HIDDEN
    );
}

/// « Archive » dit aux sauvegardes qu'un fichier a changé.
#[test]
fn archive_reste_au_fichier_neuf() {
    let folder = Folder::new();
    for given in [0, FILE_ATTRIBUTE_PINNED, FILE_ATTRIBUTE_NOT_CONTENT_INDEXED] {
        let (old, new) = (folder.file("ancien", "a"), folder.at("neuf"));
        set_attributes(&OpenOptions::new().write(true).open(&old).unwrap(), given).unwrap();
        assert!(dressed(&Dress::of(&old).unwrap(), &new));
        assert_eq!(
            attributes(&new) & (KEPT | FILE_ATTRIBUTE_ARCHIVE),
            given | FILE_ATTRIBUTE_ARCHIVE
        );
        fs::remove_file(&new).unwrap();
    }
}

/// Dans un dossier épinglé, un fichier neuf naît épinglé. Celui qu'il remplace ne l'était peut-être pas.
#[test]
fn l_epinglage_du_dossier_ne_gagne_pas_le_fichier() {
    let folder = Folder::new();
    let dress = Dress::of(&folder.file("ancien", "a")).unwrap();
    let new = folder.file("neuf", "");
    let file = OpenOptions::new().write(true).open(&new).unwrap();
    set_attributes(&file, FILE_ATTRIBUTE_PINNED).unwrap();
    assert!(dress.put_on(&file, &new).unwrap());
    assert_eq!(attributes(&new) & FILE_ATTRIBUTE_PINNED, 0);
}

#[test]
fn la_marque_venu_d_internet_est_recopiee() {
    let folder = Folder::new();
    let (old, new) = (folder.file("ancien", "a"), folder.at("neuf"));
    assert_eq!(read_zone(&old), None);
    write_zone(&old, b"[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    assert!(dressed(&Dress::of(&old).unwrap(), &new));
    assert_eq!(read_zone(&new).unwrap(), b"[ZoneTransfer]\r\nZoneId=3\r\n");
    assert_eq!(fs::read(&new).unwrap(), b"");
}

#[test]
fn lecture_seule_se_dit() {
    let folder = Folder::new();
    let old = folder.file("ancien", "a");
    assert!(!Dress::of(&old).unwrap().read_only());
    let file = OpenOptions::new().write(true).open(&old).unwrap();
    set_attributes(&file, FILE_ATTRIBUTE_READONLY).unwrap();
    assert!(Dress::of(&old).unwrap().read_only());
    set_attributes(&file, 0).unwrap();
}

#[test]
fn un_fichier_tenu_se_voit_avant_d_ecrire() {
    let folder = Folder::new();
    let old = folder.file("ancien", "a");
    let holder = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&old)
        .unwrap();
    let error = Dress::of(&old).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
    drop(holder);
    assert!(Dress::of(&old).is_ok());
}

#[test]
fn deplacer_sans_remplacer_laisse_l_ancien() {
    let folder = Folder::new();
    let (from, to) = (folder.file("de", "neuf"), folder.file("vers", "ancien"));
    let error = place_file(&from, &to).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(ERROR_ALREADY_EXISTS as i32));
    assert_eq!(fs::read(&to).unwrap(), b"ancien");
    assert_eq!(fs::read(&from).unwrap(), b"neuf");
    replace_file(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"neuf");
    assert!(!from.exists());
}

/// C'est ce qui ferme la porte entre la comparaison et le remplacement : on tient l'ancien fichier, interdit d'écriture, et on
/// le remplace pendant ce temps.
#[test]
fn un_fichier_tenu_par_nous_se_remplace_et_personne_n_y_ecrit() {
    let folder = Folder::new();
    let (from, to) = (folder.file("de", "neuf"), folder.file("vers", "ancien"));
    let mut held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .open(&to)
        .unwrap();
    let error = OpenOptions::new().write(true).open(&to).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
    replace_file(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"neuf");
    let mut old = String::new();
    held.read_to_string(&mut old).unwrap();
    assert_eq!(old, "ancien");
}

#[test]
fn un_zero_dans_un_chemin_est_refuse() {
    let error = replace_file(Path::new("a\0b"), Path::new("c")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

/// Le repli, pour un disque qui ne connaît pas l'autre façon.
#[test]
fn le_repli_remplace_aussi() {
    let folder = Folder::new();
    let (from, to) = (folder.file("de", "neuf"), folder.file("vers", "ancien"));
    replace_closed_file(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"neuf");
    assert!(!from.exists());
}

#[test]
fn un_chemin_long_se_remplace() {
    let folder = Folder::new();
    let mut deep = fs::canonicalize(&folder.0).unwrap();
    for _ in 0..3 {
        deep = under(&deep, &"d".repeat(100));
        fs::create_dir(&deep).unwrap();
    }
    let (from, to) = (under(&deep, "de"), under(&deep, "vers"));
    fs::write(&from, "neuf").unwrap();
    fs::write(&to, "ancien").unwrap();
    assert!(Dress::of(&to).is_ok());
    replace_file(&from, &to).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"neuf");
}

/// Interdire d'écrire se voit, et ne se confond ni avec « tenu » ni avec « lecture seule ».
#[test]
fn le_droit_d_ecrire_se_demande() {
    let folder = Folder::new();
    let path = folder.file("ancien", "a");
    let guard = |path: &Path| {
        OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .open(path)
            .unwrap()
    };
    let before = fs::metadata(&path).unwrap().modified().unwrap();
    // Tenu contre l'écriture : le droit est là.
    let held = guard(&path);
    assert!(Dress::of(&path).is_ok());
    drop(held);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
    icacls(&path, &["/deny", "*S-1-1-0:(WD,AD)"]);
    let _held = guard(&path);
    let error = Dress::of(&path).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32));
}

/// Aucun fichier n'est chiffré ici : Windows créerait un certificat sur le poste. L'appel est seulement lu sur un fichier ordinaire.
#[test]
fn un_fichier_chiffre_pour_d_autres_se_dit() {
    const NOT_ENCRYPTED: i32 = 6007;
    let folder = Folder::new();
    let path = folder.file("ancien", "a");
    for path in [path.clone(), fs::canonicalize(&path).unwrap()] {
        assert_eq!(
            certificates(&path).unwrap_err().raw_os_error(),
            Some(NOT_ENCRYPTED)
        );
    }
    let plain = Dress::of(&path).unwrap();
    assert!(!plain.encrypted() && !plain.shared());
    for (certificates, shared) in [(Some(1), false), (Some(2), true), (Some(0), true), (None, true)] {
        let dress = Dress {
            attributes: plain.attributes | FILE_ATTRIBUTE_ENCRYPTED,
            certificates,
            ..plain.clone()
        };
        assert!(dress.encrypted());
        assert_eq!(dress.shared(), shared, "{certificates:?}");
        // Un remplaçant resté en clair ne passe pas.
        let new = folder.at("neuf");
        assert!(!dressed(&dress, &new));
        fs::remove_file(&new).unwrap();
    }
}

#[test]
fn un_fichier_a_la_meme_identite_par_ses_deux_noms() {
    let folder = Folder::new();
    let (one, other) = (folder.file("un", "a"), folder.file("autre", "a"));
    let second = folder.at("second");
    fs::hard_link(&one, &second).unwrap();
    assert_eq!(file_identity(&one).unwrap(), file_identity(&second).unwrap());
    assert_ne!(file_identity(&one).unwrap(), file_identity(&other).unwrap());
    assert!(file_identity(&folder.at("absent")).is_err());
}

#[test]
fn ce_disque_sait_remplacer_un_fichier_ouvert() {
    let folder = Folder::new();
    assert!(knows_open_rename(&File::open(folder.file("a", "a")).unwrap()));
}

/// Rien n'est ouvert ici : seulement le texte donné à Windows.
#[test]
fn un_chemin_recoit_le_prefixe_des_chemins_longs() {
    for (path, expected) in [
        (r"C:\a\b", r"\\?\C:\a\b"),
        ("C:/a/b", r"\\?\C:\a\b"),
        (r"\\serveur\partage\b", r"\\?\UNC\serveur\partage\b"),
        (r"\\?\C:\a\b", r"\\?\C:\a\b"),
        (r"\\?\UNC\serveur\partage\b", r"\\?\UNC\serveur\partage\b"),
    ] {
        let found = wide(Path::new(path)).unwrap();
        assert_eq!(
            String::from_utf16_lossy(&found),
            format!("{expected}\0"),
            "{path}"
        );
    }
}

/// « Tenu » ne prouve rien, et une ouverture réussie ne l'emporte pas sur la liste d'accès.
#[test]
fn sans_preuve_le_droit_d_ecrire_ne_se_suppose_pas() {
    let code = |code: u32| io::Error::from_raw_os_error(code as i32);
    let told = |asked, listed| proof(asked, listed).map_err(|error| error.raw_os_error().unwrap() as u32);
    for listed in [None, Some(true)] {
        assert_eq!(told(Ok(()), listed), Ok(true));
    }
    assert_eq!(told(Err(code(ERROR_SHARING_VIOLATION)), Some(true)), Ok(true));
    assert_eq!(told(Err(code(ERROR_SHARING_VIOLATION)), None), Ok(false));
    // Un filtre ou un privilège a répondu avant la liste, ou malgré elle.
    for asked in [Ok(()), Err(code(ERROR_SHARING_VIOLATION))] {
        assert_eq!(told(asked, Some(false)), Err(ERROR_ACCESS_DENIED));
    }
    for listed in [None, Some(true), Some(false)] {
        assert_eq!(
            told(Err(code(ERROR_ACCESS_DENIED)), listed),
            Err(ERROR_ACCESS_DENIED)
        );
    }
}

/// Les deux formes d'interdiction que les essais posent.
const FORBIDDEN: [&[&str]; 2] = [
    &["/inheritance:r", "/grant:r", "*S-1-1-0:R"],
    &["/deny", "*S-1-1-0:(WD,AD)"],
];

/// La liste se juge sans ouvrir le fichier en écriture, donc même s'il est tenu.
#[test]
fn la_liste_d_acces_se_juge_seule() {
    let folder = Folder::new();
    let look = |path: &Path| {
        let file = OpenOptions::new()
            .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
            .open(path)
            .unwrap();
        allowed(&file)
    };
    assert_eq!(look(&folder.file("ordinaire", "a")), Some(true));
    for (name, arguments) in ["lecture", "refus"].iter().zip(FORBIDDEN) {
        let path = folder.file(name, "a");
        icacls(&path, arguments);
        let _held = OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        assert_eq!(look(&path), Some(false), "{name}");
    }
}

/// À lancer là où un droit semble contourné, et à lire : rien n'y est exigé, sauf le verdict final de `Dress::of`.
/// `cargo test -p kyf_windows --release --locked -- --ignored --nocapture diagnostic_du_droit_d_ecrire`
#[test]
#[ignore = "à la demande : il imprime ce que répond cette machine"]
fn diagnostic_du_droit_d_ecrire() {
    const BACKUP: u32 = windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
    let show = |name: &str, arguments: &[&std::ffi::OsStr]| {
        let tool = Path::new(&std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join(name);
        let done = Command::new(tool)
            .args(arguments)
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match done {
            Ok(done) => String::from_utf8_lossy(&done.stdout).trim().to_owned(),
            Err(error) => error.to_string(),
        }
    };
    let code = |asked: io::Result<File>| asked.map_or_else(|error| error.raw_os_error().unwrap_or(-1), |_| 0);
    println!("== jeton\n{}", show("whoami.exe", &["/priv".as_ref()]));
    let groups = show("whoami.exe", &["/groups".as_ref()]);
    for line in groups
        .lines()
        .filter(|line| line.contains("S-1-5-32-544") || line.contains("S-1-16-"))
    {
        println!("{line}");
    }
    println!(
        "== filtres (administrateur seulement)\n{}",
        show("fltmc.exe", &[])
    );
    let mut wrong = Vec::new();
    for (form, arguments) in
        ["ordinaire", "lecture", "refus"]
            .iter()
            .zip([&[][..], FORBIDDEN[0], FORBIDDEN[1]])
    {
        for held in ["libre", "lecteur poli", "lecteur sans partage"] {
            let folder = Folder::new();
            let path = folder.file("schema", "a");
            if !arguments.is_empty() {
                icacls(&path, arguments);
            }
            let shown = show("icacls.exe", &[path.as_os_str()]).replace(path.to_str().unwrap(), "");
            let share = if held == "lecteur poli" {
                FILE_SHARE_READ | FILE_SHARE_DELETE
            } else {
                0
            };
            let holder = (held != "libre").then(|| {
                OpenOptions::new()
                    .read(true)
                    .share_mode(share)
                    .open(&path)
                    .unwrap()
            });
            println!("== {form}, {held}\n{shown}");
            let look = OpenOptions::new()
                .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
                .open(&path)
                .unwrap();
            println!("local {}, liste {:?}", is_local(&look), allowed(&look));
            for (name, access, flags) in [
                ("écrire", FILE_WRITE_DATA, 0),
                ("ajouter", FILE_APPEND_DATA, 0),
                ("les deux", WRITE, 0),
                ("les deux, sauvegarde", WRITE, BACKUP),
                ("supprimer", DELETE, 0),
            ] {
                // Une réponse passagère se verrait au compte.
                let mut codes = std::collections::BTreeMap::new();
                for _ in 0..200 {
                    let asked = OpenOptions::new()
                        .access_mode(access)
                        .custom_flags(flags)
                        .open(&path);
                    *codes.entry(code(asked)).or_insert(0) += 1;
                }
                println!("{name} : code -> fois {codes:?}");
            }
            drop(holder);
            let told = Dress::of(&path).map(|dress| dress.proven());
            println!("Dress::of, rendu : {told:?}");
            if told.is_ok() != arguments.is_empty() {
                wrong.push(format!("{form}, {held}"));
            }
        }
    }
    // Le code rendu, ce que dit la liste, et si le fichier passe.
    type Seen = (i32, Option<bool>, bool);
    // Puis des fichiers neufs, jugés aussitôt, à huit à la fois : une réponse passagère n'arrive peut-être que là. « Ancien contrôle » :
    // 0 ou 32 y valait permission.
    for (form, arguments) in ["lecture", "refus"].iter().zip(FORBIDDEN) {
        let look = || {
            let folder = Folder::new();
            let mut seen = Vec::new();
            for turn in 0..25 {
                let path = folder.file(&format!("schema-{turn}"), "a");
                icacls(&path, arguments);
                for _ in 0..20 {
                    let asked = code(OpenOptions::new().access_mode(WRITE).open(&path));
                    let listed = allowed(&OpenOptions::new().access_mode(READ_CONTROL).open(&path).unwrap());
                    if (asked, listed) != (5, Some(false)) {
                        let shown =
                            show("icacls.exe", &[path.as_os_str()]).replace(path.to_str().unwrap(), "");
                        println!("!! {form} : code {asked}, liste {listed:?}\n{shown}");
                    }
                    seen.push((asked, listed, Dress::of(&path).is_ok()));
                }
            }
            seen
        };
        let seen: Vec<Seen> = std::thread::scope(|scope| {
            let all: Vec<_> = (0..8).map(|_| scope.spawn(look)).collect();
            all.into_iter().flat_map(|one| one.join().unwrap()).collect()
        });
        let count = |test: &dyn Fn(&Seen) -> bool| seen.iter().filter(|one| test(one)).count();
        println!(
            "== {form}, 200 fichiers neufs, {} questions : ouvert {}, tenu {}, liste qui permet {}, liste inconnue {}",
            seen.len(),
            count(&|one| one.0 == 0),
            count(&|one| one.0 == 32),
            count(&|one| one.1 == Some(true)),
            count(&|one| one.1.is_none()),
        );
        println!(
            "ancien contrôle trompé : {}",
            count(&|one| matches!(one.0, 0 | 32))
        );
        if count(&|one| one.2) > 0 {
            wrong.push(format!("{form}, fichiers neufs"));
        }
    }
    assert!(wrong.is_empty(), "le droit est mal jugé : {wrong:?}");
}
