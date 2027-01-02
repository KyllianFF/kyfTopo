//! Un champ où l'on tape : ce que vaut son texte.

use super::inventory::{self, Day, NoDay};
use super::{PortEnd, at_most, quoted, voice};
use kyf_edit::{
    Command, Detail, DeviceText, LinkSetting, PortSetting, RelationSetting, VlanChoice, VlanSetting,
};
use kyf_model::{
    Color, MAX_DETAIL, MAX_NAME, MAX_RELATION_NAME, MAX_SHORT_TEXT, MAX_VLAN_RANGES, ObjectId, Speed, VlanId,
    VlanList, one_line,
};
use std::fmt;
use std::sync::Arc;

/// Un champ du tiroir où l'on tape.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// Le nom de l'équipement.
    Name,
    /// Le même nom, écrit dans l'en-tête du tiroir.
    Title,
    /// Son adresse de gestion.
    Address,
    /// L'adresse de ce port.
    PortAddress(ObjectId),
    /// Le débit du câble.
    Speed,
    /// Le VLAN non tagué du câble.
    Untagged,
    /// Les VLAN tagués du câble.
    Tagged,
    /// Le nom de ce port.
    PortName(ObjectId),
    /// Son débit.
    PortSpeed(ObjectId),
    /// Ce que l'on en note.
    PortDescription(ObjectId),
    /// Son VLAN non tagué, ou celui de son agrégat.
    PortUntagged(ObjectId),
    /// Ses VLAN tagués, ou ceux de son agrégat.
    PortTagged(ObjectId),
    /// Son VLAN voix, ou celui de son agrégat.
    PortVoice(ObjectId),
    /// Le VLAN voix d'un câble, et les ports où il s'écrit.
    Voice(Arc<[PortEnd]>),
    /// Le VLAN d'accès à donner à tous ces ports. Tant que l'on tape, la liste est vide : le choix peut encore changer.
    PortsAccess(Arc<[ObjectId]>),
    /// Le VLAN voix à leur donner avec lui. Seul, il ne s'écrit pas : voir [`Field::with_voice`].
    PortsVoice(Arc<[ObjectId]>),
    /// Les deux d'un seul pas. Le second est ce qui est tapé pour la voix : vide, elle reste.
    PortsBoth(Arc<[ObjectId]>, String),
    /// Les VLAN tagués à donner à tous ces ports.
    PortsTrunk(Arc<[ObjectId]>),
    /// Le nom de cet agrégat.
    BundleName(ObjectId),
    /// Le nom d'un VLAN que l'on déclare, et sa couleur.
    NewVlan(VlanId, Option<Color>),
    /// Le nom de la relation.
    RelationName,
    /// Ce que l'on note de l'équipement : sa description, ou un texte de son inventaire.
    Detail(DeviceText),
    /// Le même texte pour tous ces équipements. Il les tient lui-même : changer le choix ne change pas où il s'écrit.
    Details(DeviceText, Arc<[ObjectId]>),
}

impl Field {
    /// Le port déplié où est ce champ.
    pub fn port(&self) -> Option<&ObjectId> {
        match self {
            Self::PortName(port)
            | Self::PortSpeed(port)
            | Self::PortDescription(port)
            | Self::PortUntagged(port)
            | Self::PortTagged(port)
            | Self::PortVoice(port)
            | Self::PortAddress(port) => Some(port),
            _ => None,
        }
    }

