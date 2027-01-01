//! Le VLAN voix d'un câble. Un seul bout le porte : le switch l'envoie tagué au téléphone, qui n'a rien à noter.

use crate::port::Edit;
use crate::{Refusal, Transaction, VlanSetting, device};
use kyf_model::{Document, ObjectId, VlanId};

/// Le même VLAN voix pour ces ports, chacun de son équipement, d'un seul pas. Un port d'agrégat l'écrit dans l'agrégat.
pub fn plan(
    document: &Document,
    ends: &[(ObjectId, ObjectId)],
    voice: Option<VlanId>,
) -> Result<Transaction, Refusal> {
    let mut edit = Edit::new(document);
    for (id, port) in ends {
        let (rank, own) = device(document, id)?;
        let which = crate::device::port(own, port)?;
        edit.set_vlans((rank, own), which, &VlanSetting::Voice(voice));
    }
    Ok(edit.finish())
}
