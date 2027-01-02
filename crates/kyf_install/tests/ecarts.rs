//! La comparaison du registre des deux essais qui installent pour de vrai : elle met de côté ce que Windows installe pendant ce temps, et
//! voit toujours ce que kyfTopo laisserait. `paquets.txt` : des lignes d'un vrai contrôle chez GitHub, le 2 janvier 2027.
#![cfg(test)]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "des essais, et ce qui les aide : s'arrêter est leur façon d'échouer"
)]

#[path = "vrai_poste/ecart.rs"]
mod ecart;

use ecart::{Gap, packages, unread};
use std::collections::BTreeSet;

const ADDED: &str = include_str!("vrai_poste/paquets.txt");
const CLASSES: &str = r"HKEY_CURRENT_USER\Software\Classes\";
const HUB: &str = "Microsoft.WindowsFeedbackHub_1.2512.16303.0_x64__8wekyb3d8bbwe";
/// La classe de ce paquet pour les fichiers `.fh`.
const HUB_CLASS: &str = "AppXtmyvd154r75whynphdjyax5d711yvn0s";

type Lines = BTreeSet<String>;

fn added() -> Lines {
    ADDED.lines().map(str::to_owned).collect()
}

fn before() -> Lines {
    let known = [
        r"HKEY_CURRENT_USER\Software\Classes\.txt\OpenWithProgids",
        r"HKEY_CURRENT_USER\Software\Classes\Extensions\ContractId\Windows.Launch\PackageId\Microsoft.Ancien_1.0.0.0_x64__8wekyb3d8bbwe",
        r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Uninstall",
    ];
    known.map(str::to_owned).into()
}

fn gap(more: &[&str]) -> Gap {
    let (before, mut found) = (before(), added());
    found.extend(before.iter().cloned());
    found.extend(more.iter().map(|line| (*line).to_owned()));
    Gap::new(&found, &before, &packages(&before), &found)
}

fn class(rest: &str) -> String {
    format!("{CLASSES}{rest}")
}

#[test]
fn les_paquets_de_windows_se_disent_en_une_ligne() {
    let gap = gap(&[]);
    assert!(gap.is_empty(), "{gap}");
    let said = gap.brought_by_windows().unwrap();
    let count = added().len();
    assert_eq!(
        said,
        format!(
            "venu de Windows : Microsoft.Windows.NarratorQuickStart_10.0.26100.1_neutral_neutral_8wekyb3d8bbwe, {HUB}, \
             MicrosoftCorporationII.WindowsSubsystemForLinux_3.0.5.0_x64__8wekyb3d8bbwe ({count} lignes)"
        )
    );
    // Rien de neuf, rien à dire.
    let same = Gap::new(&before(), &before(), &BTreeSet::new(), &before());
    assert!(same.is_empty() && same.brought_by_windows().is_none());
}