    /// Le libellé. Pour un port, celui du lecteur d'écran : la rangée montre le nom du port.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Name => "Nom",
            Self::Title => "Nouveau nom",
            Self::Address => "Adresse de gestion",
            Self::PortAddress(_) => "Adresse du port",
            Self::Speed => "Débit nominal (Mbit/s)",
            Self::Untagged => "VLAN non tagué",
            Self::Tagged => "VLAN tagués",
            Self::PortName(_) => "Nom du port",
            Self::PortSpeed(_) => "Débit (Mbit/s)",
            Self::PortDescription(_) => "Description",
            Self::PortUntagged(_) => "VLAN non tagué",
            Self::PortTagged(_) => "VLAN tagués",
            Self::PortVoice(_) | Self::Voice(_) | Self::PortsVoice(_) => super::VOICE,
            Self::PortsAccess(_) | Self::PortsBoth(..) => "En accès, dans le VLAN",
            Self::PortsTrunk(_) => "En trunk, avec les VLAN",
            Self::BundleName(_) => super::BUNDLE_NAME,
            Self::NewVlan(..) => "Nom du VLAN",
            Self::RelationName => "Nom, écrit sur le plan",
            Self::Detail(text) | Self::Details(text, _) => inventory::label(*text),
        }
    }

    /// Vrai si, vidé, il reprend l'ancien nom quand on le quitte : ce qu'il nomme en a toujours un.
    pub fn is_needed(&self) -> bool {
        matches!(
            self,
            Self::Name | Self::Title | Self::PortName(_) | Self::BundleName(_)
        )
    }

    /// Vrai s'il règle plusieurs ports : il ne s'écrit que sur demande, jamais parce qu'on le quitte.
    pub fn is_shared(&self) -> bool {
        matches!(
            self,
            Self::PortsAccess(_) | Self::PortsVoice(_) | Self::PortsBoth(..) | Self::PortsTrunk(_)
        )
    }

    /// Vrai si c'est un VLAN voix : il propose ceux du schéma.
    pub fn is_voice(&self) -> bool {
        matches!(self, Self::PortVoice(_) | Self::Voice(_) | Self::PortsVoice(_))
    }

    /// Le VLAN d'accès de ces ports, avec ce qui est tapé pour leur VLAN voix.
    pub fn with_voice(self, voice: &str) -> Self {
        match self {
            Self::PortsAccess(ports) if !one_line(voice).is_empty() => {
                Self::PortsBoth(ports, voice.to_owned())
            }
            own => own,
        }
    }

    /// Ce champ, pour ces ports s'il en règle plusieurs.
    pub fn with_ports(self, ports: &[ObjectId]) -> Self {
        match self {
            Self::PortsAccess(_) => Self::PortsAccess(ports.into()),
            Self::PortsVoice(_) => Self::PortsVoice(ports.into()),
            Self::PortsBoth(_, voice) => Self::PortsBoth(ports.into(), voice),
            Self::PortsTrunk(_) => Self::PortsTrunk(ports.into()),
            own => own,
        }
    }

    /// Vrai si ce champ règle plusieurs objets, et que ce texte les effacerait tous : il n'y a rien à écrire. Effacer pour tous se
    /// demande à part.
    pub fn erases(&self, text: &str) -> bool {
        (self.is_shared() || self.devices().is_some()) && self.is_bare(text)
    }

    /// Vrai si quitter ce champ avec ce texte ne change rien. `value` : ce qu'il montrait. Vide parce que deux bouts diffèrent, il le reste
    /// avec une espace de plus : elle n'efface ni l'un ni l'autre.
    pub fn keeps(&self, value: &str, text: &str) -> bool {
        text == value || self.erases(text) || self.is_bare(text) && (self.is_needed() || self.is_bare(value))
    }

    /// Vrai si ce texte ne dit rien : vide, fait d'espaces, ou, pour une liste de VLAN, de séparateurs.
    fn is_bare(&self, text: &str) -> bool {
        match self {
            Self::Tagged | Self::PortTagged(_) | Self::PortsTrunk(_) => tagged(text) == Ok(None),
            Self::PortsBoth(_, voice) => one_line(text).is_empty() && one_line(voice).is_empty(),
            _ => one_line(text).is_empty(),
        }
    }

    /// Vrai s'il a plusieurs lignes : Entrée en ajoute une.
    pub fn is_long(&self) -> bool {
        matches!(self, Self::Detail(text) | Self::Details(text, _) if text.is_long())
    }

    /// Un texte collé, sans ses signes cachés. Dans un champ court, il perd aussi ses lignes.
    pub fn pasted(&self, text: &str) -> String {
        match self {
            Self::Detail(own) | Self::Details(own, _) => own.clean(text),
            _ => one_line(text),
        }
    }

    /// Les équipements qu'il règle, s'ils sont plusieurs.
    pub fn devices(&self) -> Option<&[ObjectId]> {
        match self {
            Self::Details(_, devices) => Some(devices),
            _ => None,
        }
    }

    /// Ce que le champ accepte de caractères. Un texte collé passe par [`kyf_model::shorten`], avec cette limite.
    pub fn most(&self) -> usize {
        match self {
            Self::Name | Self::Title => MAX_NAME,
            Self::Address
            | Self::PortAddress(_)
            | Self::PortName(_)
            | Self::BundleName(_)
            | Self::NewVlan(..) => MAX_SHORT_TEXT,
            Self::Speed
            | Self::Untagged
            | Self::PortSpeed(_)
            | Self::PortUntagged(_)
            | Self::PortVoice(_)
            | Self::Voice(_)
            | Self::PortsVoice(_)
            | Self::PortsBoth(..)
            | Self::PortsAccess(_) => 20,
            Self::Detail(text) | Self::Details(text, _) => text.most(),
            Self::PortDescription(_) => MAX_DETAIL,
            Self::RelationName => MAX_RELATION_NAME,
            // Le plus long morceau est « 1000-4094, ».
            Self::Tagged | Self::PortTagged(_) | Self::PortsTrunk(_) => MAX_VLAN_RANGES * 11,
        }
    }

    /// La commande qui écrit ce texte dans cet équipement ou ce câble. Jouée, elle ne fait aucun pas si la valeur est déjà là.
    ///
    /// La fenêtre ne la demande qu'après une frappe : le champ de deux bouts différents est vide, et ce vide effacerait les deux.
    /// Pendant un glissement, [`crate::session::Session::play`] rend `Ok(None)` sans rien écrire, comme pour une valeur inchangée : la
    /// saisie n'est pas gardée. Finir le glissement d'abord, ou garder la saisie.
    ///
    /// # Errors
    /// Un texte qui ne se lit pas : rien n'est à écrire. Un nom vide ou trop long se refuse en jouant la commande.
    pub fn command(&self, object: &ObjectId, text: &str) -> Result<Command, FieldError> {
        let device = object.clone();
        let address = |port| Command::SetAddress {
            device: object.clone(),
            port,
            address: text.to_owned(),
        };
        let vlans = |setting| Command::SetLinkVlans {
            objects: vec![object.clone()],
            setting,
        };
        let ports = |ports: &[ObjectId], setting| Command::SetPorts {
            device: object.clone(),
            ports: ports.to_vec(),
            setting,
        };
        let port_vlans = |own: &[ObjectId], setting| ports(own, PortSetting::Vlans(setting));
        Ok(match self {
            Self::PortName(port) => Command::RenamePort {
                device,
                port: port.clone(),
                name: text.to_owned(),
            },
            Self::PortSpeed(port) => ports(std::slice::from_ref(port), PortSetting::Speed(speed(text)?)),
            Self::PortDescription(port) => ports(
                std::slice::from_ref(port),
                PortSetting::Description(text.to_owned()),
            ),
            Self::PortUntagged(port) => {
                port_vlans(std::slice::from_ref(port), VlanSetting::Untagged(untagged(text)?))
            }
            Self::PortTagged(port) => {
                port_vlans(std::slice::from_ref(port), VlanSetting::Tagged(tagged(text)?))
            }
            Self::PortVoice(port) => {
                port_vlans(std::slice::from_ref(port), VlanSetting::Voice(voice::read(text)?))
            }
            Self::Voice(ends) => Command::SetVoice {
                ends: ends.to_vec(),
                voice: voice::read(text)?,
            },
            Self::PortsVoice(own) => port_vlans(
                own,
                VlanSetting::AccessWith {
                    untagged: VlanChoice::Kept,
                    voice: voice::choice(text)?,
                },
            ),
            Self::PortsBoth(own, voice) => port_vlans(
                own,
                VlanSetting::AccessWith {
                    untagged: match untagged(text)? {
                        None => VlanChoice::Kept,
                        own => VlanChoice::Is(own),
                    },
                    voice: voice::choice(voice)?,
                },
            ),
            Self::PortsAccess(own) => port_vlans(own, VlanSetting::Access(untagged(text)?)),
            Self::PortsTrunk(own) => port_vlans(own, VlanSetting::Trunk(tagged(text)?)),
            Self::BundleName(bundle) => Command::RenameBundle {
                bundle: bundle.clone(),
                name: text.to_owned(),
            },
            Self::NewVlan(number, color) => Command::DeclareVlan {
                number: *number,
                name: text.to_owned(),
                color: *color,
            },
            Self::RelationName => Command::SetRelation {
                relation: device,
                setting: RelationSetting::Name(text.to_owned()),
            },
            Self::Detail(own) => Command::SetDetail {
                objects: vec![device],
                detail: Detail::Text(*own, noted(*own, text)?),
            },
            Self::Details(_, devices) if self.erases(text) => {
                return Err(FieldError::Blank(devices.len()));
            }
            Self::Details(own, devices) => Command::SetDetail {
                objects: devices.to_vec(),
                detail: Detail::Text(*own, noted(*own, text)?),
            },
            Self::Name | Self::Title => Command::Rename {
                device,
                name: text.to_owned(),
            },
            Self::Address => address(None),
            Self::PortAddress(port) => address(Some(port.clone())),
            Self::Speed => Command::SetLink {
                objects: vec![device],
                setting: LinkSetting::Speed(speed(text)?),
            },
            Self::Untagged => vlans(VlanSetting::Untagged(untagged(text)?)),
            Self::Tagged => vlans(VlanSetting::Tagged(tagged(text)?)),
        })
    }
}

