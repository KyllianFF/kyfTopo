//! Ce qui distingue deux relevés d'un vrai Windows (`releve`). Windows installe parfois ses propres paquets du Store pendant l'essai, et
//! chacun écrit des centaines de lignes dans `Software\Classes`. Celles-là, et elles seules, se mettent de côté. Ce que kyfTopo peut écrire
//! ne s'excuse jamais, même mêlé à un paquet.

use kyf_install::REGISTRY_KEYS;
use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};

const CLASSES: &str = r"HKEY_CURRENT_USER\Software\Classes\";
/// Les lignes qui se montrent, au plus.
const SHOWN: usize = 40;

type Lines = BTreeSet<String>;

pub struct Gap {
    /// Ce qui est en plus et que rien n'explique. Ce qui est à kyfTopo d'abord.
    pub more: Vec<String>,
    pub less: Vec<String>,
    /// Combien de lignes viennent des paquets arrivés pendant l'essai, et lesquels.
    explained: usize,
    packages: BTreeSet<String>,
}

impl Gap {
    /// `start` : les paquets déjà là au début de l'essai. `seen` : où se lit ce que les nouveaux ont écrit. C'est `found`, ou un relevé plus
    /// récent : Windows met quelques secondes à en installer un. Seules les lignes de `found` sont jugées.
    pub fn new(found: &Lines, expected: &Lines, start: &BTreeSet<String>, seen: &Lines) -> Self {
        let links = Links::new(seen, start);
        let all: Vec<&String> = found.difference(expected).collect();
        let linked: Vec<&str> = all
            .iter()
            .map(|line| line.as_str())
            .filter(|line| links.explains(line))
            .collect();
        // Une clé qui en contient une autre : elle est née avec elle.
        let holds = |line: &str| {
            let is_below = |below: &str| {
                below
                    .strip_prefix(line)
                    .is_some_and(|rest| rest.starts_with('\\') || rest.starts_with(" :: "))
            };
            line.starts_with(CLASSES)
                && !line.contains(" :: ")
                && !is_ours(line)
                && linked.iter().any(|below| is_below(below))
        };
        let (explained, mut more): (Vec<_>, Vec<_>) = all
            .iter()
            .map(|line| (*line).clone())
            .partition(|line| linked.contains(&line.as_str()) || holds(line));
        more.sort_by_key(|line| !is_ours(line));
        Self {
            more,
            less: expected.difference(found).cloned().collect(),
            explained: explained.len(),
            packages: links.packages,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.more.is_empty() && self.less.is_empty()
    }

    /// Vrai si la suite d'une installation de Windows peut encore expliquer ce qui reste.
    pub fn may_settle(&self) -> bool {
        let may = |line: &String| line.starts_with(CLASSES) && !is_ours(line);
        !self.more.is_empty() && self.more.iter().all(may)
    }

    /// Ce qui a été mis de côté, en une ligne.
    pub fn brought_by_windows(&self) -> Option<String> {
        let names: Vec<_> = self.packages.iter().map(String::as_str).collect();
        (self.explained > 0).then(|| {
            format!(
                "venu de Windows : {} ({} lignes)",
                names.join(", "),
                self.explained
            )
        })
    }
}

impl Display for Gap {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        for (name, lines) in [("en plus", &self.more), ("en moins", &self.less)] {
            writeln!(out, "{name} : {}", lines.len())?;
            for line in lines.iter().take(SHOWN) {
                writeln!(out, "    {line}")?;
            }
            if let Some(left) = lines.len().checked_sub(SHOWN).filter(|left| *left > 0) {
                writeln!(out, "    … et {left} de plus")?;
            }
        }
        Ok(())
    }
}

