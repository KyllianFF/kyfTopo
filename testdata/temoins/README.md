# Témoins

Ce que le moteur TypeScript de kyfRev calcule vraiment, relevé tel quel. Les essais de kyfTopo refont le calcul en Rust et comparent. Un témoin ne se corrige jamais à la main.

- `SOURCE.json` : le commit de kyfRev et le dossier de son moteur.
- `cables/<cas>.json` : un schéma d'entrée, et ce que `mettreEnPage` en fait (vue physique, rien de caché).
- `etiquettes/<cas>.json` : les textes que kyfRev écrit sous les équipements et sur les câbles du même schéma. Leur place n'y est pas : kyfTopo les pose autrement.
- `ecarts.toml` : les écarts voulus, s'il y en a.

Tous les schémas sont inventés. Les cinq modèles intégrés de kyfRev et l'exemple `assets/samples/siege.json` y sont tels quels, à angle (`-a-angle`) et en peigne (`-en-peigne`). `siege` est déjà à angle. Les autres cas sont décrits dans `tools/temoins/cas.mjs`, ceux des étiquettes dans `tools/temoins/cas-etiquettes.mjs`, et chacun y vérifie qu'il montre bien sa difficulté.

## Refaire

```
cargo xtask temoins <dossier de kyfRev>
```

Il faut Node 26, rien d'autre. La commande refuse un autre commit, ou un moteur modifié sur place. Deux passages donnent les mêmes octets : après un relevé sans changement, `git diff` est vide. Elle écrit aussi les dessins complets de kyfRev dans `artifacts/kyfrev/` (hors du dépôt), pour comparer à l'œil.

Pour suivre une version plus récente de kyfRev : changer le commit dans `SOURCE.json`, relancer, lire le `git diff`.

## Lire un témoin

- `route` : `null` pour un câble droit, courbe ou à points de passage. Un décalage absent du moteur est écrit `0`.
- `ecart` : la place parmi les câbles parallèles, avant l'éventail. Son signe dépend du sens du câble.
- `trace` : l'axe du câble, éventail compris. `brins` : un trait par port d'un agrégat dessiné par un seul câble, 8 au plus.
- `chemins` : le chemin SVG de chaque trait d'un câble à angle, au dixième.
- `cercle` : porté par le premier câble du faisceau.
- `epaisseur`, `tirets` : ceux du dessin, après affinage des faisceaux.
- `visibles` : l'ordre de dessin.

Pour les étiquettes :

- `equipements` : le nom et l'adresse écrits, `null` si elle est masquée ou absente.
- `cables` : seulement ceux qui portent une étiquette, dans l'ordre du dessin. Un groupe a les siennes sur un seul câble.
- `ports` : les lignes des deux bouts. `vlan.entier` : le texte complet, s'il est coupé. `vlan.rang` : sa place dans une pile, de haut en bas.
- Le nom propre d'un câble (« Rocade ») n'est pas relevé : kyfTopo ne le montre pas encore.
- L'espace des milliers (« 10 000G ») est U+202F dans kyfRev. La police livrée ne l'a pas : kyfTopo écrit U+2009, et l'essai en tient compte.
- Le signe entre les deux bouts d'un câble (« 1/1 ↔ eth0 ») manque aussi à la police : kyfTopo écrit un tiret long, « 1/1 — eth0 », et l'essai en tient compte.

## Noter un écart voulu

Quand kyfTopo fait exprès autrement, l'écrire dans `ecarts.toml`, avec la raison. Un écart qui n'est plus vrai doit faire échouer l'essai.

```toml
[[ecart]]
cas = "agregat-cable-retourne"
cable = "l_02"          # absent : tout le cas
champ = "cercle"       # ou, pour une étiquette : nom, adresse, port-a, port-b, vlan
raison = "Un câble tiré dans l'autre sens reste dans le cercle de son agrégat."
```

## Pièges de portage