/// Pourquoi un texte ne se lit pas. Son `Debug` ne cite pas la saisie.
#[derive(Clone, PartialEq, Eq)]
pub enum FieldError {
    /// Pas un débit.
    Speed,
    /// Pas un numéro : le morceau fautif, coupé.
    NotVlan(String),
    /// Une liste, là où il n'en faut qu'un.
    OnlyOneVlan,
    /// Un numéro hors bornes.
    VlanOutOfRange(String),
    /// Une plage dont la fin vient avant le début.
    ReversedRange(String),
    /// Trop de morceaux.
    TooManyVlans,
    /// Plus de caractères que le champ n'en prend.
    TooLong(usize),
    /// Pas une date.
    NotADay,
    /// Un jour qui n'existe pas : le 31 février.
    NoSuchDay(String),
    /// Rien, pour autant d'équipements : vider se demande à part.
    Blank(usize),
}

impl fmt::Display for FieldError {
    /// La phrase à montrer sous le champ.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Speed => f.write_str("Un nombre de 1 à 10\u{202f}000\u{202f}000."),
            Self::NotVlan(part) => write!(f, "« {part} » n'est pas un numéro de VLAN."),
            Self::OnlyOneVlan => f.write_str("Un seul numéro ici."),
            Self::VlanOutOfRange(part) => write!(f, "{part} : un VLAN va de 1 à {}.", VlanId::MAX),
            Self::ReversedRange(part) => write!(f, "{part} : la plage est à l'envers."),
            Self::TooManyVlans => write!(f, "{MAX_VLAN_RANGES} numéros ou plages au plus."),
            Self::TooLong(most) => f.write_str(&at_most(*most)),
            Self::NotADay => f.write_str("Une date : jj/mm/aaaa."),
            Self::NoSuchDay(day) => write!(f, "Le {day} n'existe pas."),
            Self::Blank(devices) => write!(f, "Pour effacer : « {} ».", inventory::empty_all(*devices)),
        }
    }
}

