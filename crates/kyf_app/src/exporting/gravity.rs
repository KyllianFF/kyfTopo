//! Ce qui change dans un dessin, du plus grave au moins grave : ce qui est perdu d'abord, puis ce qui devient autre chose, puis ce qui
//! s'ajoute. L'avertissement se replie après quelques lignes : les premières doivent être celles qui comptent.

use super::texts::{self, said};
use kyf_exchange::to_drawio::{Loss, Report};

/// À quel point une ligne compte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Weight {
    /// Un texte ou un objet du schéma n'est pas dans le fichier.
    Lost,
    /// Il y est, mais ne se modifie ou ne se retrouve plus comme avant.
    Changed,
    /// Il y est, à peine différent.
    Slight,
    /// Le fichier a quelque chose de plus.
    Added,
}

/// Ce que pèse chaque perte.
fn weight(loss: Loss) -> Weight {
    match loss {
        Loss::AddressOff
        | Loss::PortOff
        | Loss::VlanOff
        | Loss::ModeOff
        | Loss::SpeedOff
        | Loss::PortAddress
        | Loss::SparePort
        | Loss::PortDetail
        | Loss::Negotiation
        | Loss::LoopCable
        | Loss::Lock
        | Loss::Vlan => Weight::Lost,
        Loss::TwinPort
        | Loss::Aggregate
        | Loss::WaitingLabel
        | Loss::Exit
        | Loss::DeadExit
        | Loss::SharedDevice
        | Loss::UnknownKind
        | Loss::PlainIcon
        | Loss::LooseLabel => Weight::Changed,
        Loss::TitleOff | Loss::PageName | Loss::FixedRoute | Loss::Dash | Loss::Title => Weight::Slight,
    }
}

/// Ce que dit un dessin. `more` : ce que celui qui l'écrit ne peut pas compter, et qui est perdu.
pub(super) fn sorted(report: &Report, more: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut all: Vec<(Weight, String)> = more.into_iter().map(|line| (Weight::Lost, line)).collect();
    let off = [
        (Loss::AddressOff, "adresses"),
        (Loss::PortOff, "ports"),
        (Loss::VlanOff, "VLAN"),
        (Loss::ModeOff, "modes"),
        (Loss::SpeedOff, "débits"),
    ];
    let off: Vec<&str> = off
        .iter()
        .filter(|(loss, _)| report.count(*loss) > 0)
        .map(|(_, name)| *name)
        .collect();
    if !off.is_empty() {
        all.push((Weight::Lost, texts::off(&off)));
    }
    let shown = &report.shown;
    if shown.ports + shown.port_vlans > 0 {
        all.push((Weight::Changed, texts::AS_TEXT.to_owned()));
    }
    let losses = report.losses().iter();
    all.extend(losses.filter_map(|(loss, number)| Some((weight(*loss), said(*loss, *number)?))));
    if shown.vlans > 0 {
        all.push((Weight::Added, texts::WITH_LEGEND.to_owned()));
    }
    // À poids égal, dans l'ordre où elles se sont dites.
    all.sort_by_key(|(weight, _)| *weight);
    all.into_iter().map(|(_, line)| line).collect()
}