/// Vrai pour tout ce que l'installateur peut écrire : ce qui nomme kyfTopo, son dossier ou son désinstallateur, et toute la classe où passe
/// une de ses clés (`.drawio`, `Applications`…), même si la ligne parle d'un paquet.
fn is_ours(line: &str) -> bool {
    let line = line.to_lowercase();
    let key = line.split(" :: ").next().unwrap_or_default();
    let is_in = |class: &str| {
        key.strip_prefix(&CLASSES.to_lowercase())
            .is_some_and(|rest| rest.split('\\').next() == Some(class))
    };
    let mut classes = REGISTRY_KEYS
        .iter()
        .filter_map(|key| key.strip_prefix(r"Software\Classes\")?.split('\\').next());
    line.contains("kyftopo")
        || line.contains("desinstaller")
        || classes.any(|class| is_in(&class.to_lowercase()))
}

/// Les paquets dont Windows connaît une extension, par leur nom entier.
pub fn packages(lines: &Lines) -> BTreeSet<String> {
    let of = |line: &String| {
        let rest = line
            .strip_prefix(CLASSES)?
            .strip_prefix(r"Extensions\ContractId\")?;
        let mut parts = rest.split(" :: ").next()?.split('\\').skip(1);
        let name = parts
            .next()
            .filter(|part| *part == "PackageId")
            .and(parts.next())?;
        family(name).map(|_| name.to_owned())
    };
    lines.iter().filter_map(of).collect()
}

/// Le nom d'un paquet sans sa version, comme Windows l'écrit : `Nom_8wekyb3d8bbwe`. `None` : ce n'est pas le nom entier d'un paquet.
fn family(name: &str) -> Option<String> {
    let parts: Vec<_> = name.split('_').collect();
    let [name, version, _, _, publisher] = parts[..] else {
        return None;
    };
    let is_version =
        version.split('.').count() == 4 && version.split('.').all(|part| part.parse::<u32>().is_ok());
    let is_publisher = publisher.len() == 13
        && publisher
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    (is_version && is_publisher && !name.is_empty()).then(|| format!("{name}_{publisher}"))
}

/// Les clés que `reg query /s` a laissées de côté dans `deep`, alors que `direct`, lu juste avant sans `/s`, les nomme. Si Windows y change une clé
/// pendant qu'il lit, il peut s'arrêter là, et tout ce qui suit semble retiré. `alone` lit une seule de ces clés : vide ou partie depuis, elle
/// ne compte pas.
pub fn unread(direct: &str, deep: &str, alone: impl Fn(&str) -> String) -> Vec<String> {
    let keys = |text: &str| -> Lines {
        let keys = text.lines().filter(|line| line.starts_with("HKEY_"));
        keys.map(|line| line.trim_end().to_owned()).collect()
    };
    let has_content = |key: &String| {
        alone(key)
            .lines()
            .any(|line| !line.trim().is_empty() && line.trim_end() != key)
    };
    keys(direct)
        .difference(&keys(deep))
        .filter(|key| has_content(key))
        .cloned()
        .collect()
}

/// Une ligne de `reg query`, sous `Software\Classes` : sa clé, puis le nom et le contenu d'une valeur.
struct Line<'a> {
    key: Vec<&'a str>,
    value: Option<(&'a str, &'a str)>,
}

fn read(line: &str) -> Option<Line<'_>> {
    let rest = line.strip_prefix(CLASSES)?;
    let (key, value) = rest
        .split_once(" :: ")
        .map_or((rest, None), |(key, value)| (key, Some(value)));
    let value = value.map(|value| {
        let (name, rest) = value.split_once("    ").unwrap_or((value, ""));
        (name, rest.split_once("    ").map_or("", |(_, data)| data))
    });
    Some(Line {
        key: key.split('\\').collect(),
        value,
    })
}

/// Ce que les paquets arrivés pendant l'essai ont apporté.
struct Links<'a> {
    packages: BTreeSet<String>,
    /// Les classes `AppX…` qui ne mènent qu'à eux.
    classes: BTreeSet<&'a str>,
    /// Les adresses qu'ils ouvrent, comme `feedback-hub:`.
    schemes: BTreeSet<&'a str>,
}

impl<'a> Links<'a> {
    fn new(seen: &'a Lines, start: &BTreeSet<String>) -> Self {
        let packages: BTreeSet<_> = packages(seen).difference(start).cloned().collect();
        let families: BTreeSet<_> = packages.iter().filter_map(|name| family(name)).collect();
        let (mut classes, mut strangers, mut schemes) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for Line { key, value } in seen.iter().filter_map(|line| read(line)) {
            let Some((name, data)) = value else { continue };
            match (key[0], name) {
                (class, "PackageId") if class.starts_with("AppX") => {
                    let all = if packages.contains(data) {
                        &mut classes
                    } else {
                        &mut strangers
                    };
                    all.insert(class);
                }
                (class, "AppUserModelID") if class.starts_with("AppX") => {
                    let family = data.split('!').next().unwrap_or_default();
                    if !families.contains(family) {
                        strangers.insert(class);
                    }
                }
                ("Extensions", "Name")
                    if key.get(2) == Some(&"Windows.Protocol")
                        && key.get(4).is_some_and(|package| packages.contains(*package)) =>
                {
                    schemes.insert(data);
                }
                _ => {}
            }
        }
        classes.retain(|class| !strangers.contains(class));
        Self {
            packages,
            classes,
            schemes,
        }
    }

    /// Vrai si cette ligne ne mène qu'à l'un d'eux.
    fn explains(&self, line: &str) -> bool {
        let Some(Line { key, value }) = read(line).filter(|_| !is_ours(line)) else {
            return false;
        };
        if value.is_some_and(|(_, data)| self.leads_away(data)) {
            return false;
        }
        match (&key[..], value) {
            (["Extensions", "ContractId", _, "PackageId", package, ..], _) => {
                self.packages.contains(*package)
            }
            ([class, ..], _) if self.classes.contains(class) => true,
            ([kind, "OpenWithProgids"], Some((class, ""))) => {
                kind.starts_with('.') && self.classes.contains(class)
            }
            ([scheme], Some((name, data))) if self.schemes.contains(scheme) => {
                (name == "URL Protocol" && data.is_empty())
                    || (name.starts_with('(') && data.starts_with("URL:"))
            }
            _ => false,
        }
    }

    /// Vrai si ceci désigne un fichier, ou un programme, hors du dossier de ces paquets.
    fn leads_away(&self, data: &str) -> bool {
        let is_inside =
            |package: &String| data.starts_with(&format!(r"C:\Program Files\WindowsApps\{package}\"));
        let is_path = [r":\", r"%\", r"\\"].iter().any(|mark| data.contains(mark)) || data.contains(".exe");
        is_path && !(self.packages.iter().any(is_inside) && !data.contains(".."))
    }
}
