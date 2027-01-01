//! Ce que disent les étiquettes : leur texte sans mise en forme, puis les adresses, les ports, les VLAN, le support et le débit.
//!
//! Une seule règle : ce qui n'est pas certain n'est pas lu, et reste un texte. Chaque lecture vaut pour une ligne entière.

use core::cell::Cell;
use core::net::{IpAddr, Ipv4Addr};
use kyf_model::{MAX_VLAN_RANGES, Medium, PortMode, PortVlans, Speed, VlanId, VlanList, fold, one_line};

/// Repères remplacés dans une étiquette, au plus.
const MAX_PLACEHOLDERS: usize = 100;
/// Octets d'une étiquette au-delà desquels ses repères restent tels quels : une longue donnée citée cent fois remplirait la mémoire.
const MAX_REPLACED: usize = 64 * 1024;

/// Octets d'une ligne qui parle de VLAN, au plus : assez pour toutes les plages qu'un port peut avoir.
const MAX_VLAN_LINE: usize = 10 * MAX_VLAN_RANGES;

/// Les entités HTML qu'un clavier français peut donner, et celles que draw.io écrit.
const ENTITIES: [(&str, &str); 35] = [
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", " "),
    ("agrave", "à"),
    ("acirc", "â"),
    ("ccedil", "ç"),
    ("eacute", "é"),
    ("egrave", "è"),
    ("ecirc", "ê"),
    ("euml", "ë"),
    ("icirc", "î"),
    ("iuml", "ï"),
    ("ocirc", "ô"),
    ("ugrave", "ù"),
    ("ucirc", "û"),
    ("oelig", "œ"),
    ("Agrave", "À"),
    ("Eacute", "É"),
    ("Egrave", "È"),
    ("laquo", "«"),
    ("raquo", "»"),
    ("lsquo", "‘"),
    ("rsquo", "’"),
    ("ndash", "–"),
    ("mdash", "—"),
    ("middot", "·"),
    ("bull", "•"),
    ("hellip", "…"),
    ("times", "×"),
    ("rarr", "→"),
    ("larr", "←"),
    ("harr", "↔"),
];

/// Les balises qui commencent ou finissent une ligne.
const BREAKS: [&str; 16] = [
    "br",
    "div",
    "p",
    "li",
    "ul",
    "ol",
    "tr",
    "table",
    "hr",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
];

/// Les lignes d'une étiquette, sans balise ni ligne vide. Rien n'y est jamais interprété : ni script, ni image, ni lien.
///
/// `value` donne la donnée que cite un repère. `left` : octets que les repères peuvent encore ajouter, dans tout le fichier. `room` :
/// lignes qu'il peut encore donner, vides comprises, car chacune prend bien plus de place que son texte. À zéro, le fichier est à refuser.
pub fn lines<'a>(
    label: &str,
    is_html: bool,
    value: impl Fn(&str) -> Option<&'a str>,
    left: &Cell<usize>,
    room: &Cell<usize>,
) -> Vec<String> {
    let label = replaced(label, value, left);
    let plain = if is_html { without_tags(&label) } else { label };
    let lines = plain.lines().take_while(|_| {
        room.set(room.get().saturating_sub(1));
        room.get() > 0
    });
    lines.map(one_line).filter(|line| !line.is_empty()).collect()
}