Constatés en changeant un seul point à la fois dans une copie du moteur, ou en comparant avec Rust : les cas cités changent.

| Piège | JavaScript | Rust | Exemple |
|---|---|---|---|
| Lire les nombres | exact | `serde_json` se trompe du dernier chiffre sans l'option `float_roundtrip` (environ 700 nombres sur 25 000 ici) | `agregat-12-ports` : `-9.267738528962303` lu `-9.267738528962305` |
| Demis négatifs | `Math.round(-500.5)` = −500 | `round` donne −501 ; écrire `(x + 0.5).floor()` | `coordonnees-negatives`, `l_01` : palier à −500 |
| Rangées du peigne | clé `Math.round(y)`, et −0 = 0 | −0,5 et 0,3 doivent tomber dans la même rangée | `peigne-rangee-a-la-demie` : paliers 72, 86, 71 |
| `toFixed(1)` | la demie exacte s'éloigne de zéro : 14,25 → `14.3` | `{:.1}` va au chiffre pair : 14,25 → `14.2` | `coude-meme-rangee`, `l_03` : `632.3` pour 632,25 |
| Zéro négatif | −0,04 → `-0.0`, mais −0 → `0.0` | les deux donnent `-0.0` | `coordonnees-decimales` : `M-0.0 717.8` ; aucun témoin ne contient de vrai −0 |
| `Math.hypot` | somme compensée, voir plus bas | `f64::hypot` et `sqrt(x² + y²)` diffèrent au dernier chiffre | `courbure-par-defaut`, `l_05` : `4.283254996948832`, et non `…831` ; `agregat-courbe-cercle-au-bout` : le cercle changerait de bout |
| `Math.atan2` | version de V8 | celle du système, différente au dernier chiffre une fois sur sept | `cercle.angle` : comparer avec une tolérance |
| Ordre d'une `Map` | celui de la première insertion | `HashMap` est quelconque, `BTreeMap` est trié | `ordre-des-paires` : la première paire tracée fait bouger les suivantes |
| `.sort()` sans fonction | ordre des caractères : `d_B` avant `d_a` | celui de `str`, donc le même pour ces identifiants | `ordre-des-identifiants`, `l_01` : L horizontal |
| `localeCompare` | ordre du dictionnaire : `d_a` avant `d_B` ; seulement dans le peigne | à écrire à part | `peigne-egalites`, `l_01` : arrivée à −15, et non −8 |
| Tri des routes | stable | `sort_by`, pas `sort_unstable_by` | `l-force-par-un-obstacle` : L vertical, essayé avant l'horizontal |
| Coûts égaux | la première route garde la place (`<`, jamais `<=`) | même comparaison | `l-force-par-un-obstacle`, `couts-egaux` |
| Objets sur plusieurs cases | comptés une fois par recherche | les compter deux fois change le coût | `ordre-des-paires`, `reseau-60` |
| Ordre des opérations | `-19.499999999999996` au lieu de `-19.5` | garder les mêmes opérations dans le même ordre, sans `mul_add` | `peigne-serveur-de-cote`, `l_03` |

`Math.hypot(x, y)` de V8, à reproduire tel quel. Cette écriture rend les mêmes nombres sur deux millions de tirages :

```
m = max(|x|, |y|) ; si m = 0, rendre 0
somme = 0 ; reste = 0
pour v dans (|x|, |y|), dans cet ordre :
    n = v / m ; t = n × n − reste ; p = somme + t
    reste = (p − somme) − t ; somme = p
rendre √somme × m
```

Deux comportements de kyfRev qui surprennent, relevés tels quels :

- `agregat-cable-retourne` : un câble d'agrégat tiré dans l'autre sens sort du faisceau. Il a son propre cercle, et tous les traits de l'agrégat à lui seul.
- `formes-propres` : trois câbles de formes différentes entre deux mêmes équipements se partagent quand même les écarts.