/// Chaque reste, seul au milieu des lignes de Windows, se voit, et lui seul.
#[test]
fn un_reste_de_kyftopo_se_voit_au_milieu_des_paquets() {
    let command = r#"REG_SZ    "C:\Users\essai\AppData\Local\Programs\kyfTopo\kyftopo.exe" "%1""#;
    for left in [
        class(".drawio"),
        class(r".drawio\OpenWithProgids"),
        class(r".drawio\OpenWithProgids :: kyfTopo.Schema.1    REG_NONE"),
        // À un paquet, mais dans une classe où passe kyfTopo.
        class(&format!(r".drawio\OpenWithProgids :: {HUB_CLASS}    REG_NONE")),
        class(&format!(r".VSDX\OpenWithProgids :: {HUB_CLASS}    REG_NONE")),
        class(r".vsdx :: (Default)    REG_SZ    autre"),
        class(".kyftopo"),
        class("kyfTopo.Schema.1"),
        class(r"KYFTOPO.SCHEMA.1\shell\open\command"),
        class("Applications"),
        class(r"Applications\autre.exe"),
        class(&format!(r"Applications\{HUB}")),
        class(&format!(
            r"Applications\kyftopo.exe\shell\open\command :: (Default)    {command}"
        )),
        // Dans une classe de paquet.
        class(r".fh\OpenWithProgids :: kyfTopo.Schema.1    REG_NONE"),
        class(&format!(
            r"{HUB_CLASS}\Shell\open\command :: (Default)    {command}"
        )),
        class(&format!(
            r"{HUB_CLASS}\DefaultIcon :: Autre    REG_SZ    D:\Outils\desinstaller.exe"
        )),
        class(&format!(
            r"feedback-hub\shell\open\command :: (Default)    {command}"
        )),
        class(&format!(
            r"Extensions\ContractId\Windows.File\PackageId\{HUB}\ActivatableClassId\App :: Icon    {command}"
        )),
        // Ailleurs que dans les classes.
        r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Uninstall\kyfTopo".to_owned(),
        r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Uninstall\Autre".to_owned(),
        r"App Paths :: HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\App Paths\kyftopo.exe"
            .to_owned(),
        r"C:\Users\essai\AppData\Local\Programs\kyfTopo (0)".to_owned(),
        r"C:\Users\essai\AppData\Local\Programs\kyfTopo-retrait-0123.exe (10)".to_owned(),
    ] {
        let gap = gap(&[&left]);
        assert_eq!(gap.more, std::slice::from_ref(&left));
        assert!(!gap.is_empty() && gap.brought_by_windows().is_some(), "{left}");
    }
}

/// Ce qui ne se rattache à aucun paquet arrivé pendant l'essai reste un échec.
#[test]
fn un_ajout_inexplique_reste_un_echec() {
    let old = "Microsoft.Ancien_1.0.0.0_x64__8wekyb3d8bbwe";
    let unknown = "AppX0123456789abcdefghjkmnpqrstvwxyz";
    for left in [
        class("Outil.1"),
        class(r".xyz\OpenWithProgids :: Outil.1    REG_NONE"),
        class(r".fh :: (Default)    REG_SZ    Outil.1"),
        class(unknown),
        class(&format!(r".xyz\OpenWithProgids :: {unknown}    REG_NONE")),
        // Un paquet déjà là, ou un nom qui n'en est pas un.
        class(&format!(r"{unknown}\Shell\open :: PackageId    REG_SZ    {old}")),
        class(&format!(r"Extensions\ContractId\Windows.File\PackageId\{old}")),
        class(r"Extensions\ContractId\Windows.File\PackageId\Outil"),
        // Une adresse que personne n'annonce, puis ce qu'une adresse annoncée n'a pas à contenir.
        class("outil :: URL Protocol    REG_SZ"),
        class(r"feedback-hub\shell\open\command :: (Default)    REG_SZ    outil"),
        // Une classe de paquet qui mène ailleurs.
        class(&format!(
            r"{HUB_CLASS}\Shell\open\command :: (Default)    REG_SZ    C:\Outils\outil.bat"
        )),
        class(&format!(
            r"{HUB_CLASS}\DefaultIcon :: Autre    REG_SZ    C:\Program Files\WindowsApps\{HUB}\..\..\Outils\outil.png"
        )),
        // Hors des classes, même si la ligne cite un paquet.
        format!(
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run :: Outil    REG_SZ    {HUB}"
        ),
    ] {
        assert_eq!(gap(&[&left]).more, std::slice::from_ref(&left));
    }
    // Une classe qui mène à un nouveau paquet et à un ancien n'est plus à lui seul : tout ce qui y est reste.
    let mixed = class(&format!(
        r"{HUB_CLASS}\Shell\edit :: PackageId    REG_SZ    {old}"
    ));
    let gap = gap(&[&mixed]);
    assert!(gap.more.contains(&mixed) && gap.more.len() > 10, "{gap}");
}

#[test]
fn ce_qui_manque_ne_s_excuse_jamais() {
    let mut before = before();
    let gone = class(&format!(r"Extensions\ContractId\Windows.File\PackageId\{HUB}"));
    let mut found = added();
    found.extend(before.iter().cloned());
    found.remove(&gone);
    before.insert(gone.clone());
    let gap = Gap::new(&found, &before, &BTreeSet::new(), &found);
    assert_eq!(gap.less, [gone]);
    assert!(!gap.is_empty());
}