impl fmt::Debug for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Speed => "Speed",
            Self::NotVlan(_) => "NotVlan",
            Self::OnlyOneVlan => "OnlyOneVlan",
            Self::VlanOutOfRange(_) => "VlanOutOfRange",
            Self::ReversedRange(_) => "ReversedRange",
            Self::TooManyVlans => "TooManyVlans",
            Self::TooLong(_) => "TooLong",
            Self::NotADay => "NotADay",
            Self::NoSuchDay(_) => "NoSuchDay",
            Self::Blank(_) => "Blank",
        })
    }
}

impl std::error::Error for FieldError {}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit())
}

/// Un texte noté. Une fin de garantie est une date ; vide, elle n'est pas dite.
fn noted(own: DeviceText, text: &str) -> Result<String, FieldError> {
    let line = one_line(text);
    if own != DeviceText::Warranty || line.is_empty() {
        return Ok(text.to_owned());
    }
    match Day::read(&line) {
        Ok(day) => Ok(day.written()),
        Err(NoDay::Unread) => Err(FieldError::NotADay),
        Err(NoDay::Impossible) => Err(FieldError::NoSuchDay(quoted(&line))),
    }
}

/// Un débit en Mbit/s ; vide : aucun. Les espaces entre les milliers se lisent.
fn speed(text: &str) -> Result<Option<Speed>, FieldError> {
    let digits: String = one_line(text).split_whitespace().collect();
    if digits.is_empty() {
        return Ok(None);
    }
    let mbits = Some(&digits)
        .filter(|digits| is_number(digits))
        .and_then(|digits| digits.parse().ok());
    let speed = mbits.and_then(Speed::from_mbits);
    speed.map(Some).ok_or(FieldError::Speed)
}

