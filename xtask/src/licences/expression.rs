//! Une licence annoncée, comme « (MIT OR Apache-2.0) AND Unicode-3.0 », et celle que l'on retient.

/// Les licences acceptées, la préférée d'abord. Une autre se décide, comme dans `deny.toml`.
const PREFERRED: &[&str] = &[
    "MIT",
    "ISC",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Zlib",
    "BSL-1.0",
    "Unicode-3.0",
    "Apache-2.0",
    "LLVM-exception",
];

/// Les licences à respecter ensemble, parmi les choix dont `has` a tous les textes. `None` : aucun.
pub fn choose(declared: &str, has: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    let rank = |licence: &String| PREFERRED.iter().position(|one| one == licence);
    let choices = parse(declared)?.into_iter().filter_map(|choice| {
        let ranks: Option<Vec<usize>> = choice.iter().map(rank).collect();
        choice
            .iter()
            .all(|licence| has(licence))
            .then_some((ranks?, choice))
    });
    choices.min().map(|(_, choice)| choice)
}

/// Tous les choix : chacun est une liste de licences à respecter ensemble. `None` : cela ne se lit pas.
fn parse(declared: &str) -> Option<Vec<Vec<String>>> {
    // « MIT/Apache-2.0 » est l'ancienne façon d'écrire « OR ».
    let spaced = declared
        .replace('/', " OR ")
        .replace('(', " ( ")
        .replace(')', " ) ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let mut rest = &words[..];
    let all = either(&mut rest)?;
    rest.is_empty().then_some(all)
}

fn either(rest: &mut &[&str]) -> Option<Vec<Vec<String>>> {
    let mut all = both(rest)?;
    while let ["OR", after @ ..] = *rest {
        *rest = after;
        all.extend(both(rest)?);
    }
    Some(all)
}

fn both(rest: &mut &[&str]) -> Option<Vec<Vec<String>>> {
    let mut all = one(rest)?;
    // Une exception s'ajoute à sa licence : son texte est à donner aussi.
    while let ["AND" | "WITH", after @ ..] = *rest {
        *rest = after;
        let others = one(rest)?;
        let pairs = all.iter().flat_map(|left| {
            others.iter().map(move |right| {
                let mut pair = left.clone();
                pair.extend(right.iter().filter(|one| !left.contains(one)).cloned());
                pair
            })
        });
        all = pairs.collect();
    }
    Some(all)
}

fn one(rest: &mut &[&str]) -> Option<Vec<Vec<String>>> {
    match *rest {
        ["(", after @ ..] => {
            *rest = after;
            let all = either(rest)?;
            let [")", after @ ..] = *rest else { return None };
            *rest = after;
            Some(all)
        }
        ["AND" | "OR" | "WITH" | ")", ..] | [] => None,
        [licence, after @ ..] => {
            *rest = after;
            Some(vec![vec![(*licence).to_owned()]])
        }
    }
}