/// Ce qu'a montré un contrôle chez GitHub le 2 janvier 2027 : Windows installait ses paquets, et tout ce qui suit `Local Settings` manquait
/// au relevé, dans l'ordre du registre. La lecture s'était très probablement arrêtée là.
#[test]
fn un_releve_lu_a_moitie_se_reconnait() {
    let names = [
        "Extensions",
        "insiderhub",
        "Local Settings",
        "microsoft-edge-holographic",
        "ms-appinstaller",
        "ms-xbl-3d8b930f",
        "NotificationData",
        "PackagedCom",
        "windowsdefender",
    ];
    let direct: String = names.iter().map(|name| format!("{}\r\n", class(name))).collect();
    let read = |names: &[&str]| -> String {
        let lines = names.iter().map(|name| {
            let key = class(name);
            format!("{key}\r\n    URL Protocol    REG_SZ    \r\n\r\n{key}\\Dedans\r\n\r\n")
        });
        lines.collect()
    };
    let alone = |key: &str| format!("\r\n{key}\r\n    URL Protocol    REG_SZ    \r\n");
    assert_eq!(unread(&direct, &read(&names), alone), [""; 0]);
    let mut expected: Vec<_> = names[3..].iter().map(|name| class(name)).collect();
    expected.sort();
    assert_eq!(unread(&direct, &read(&names[..3]), alone), expected);
    // Une seule sautée, une clé du même nom plus bas, ou rien de lu du tout.
    let but_one = [&names[..4], &names[5..]].concat();
    let below = read(&but_one) + &class(r"Extensions\ms-appinstaller");
    assert_eq!(unread(&direct, &below, alone), [class("ms-appinstaller")]);
    assert_eq!(unread(&direct, "", alone).len(), names.len());
    // Partie depuis, ou vide : `reg query` ne dit rien d'elle, ou seulement son nom.
    for said in [String::new, || format!("\r\n{}\r\n", class("ms-appinstaller"))] {
        assert_eq!(unread(&direct, &read(&but_one), |_| said()), [""; 0]);
    }
    // Une partie du registre qui n'existe pas.
    assert_eq!(unread("", "", alone), [""; 0]);
}

/// Un relevé pris au milieu d'une installation de Windows : le paquet de cette classe n'est pas encore écrit.
#[test]
fn un_releve_pris_trop_tot_s_explique_par_la_suite() {
    let early: Lines = added()
        .into_iter()
        .filter(|line| line.contains(HUB_CLASS) && !line.contains(HUB))
        .collect();
    let (none, start) = (Lines::new(), BTreeSet::new());
    let gap = Gap::new(&early, &none, &start, &early);
    assert!(!gap.is_empty() && gap.may_settle());
    assert!(Gap::new(&early, &none, &start, &added()).is_empty());
    // La suite n'excuse pas un reste, et on ne l'attend pas.
    let mut early = early;
    early.insert(class(".drawio"));
    assert!(!Gap::new(&early, &none, &start, &early).may_settle());
    assert_eq!(Gap::new(&early, &none, &start, &added()).more, [class(".drawio")]);
}

#[test]
fn un_long_ecart_s_arrete_a_quarante_lignes_les_notres_d_abord() {
    let all: Lines = (0..100).map(|rank| class(&format!("Autre.{rank}"))).collect();
    let found: Lines = all.iter().cloned().chain([class("kyfTopo.Schema.1")]).collect();
    let none = Lines::new();
    let said = Gap::new(&found, &none, &BTreeSet::new(), &found).to_string();
    let lines: Vec<_> = said.lines().collect();
    assert_eq!(lines[0], "en plus : 101");
    assert_eq!(lines[1].trim(), class("kyfTopo.Schema.1"));
    assert_eq!(lines[41].trim(), "… et 61 de plus");
    assert_eq!(lines[42..], ["en moins : 0"]);
}