/// Remplace `%nom%` par la donnée de ce nom, comme draw.io.
fn replaced<'a>(label: &str, value: impl Fn(&str) -> Option<&'a str>, left: &Cell<usize>) -> String {
    let mut out = String::new();
    let mut rest = label;
    for _ in 0..MAX_PLACEHOLDERS {
        let Some((before, after)) = rest.split_once('%').filter(|_| out.len() < MAX_REPLACED) else {
            break;
        };
        out.push_str(before);
        match after
            .split_once('%')
            .and_then(|(name, after)| Some((value(name)?, after)))
        {
            Some((text, after)) => {
                left.set(left.get().saturating_sub(text.len()));
                if left.get() == 0 {
                    break;
                }
                out.push_str(text);
                rest = after;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn without_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    // Sans « > » jusqu'à la fin, plus rien n'est une balise : inutile de le chercher à chaque « < ».
    let mut has_end = true;
    while let Some(at) = rest.find(['<', '&', '\n', '\r']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix(['\n', '\r']) {
            // draw.io garde les fins de ligne, même en HTML.
            out.push('\n');
            rest = after;
        } else if let Some(after) = rest.strip_prefix('&') {
            rest = match entity(after) {
                Some((text, after)) => {
                    out.push_str(&text);
                    after
                }
                None => {
                    out.push('&');
                    after
                }
            };
        } else {
            let after = &rest[1..];
            let is_tag = after.starts_with(|one: char| one.is_ascii_alphabetic() || "/!?".contains(one));
            let tag = if is_tag && has_end {
                after.split_once('>')
            } else {
                None
            };
            has_end &= !is_tag || tag.is_some();
            let Some((tag, next)) = tag else {
                out.push('<');
                rest = after;
                continue;
            };
            let name = tag.trim_start_matches('/');
            let name = name.split(|one: char| !one.is_ascii_alphanumeric()).next();
            let name = name.unwrap_or_default().to_ascii_lowercase();
            rest = next;
            if BREAKS.contains(&name.as_str()) {
                out.push('\n');
            } else if name == "td" || name == "th" {
                out.push(' ');
            } else if (name == "style" || name == "script") && !tag.starts_with('/') {
                // Son contenu ne se lit pas : la prochaine balise le ferme.
                rest = rest.find("</").map_or("", |at| &rest[at..]);
            }
        }
    }
    out.push_str(rest);
    out
}

/// L'entité qui suit un `&`, et la suite du texte.
fn entity(text: &str) -> Option<(String, &str)> {
    let end = text.bytes().take(12).position(|byte| byte == b';')?;
    let (name, after) = (text.get(..end)?, text.get(end + 1..)?);
    let known = ENTITIES.iter().find(|(own, _)| *own == name);
    let text = match (known, name.strip_prefix('#')) {
        (Some((_, text)), _) => (*text).to_owned(),
        (None, Some(code)) => {
            let code = match code.strip_prefix(['x', 'X']) {
                Some(code) => u32::from_str_radix(code, 16).ok()?,
                None => code.parse().ok()?,
            };
            char::from_u32(code).filter(|one| *one != '\0')?.to_string()
        }
        (None, None) => return None,
    };
    Some((text, after))
}

/// Ce qui entoure un mot sans en faire partie.
const AROUND: [char; 14] = [
    ' ', '(', ')', '[', ']', '-', '–', '—', ':', ',', ';', '|', '=', '·',
];

/// L'adresse d'une machine, avec ou sans préfixe. `None` pour l'adresse d'un réseau : `10.0.0.0/24` n'est celle de personne.
fn address(word: &str) -> Option<String> {
    let (ip, prefix) = match word.split_once('/') {
        Some((ip, prefix)) => (ip, Some(prefix)),
        None => (word, None),
    };
    let ip: IpAddr = ip.parse().ok()?;
    let bits: u32 = if ip.is_ipv4() { 32 } else { 128 };
    if let Some(prefix) = prefix {
        // `parse` accepte un signe.
        let prefix: u32 = prefix.parse().ok().filter(|_| !prefix.starts_with('+'))?;
        let host = bits.checked_sub(prefix)?;
        let own = match ip {
            IpAddr::V4(ip) => u128::from(ip.to_bits()),
            IpAddr::V6(ip) => ip.to_bits(),
        };
        let mask = 1_u128.checked_shl(host).map_or(u128::MAX, |one| one - 1);
        if host > 1 && own & mask == 0 {
            return None;
        }
    }
    (ip != IpAddr::V4(Ipv4Addr::UNSPECIFIED) && !ip.is_unspecified()).then(|| word.to_owned())
}

/// Sépare une ligne de l'adresse qu'elle porte : « SW-1 (10.0.0.1/24) » donne « SW-1 » et l'adresse. Deux adresses, ou aucune :
/// la ligne reste entière.
pub fn split_address(line: &str) -> (String, Option<String>) {
    let mut found = None;
    let mut others = Vec::new();
    for word in line.split(' ') {
        let bare = word.trim_matches(AROUND);
        // « IP:10.0.0.1 » : une IPv6 se lit d'abord entière.
        let bare = match address(bare) {
            Some(address) => Some(address),
            None => bare.split_once([':', '=']).and_then(|(before, after)| {
                let is_title = ["ip", "ipv4", "ipv6", "mgmt", "@", "@ip"].contains(&fold(before).as_str());
                address(after).filter(|_| is_title)
            }),
        };
        match bare {
            Some(_) if found.is_some() => return (line.to_owned(), None),
            Some(address) => found = Some(address),
            None => others.push(word),
        }
    }
    if found.is_none() {
        return (line.to_owned(), None);
    }
    let rest = others.join(" ");
    let rest = rest.trim_matches(AROUND);
    // « IP : 10.0.0.1 » : le titre ne dit rien de plus que l'adresse.
    let is_title = [
        "ip",
        "ipv4",
        "ipv6",
        "@",
        "@ip",
        "adresse",
        "adresse ip",
        "address",
    ];
    let rest = if is_title.contains(&fold(rest).as_str()) {
        ""
    } else {
        rest
    };
    (rest.to_owned(), found)
}

/// Les débuts d'un nom de port, suivis d'un numéro simple ou à barres : `eth0`, `Gi1/0/24`.
const PORT_STARTS: [&str; 45] = [
    "gigabitethernet",
    "gigabit",
    "gigethernet",
    "gig",
    "gi",
    "ge",
    "tengigabitethernet",
    "tengige",
    "tengig",
    "ten",
    "te",
    "twentyfivegige",
    "twe",
    "fortygigabitethernet",
    "fortygige",
    "fo",
    "hundredgige",
    "hundredgigabitethernet",
    "hu",
    "fastethernet",
    "fa",
    "fe",
    "ethernet",
    "eth",
    "et",
    "xe",
    "serial",
    "se",
    "port-channel",
    "portchannel",
    "po",
    "bond",
    "lag",
    "ae",
    "eno",
    "ens",
    "vmnic",
    "nic",
    "port",
    "sfp",
    "lan",
    "wan",
    "mgmt",
    "management",
    "console",
];
/// Ceux qui sont aussi des mots courants, ou une seule lettre : il leur faut un numéro à barres.
const SHORT_PORT_STARTS: [&str; 5] = ["e", "g", "f", "s", "t"];
/// Les ports qui n'ont pas besoin de numéro.
const BARE_PORTS: [&str; 4] = ["wan", "mgmt", "console", "mgmt0"];

/// Vrai pour un nom de port, et rien d'autre : `Gi1/0/24`, `port 3`, `0/1`, `WAN`.
pub fn is_port(line: &str) -> bool {
    if line.len() > 40 {
        return false;
    }
    let text = fold(line);
    if BARE_PORTS.contains(&text.as_str()) {
        return true;
    }
    let digits = text.find(|one: char| one.is_ascii_digit()).unwrap_or(text.len());
    let (start, number) = text.split_at(digits);
    let parts: Vec<&str> = number.split(['/', '.', ':']).collect();
    let is_number = |part: &&str| (1..=4).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
    if parts.len() > 5 || !parts.iter().all(is_number) {
        return false;
    }
    let has_slash = number.contains('/');
    if start.is_empty() || SHORT_PORT_STARTS.contains(&start) {
        // Un numéro seul peut être un VLAN, un prix ou une salle ; et un nombre à quatre chiffres, une année.
        return has_slash && parts.iter().all(|part| part.len() < 4);
    }
    // Juniper écrit « ge-0/0/1 ».
    let start = if has_slash {
        start.trim_end_matches('-')
    } else {
        start
    };
    PORT_STARTS.contains(&start.trim_end())
}

/// Des VLAN dits par une ligne, et le nom du VLAN s'il y est.
#[derive(Clone, Debug, PartialEq)]
pub struct VlanText {
    pub vlans: PortVlans,
    pub name: Option<(VlanId, String)>,
}

/// Lit « VLAN 10 », « VLAN 10 : Voix », « Trunk 10,20 », « Trunk VLAN 10,20 natif 99 », « Accès 10 ». `None` au moindre doute.
pub fn vlans(line: &str) -> Option<VlanText> {
    #[derive(Clone, Copy, PartialEq)]
    enum Next {
        Listed,
        Untagged,
        Tagged,
    }
    if line.len() > MAX_VLAN_LINE {
        return None;
    }
    let spaced = line.replace([':', '=', '(', ')'], " ");
    let mut words = spaced.split_whitespace();
    let mut mode = None;
    let mut next = None;
    let mut texts: [Vec<&str>; 3] = Default::default();
    let mut name = None;
    while let Some(word) = words.next() {
        let folded = fold(word);
        let (keyword, glued) = match folded
            .strip_prefix("vlan")
            .map(|rest| rest.trim_start_matches('s'))
        {
            Some(rest) if rest.starts_with(|one: char| one.is_ascii_digit()) => ("vlan", rest.len()),
            _ => (folded.as_str(), 0),
        };
        match keyword {
            "vlan" | "vlans" | "id" => {
                if keyword == "id" && next != Some(Next::Listed) {
                    return None;
                }
                // « natif VLAN 99 » : le mot d'avant dit déjà quoi lire.
                next = next.or(Some(Next::Listed));
            }
            "trunk" | "access" | "acces" | "hybride" | "hybrid" if mode.is_none() => {
                mode = Some(match keyword {
                    "trunk" => PortMode::Trunk,
                    "hybride" | "hybrid" => PortMode::Hybrid,
                    _ => PortMode::Access,
                });
                next = Some(Next::Listed);
            }
            "native" | "natif" | "untagged" => next = Some(Next::Untagged),
            "tagged" | "tague" | "tagues" => next = Some(Next::Tagged),
            _ => {
                let is_list = |text: &str| {
                    text.contains(|one: char| one.is_ascii_digit())
                        && text.bytes().all(|b| b.is_ascii_digit() || b",;-".contains(&b))
                };
                if is_list(word) {
                    texts[next? as usize].push(word);
                    continue;
                }
                // Un mot de plus : le nom, si la ligne n'a dit qu'un seul VLAN.
                let [listed, untagged, tagged] = &texts;
                let is_single =
                    listed.len() == 1 && untagged.is_empty() && tagged.is_empty() && mode.is_none();
                let number = VlanId::new(listed.first()?.parse().ok()?).filter(|_| is_single)?;
                let rest: Vec<&str> = std::iter::once(word).chain(words).collect();
                let rest = rest.join(" ");
                let rest = rest.trim_matches(AROUND);
                if !rest.contains(char::is_alphabetic) {
                    return None;
                }
                name = Some((number, rest.to_owned()));
                break;
            }
        }
        if glued > 0 {
            let digits = word.get(word.len() - glued..)?;
            if !digits.bytes().all(|b| b.is_ascii_digit() || b",;-".contains(&b)) {
                return None;
            }
            texts[next? as usize].push(digits);
        }
    }
    let read = |texts: &[&str]| match texts {
        [] => Some(None),
        texts => VlanList::parse(&texts.join(",")).map(Some),
    };
    let single = |text: &str| text.parse().ok().and_then(VlanId::new);
    let [listed, untagged, tagged] = &texts;
    let untagged = match untagged.as_slice() {
        [] => None,
        [one] => Some(single(one)?),
        _ => return None,
    };
    let vlans = match (listed.as_slice(), tagged.is_empty(), mode) {
        // « VLAN 10 » seul, ou « Accès 10 ».
        ([one], true, None | Some(PortMode::Access)) if untagged.is_none() && single(one).is_some() => {
            PortVlans {
                mode: PortMode::Access,
                untagged: single(one),
                tagged: None,
                voice: None,
            }
        }
        (_, _, Some(PortMode::Access)) => return None,
        ([], true, None) => PortVlans {
            mode: PortMode::Access,
            untagged: Some(untagged?),
            tagged: None,
            voice: None,
        },
        ([], ..) => PortVlans {
            mode: mode.unwrap_or(PortMode::Trunk),
            untagged,
            tagged: read(tagged)?,
            voice: None,
        },
        (listed, true, _) => PortVlans {
            mode: mode.unwrap_or(PortMode::Trunk),
            untagged,
            tagged: read(listed)?,
            voice: None,
        },
        _ => return None,
    };
    Some(VlanText { vlans, name })
}

/// Ce qu'une ligne dit du câble lui-même.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CableText {
    pub medium: Option<Medium>,
    pub speed: Option<Speed>,
    /// « Fibre », sans dire laquelle.
    pub is_any_fiber: bool,
}

/// Lit « Fibre 10G », « OS2 », « 1 Gb/s ». `None` si un seul mot reste sans réponse, ou si deux se contredisent.
pub fn cable(line: &str) -> Option<CableText> {
    if line.len() > 100 {
        return None;
    }
    let line = fold(line);
    let mut words = line.split_whitespace().peekable();
    let mut read = CableText::default();
    while let Some(word) = words.next() {
        let medium = match word {
            "fibre" | "fiber" | "optique" | "optic" | "fo" => {
                read.is_any_fiber = true;
                continue;
            }
            "om1" | "om2" | "om3" | "om4" | "om5" | "mmf" | "multimode" => Medium::MultiModeFiber,
            "os1" | "os2" | "smf" | "monomode" | "singlemode" => Medium::SingleModeFiber,
            "dac" | "twinax" => Medium::Dac,
            "aoc" => Medium::Aoc,
            "wifi" | "wi-fi" | "radio" => Medium::Radio,
            "cuivre" | "copper" | "rj45" | "utp" | "cat5" | "cat5e" | "cat6" | "cat6a" | "cat7" => {
                Medium::Copper
            }
            "mpls" => Medium::Wan,
            "vpn" | "ipsec" | "gre" => Medium::Virtual,
            "usb" => Medium::Usb,
            "console" => Medium::Console,
            _ => {
                // « 10G », ou « 10 Gb/s » en deux mots.
                let split = word.find(|one: char| one.is_ascii_alphabetic());
                let (number, unit) = match split {
                    Some(at) => word.split_at(at),
                    None => (word, words.next()?),
                };
                let mbits = match unit {
                    "g" | "gb" | "gbps" | "gb/s" | "gbit/s" | "gbe" => 1_000.0,
                    "m" | "mb" | "mbps" | "mb/s" | "mbit/s" => 1.0,
                    _ => return None,
                };
                let is_plain = |b: u8| b.is_ascii_digit() || b",.".contains(&b);
                // « 5G » est aussi un réseau mobile.
                if !number.bytes().all(is_plain) || matches!(word, "4g" | "5g") || read.speed.is_some() {
                    return None;
                }
                let number: f64 = number.replace(',', ".").parse().ok()?;
                let mbits = number * mbits;
                read.speed = Some(Speed::from_mbits(mbits as u32).filter(|_| mbits.fract() == 0.0)?);
                continue;
            }
        };
        if read.medium.is_some_and(|other| other != medium) {
            return None;
        }
        read.medium = Some(medium);
    }
    let is_fiber = |medium| {
        matches!(
            medium,
            Medium::MultiModeFiber | Medium::SingleModeFiber | Medium::Aoc
        )
    };
    match read.medium {
        Some(medium) if read.is_any_fiber => {
            read.is_any_fiber = false;
            is_fiber(medium).then_some(read)
        }
        // Comme kyfRev : une fibre sans plus de détail est multimode. C'est une supposition, et elle se dit.
        None if read.is_any_fiber => {
            read.medium = Some(Medium::MultiModeFiber);
            Some(read)
        }
        _ => (read != CableText::default()).then_some(read),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines<'a>(
        label: &str,
        is_html: bool,
        value: impl Fn(&str) -> Option<&'a str>,
        left: &Cell<usize>,
    ) -> Vec<String> {
        super::lines(label, is_html, value, left, &Cell::new(10))
    }

    /// Ce qui reste compte aussi les lignes vides, et arrête la lecture.
    #[test]
    fn les_lignes_d_une_etiquette_sont_comptees() {
        let room = Cell::new(5);
        let read = |label: &str| super::lines(label, true, |_| None, &Cell::new(1), &room);
        assert_eq!(read("a<br><br>b"), ["a", "b"]);
        assert_eq!(room.get(), 2);
        assert_eq!(read(&"c\n".repeat(1_000)), ["c"]);
        assert_eq!(room.get(), 0);
    }

    fn html(label: &str) -> Vec<String> {
        lines(label, true, |_| None, &Cell::new(1))
    }

    #[test]
    fn une_etiquette_perd_ses_balises_et_garde_ses_lignes() {
        assert_eq!(
            html("<b>SW-1</b><div>10.0.0.1</div><br>R&eacute;seau &#233;t&#xe9; &amp;amp;"),
            ["SW-1", "10.0.0.1", "Réseau été &amp;"]
        );
        assert_eq!(html("a < b &inconnue; & <3"), ["a < b &inconnue; & <3"]);
        assert_eq!(html("a\nb"), ["a", "b"]);
        assert_eq!(
            html("<style>p{}</style>x<script>alert(1)</script>y<img src=http://x/y.png>"),
            ["xy"]
        );
        assert_eq!(html("fin <b"), ["fin <b"]);
        assert_eq!(html("&#0;&#x110000;&;"), ["&#0;&#x110000;&;"]);
        assert_eq!(
            html("<table><tr><td>a</td><td>b</td></tr><tr><td>c"),
            ["a b", "c"]
        );
        // Un méga-octet de balises jamais fermées se lit d'un trait.
        assert_eq!(html(&"<a".repeat(500_000)).len(), 1);
        // Sans HTML, rien n'est une balise.
        assert_eq!(lines("<b>\nx", false, |_| None, &Cell::new(1)), ["<b>", "x"]);
    }

    #[test]
    fn un_repere_prend_la_donnee_de_ce_nom() {
        let value = |name: &str| (name == "nom").then_some("SW-1");
        let left = Cell::new(2_000_000);
        assert_eq!(
            lines("%nom% à 50 % %autre% %nom%", false, value, &left),
            ["SW-1 à 50 % %autre% SW-1"]
        );
        let many = "%nom%".repeat(MAX_PLACEHOLDERS + 5);
        assert!(lines(&many, false, value, &left)[0].ends_with("%nom%%nom%"));
        let long = "x".repeat(1_000_000);
        let heavy = lines(&many, false, |_| Some(&long), &left);
        assert!(heavy[0].len() < 1_100_000);
        // Tout ce qui s'ajoute se compte : deux repères, puis cent, puis un.
        assert_eq!(left.get(), 1_000_000 - 4 * 102);
        assert!(lines(&many, false, |_| Some(&long), &left)[0].len() < 1_000);
        assert_eq!(left.get(), 0);
    }

    #[test]
    fn une_adresse_se_reconnait_a_coup_sur() {
        let read = |line: &str| split_address(line);
        let some = |rest: &str, address: &str| (rest.to_owned(), Some(address.to_owned()));
        let none = |line: &str| (line.to_owned(), None);
        assert_eq!(read("10.0.0.1"), some("", "10.0.0.1"));
        assert_eq!(read("SW-1 (10.0.0.1/24)"), some("SW-1", "10.0.0.1/24"));
        assert_eq!(read("SW-1 - 10.0.0.1"), some("SW-1", "10.0.0.1"));
        assert_eq!(read("IP : 10.0.0.1"), some("", "10.0.0.1"));
        assert_eq!(read("ip:10.0.0.1"), some("", "10.0.0.1"));
        assert_eq!(read("2001:db8::1/64"), some("", "2001:db8::1/64"));
        assert_eq!(read("lien 10.0.0.0/31"), some("lien", "10.0.0.0/31"));
        for line in [
            "10.0.0.0/24",
            "10.0.0.1 10.0.0.2",
            "10.0.0",
            "10.0.0.256",
            "10.0.0.1/33",
            "10.0.0.1/+8",
            "0.0.0.0/0",
            "::",
            "2001:db8::/32",
            "version 12:30",
        ] {
            assert_eq!(read(line), none(line));
        }
    }

    #[test]
    fn un_port_se_reconnait_a_son_nom_entier() {
        for name in [
            "Gi1/0/24",
            "GigabitEthernet 1/0/1",
            "eth0",
            "Port 3",
            "0/1",
            "1/0/48",
            "WAN",
            "te1/1/1",
            "e1/1",
            "Po12",
            "ge-0/0/1",
            "Gi0/1.100",
        ] {
            assert!(is_port(name), "{name}");
        }
        for name in [
            "",
            "12",
            "SW-1",
            "Bureau 3",
            "e1",
            "VLAN 10",
            "10.0.0.1",
            "Gi1/0/",
            "1/2 baie",
            "port",
            "xe-0",
            "24/12/2026",
            "1/1/1/1/1/1",
            "Portugal 3",
        ] {
            assert!(!is_port(name), "{name}");
        }
    }

    #[test]
    fn les_vlan_se_lisent_ou_pas_du_tout() {
        let read = |line: &str| {
            let read = vlans(line)?;
            let vlans = read.vlans;
            let list = vlans.tagged.map(|list| list.to_string()).unwrap_or_default();
            let own = vlans.untagged.map_or(0, VlanId::number);
            let name = read.name.map(|(number, name)| format!("{number} {name}"));
            Some((vlans.mode, own, list, name.unwrap_or_default()))
        };
        let access = |own, name: &str| Some((PortMode::Access, own, String::new(), name.to_owned()));
        let trunk = |own, list: &str| Some((PortMode::Trunk, own, list.to_owned(), String::new()));
        for line in [
            "VLAN 10",
            "vlan10",
            "Vlan: 10",
            "VLAN ID 10",
            "Accès 10",
            "access vlan 10",
            "natif 10",
        ] {
            assert_eq!(read(line), access(10, ""), "{line}");
        }
        assert_eq!(read("VLAN 10 : Voix"), access(10, "10 Voix"));
        assert_eq!(read("VLAN 10 - Voix sur IP"), access(10, "10 Voix sur IP"));
        assert_eq!(read("VLAN 10 (Voix)"), access(10, "10 Voix"));
        assert_eq!(read("VLAN 10,20-30"), trunk(0, "10,20-30"));
        assert_eq!(read("VLANs 10, 20, 30"), trunk(0, "10,20,30"));
        assert_eq!(read("Trunk 10,20"), trunk(0, "10,20"));
        assert_eq!(read("trunk"), trunk(0, ""));
        assert_eq!(read("Trunk VLAN 10,20 natif 99"), trunk(99, "10,20"));
        assert_eq!(read("tagged 20,30 untagged 10"), trunk(10, "20,30"));
        for line in [
            "",
            "10",
            "10,20",
            "VLAN",
            "VLAN 0",
            "VLAN 4095",
            "VLAN 10 - 20",
            "VLAN 10,20 Voix",
            "VLAN voix",
            "Trunk 10 vers Paris",
            "Accès 10,20",
            "trunk access 10",
            "le VLAN 10",
            "VLAN10b",
            "natif 10,20",
            "access",
            "id 10",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }

    #[test]
    fn le_support_et_le_debit_se_lisent_ensemble() {
        let read = |line: &str| {
            let read = cable(line)?;
            Some((read.medium, read.speed.map_or(0, Speed::mbits), read.is_any_fiber))
        };
        assert_eq!(read("10G"), Some((None, 10_000, false)));
        assert_eq!(read("2,5 Gb/s"), Some((None, 2_500, false)));
        assert_eq!(
            read("Fibre 10 Gbit/s"),
            Some((Some(Medium::MultiModeFiber), 10_000, true))
        );
        assert_eq!(read("Fibre OS2"), Some((Some(Medium::SingleModeFiber), 0, false)));
        assert_eq!(
            read("fibre optique multimode"),
            Some((Some(Medium::MultiModeFiber), 0, false))
        );
        assert_eq!(read("Cat6A 100 Mbps"), Some((Some(Medium::Copper), 100, false)));
        for line in [
            "",
            "5G",
            "4G",
            "fibre cuivre",
            "OM3 OS2",
            "10",
            "2x10G",
            "0G",
            "10G 40G",
            "lien 10G",
            "1.2.3G",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }
}