/// Un numéro ; `whole` : le morceau où il se trouve, à citer s'il n'en est pas un.
fn vlan(text: &str, whole: &str) -> Result<VlanId, FieldError> {
    if !is_number(text) {
        return Err(FieldError::NotVlan(quoted(whole)));
    }
    let number = text.parse().ok().and_then(VlanId::new);
    number.ok_or_else(|| FieldError::VlanOutOfRange(quoted(text)))
}

/// Un VLAN ; vide : aucun.
pub(super) fn untagged(text: &str) -> Result<Option<VlanId>, FieldError> {
    let line = one_line(text);
    if line.is_empty() {
        return Ok(None);
    }
    vlan(&line, &line).map(Some)
}

/// Une liste de VLAN ; vide, ou rien que des séparateurs : aucun. Un seul morceau illisible, et rien ne se lit. Un numéro écrit deux fois
/// ne se garde qu'une : la liste se range alors.
fn tagged(text: &str) -> Result<Option<VlanList>, FieldError> {
    let most = Field::Tagged.most();
    let line = one_line(text);
    if line.chars().nth(most).is_some() {
        return Err(FieldError::TooLong(most));
    }
    let parts = line.split(|sign: char| sign.is_whitespace() || sign == ',' || sign == ';');
    let mut ranges = Vec::new();
    for part in parts.filter(|part| !part.is_empty()) {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let range = (vlan(first, part)?, vlan(last, part)?);
        if range.0 > range.1 {
            return Err(FieldError::ReversedRange(quoted(part)));
        }
        ranges.push(range);
    }
    if ranges.is_empty() {
        return Ok(None);
    }
    // Tout s'est lu : il n'y a plus que leur nombre pour déplaire.
    let list = VlanList::parse(&line).ok_or(FieldError::TooManyVlans)?;
    ranges.sort_unstable();
    let count = ranges.len();
    ranges.dedup_by(|next, kept| {
        let meets = next.0 <= kept.1;
        if meets {
            kept.1 = kept.1.max(next.1);
        }
        meets
    });
    if ranges.len() == count {
        return Ok(Some(list));
    }
    let parts = ranges.iter().map(|(first, last)| match first == last {
        true => first.to_string(),
        false => format!("{first}-{last}"),
    });
    let tidy = parts.collect::<Vec<_>>().join(",");
    Ok(Some(VlanList::parse(&tidy).unwrap_or(list)))
}
