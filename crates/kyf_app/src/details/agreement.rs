//! Ce que dit un agrégat déplié de celui d'en face : la même règle que la Revue, tout de suite.

use crate::review::{Fault, facing, fault, name};
use kyf_model::{Document, Lacp, ObjectId};

/// Ce qui se lit sous la négociation d'un agrégat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreement {
    /// L'agrégat que l'on règle.
    pub bundle: ObjectId,
    /// L'équipement d'en face, et son nom : la phrase commence par lui, et y mène.
    pub device: ObjectId,
    /// Son nom.
    pub name: String,
    /// La suite de la phrase.
    pub text: &'static str,
    /// Faux s'ils s'accordent.
    pub is_wrong: bool,
}

/// Pour chaque agrégat de cet équipement qui a quelque chose à en dire. Une négociation non précisée ne dit rien.
pub fn agreements(document: &Document, device: &ObjectId) -> Vec<Agreement> {
    let all = facing(document, device).into_iter();
    let told = all.filter_map(|(own, far)| {
        let found = fault(own.lacp, far.lacp);
        let text = match (found, far.lacp) {
            (Some(Fault::BothPassive), _) => " est passif lui aussi : aucun ne commencera.",
            (Some(Fault::OneStatic), Some(Lacp::Static)) => " est statique : réglez les deux pareil.",
            (Some(Fault::OneStatic), _) => " est en LACP : réglez les deux pareil.",
            // La seule paire qui étonne sans être fausse.
            (None, Some(Lacp::Passive)) if own.lacp == Some(Lacp::Active) => " est passif : ils s'accordent.",
            (None, _) => return None,
        };
        Some(Agreement {
            bundle: own.id.clone(),
            device: far.device.clone(),
            name: name(document.device(&far.device)?),
            text,
            is_wrong: found.is_some(),
        })
    });
    told.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samples;
    use kyf_edit::Command;

    /// Chaque bout dit l'autre, et change avec lui.
    #[test]
    fn un_agregat_dit_ce_que_fait_celui_d_en_face() {
        use Lacp::{Active, Passive, Static};
        let mut session = crate::session::Session::new(samples::bundles().unwrap());
        let [own, far] = {
            let document = session.document();
            let mut all = document.aggregates().iter();
            all.find_map(|own| {
                let found = facing(document, &own.device);
                let (own, far) = found.into_iter().find(|(one, _)| one.id == own.id)?;
                Some([own, far].map(|one| (one.id.clone(), one.device.clone())))
            })
            .unwrap()
        };
        let mut set = |bundle: &ObjectId, lacp| {
            let bundle = bundle.clone();
            session.play(&Command::SetLacp { bundle, lacp }).unwrap();
            let told = agreements(session.document(), &own.1);
            let told = told.into_iter().find(|one| one.bundle == own.0);
            told.map(|one| {
                assert_eq!(one.device, far.1);
                (one.text, one.is_wrong)
            })
        };
        set(&own.0, None);
        assert_eq!(set(&far.0, Some(Passive)), None);
        let both = Some((" est passif lui aussi : aucun ne commencera.", true));
        assert_eq!(set(&own.0, Some(Passive)), both);
        assert_eq!(
            set(&own.0, Some(Active)),
            Some((" est passif : ils s'accordent.", false))
        );
        let other = Some((" est en LACP : réglez les deux pareil.", true));
        assert_eq!(set(&own.0, Some(Static)), other);
        assert_eq!(set(&far.0, Some(Static)), None);
        let other = Some((" est statique : réglez les deux pareil.", true));
        assert_eq!(set(&own.0, Some(Passive)), other);
        assert_eq!(set(&far.0, Some(Active)), None);
        assert_eq!(set(&far.0, None), None);
    }
}
