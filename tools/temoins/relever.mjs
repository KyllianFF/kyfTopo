// Relève ce que le moteur de kyfRev calcule vraiment pour les câbles et les textes de leurs étiquettes, deux fichiers par cas.
//
//   node tools/temoins/relever.mjs <dossier de kyfRev> [dossier de sortie]
//
// `cargo xtask temoins <dossier de kyfRev>` le lance après avoir vérifié le commit. Voir testdata/temoins/README.md.

import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { CAS } from "./cas.mjs";
import { CAS_ETIQUETTES } from "./cas-etiquettes.mjs";
import { avecIdentifiantsFixes, chargerMoteur } from "./moteur.mjs";

const racine = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const source = JSON.parse(readFileSync(join(racine, "testdata/temoins/SOURCE.json"), "utf8"));
const [kyfrev, sortie = join(racine, "testdata/temoins")] = process.argv.slice(2);
if (!kyfrev) {
  console.error("usage : node tools/temoins/relever.mjs <dossier de kyfRev> [dossier de sortie]");
  process.exit(2);
}
const majeure = Number(process.versions.node.split(".")[0]);
if (majeure !== source.node) console.warn(`Node ${majeure}, attendu ${source.node} : comparer les témoins avant de les garder.`);

const moteur = await chargerMoteur(join(resolve(kyfrev), source.dossier));
const PHYSIQUE = moteur.vue("physique");

const couple = (p) => [p.x, p.y];

/** Ce que le moteur calcule pour un schéma, relu d'abord comme un fichier : ses nombres sont ceux du témoin. */
function relever(cas, brut) {
  const texte = moteur.ecrireSchema(brut);
  const { schema, erreurs } = moteur.lireSchema(texte);
  if (erreurs.length > 0) throw new Error(`${cas} : ${erreurs.join(" ")}`);
  const page = moteur.mettreEnPage(schema, PHYSIQUE, new Set());
  const liens = moteur.liensVisibles(schema, PHYSIQUE);
  const ecarts = moteur.ecartsParalleles(liens, moteur.faisceauxDe(schema, liens));
  const cables = page.liens.map((c) => ({
    id: c.lien.id,
    coude: c.coude,
    courbe: c.courbe,
    route: c.route
      ? {
          forme: c.route.forme,
          depart: c.route.depart ?? 0,
          arrivee: c.route.arrivee ?? 0,
          milieu: c.route.milieu ?? 0,
          ...(c.route.palier === undefined ? {} : { palier: c.route.palier }),
        }
      : null,
    ecart: ecarts.get(c.lien.id) ?? 0,
    trace: c.trace.map(couple),
    brins: c.brins ? c.brins.map((b) => b.map(couple)) : null,
    chemins: c.chemins ?? null,
    cercle: c.cercle ? { x: c.cercle.x, y: c.cercle.y, angle: c.cercle.angle, rx: c.cercle.rx, ry: c.cercle.ry } : null,
    epaisseur: c.trait.epaisseur,
    tirets: c.trait.tirets ?? null,
    support: c.lien.support,
  }));
  return { cas, schema: JSON.parse(texte), cables, visibles: liens.map((l) => l.id), etiquettes: releverEtiquettes(schema, page) };
}

/** Les textes d'un schéma, sans leur place : sous chaque équipement, et sur chaque câble qui en porte. */
function releverEtiquettes(schema, page) {
  // Les pilules d'une même pile sont posées de haut en bas : leur hauteur dit leur rang.
  const piles = new Map();
  for (const [id, posees] of page.etiquettes) {
    const vlan = posees.find((e) => e.cle === "vlan");
    const cle = page.paralleles.get(id);
    if (vlan && cle) piles.set(cle, [...(piles.get(cle) ?? []), { id, y: vlan.y }].sort((a, b) => a.y - b.y));
  }
  const cables = page.liens.flatMap(({ lien }) => {
    const posees = page.etiquettes.get(lien.id) ?? [];
    const de = (cle) => posees.find((e) => e.cle === cle);
    const port = (e) => (e ? (e.lignes ?? [e.texte]) : null);
    const [a, b, vlan] = [port(de("port-a")), port(de("port-b")), de("vlan")];
    if (!a && !b && !vlan) return [];
    const pile = piles.get(page.paralleles.get(lien.id)) ?? [];
    return [
      {
        id: lien.id,
        ports: [a, b],
        vlan: vlan
          ? {
              texte: vlan.texte,
              entier: vlan.titre ?? null,
              couleur: vlan.couleur ?? null,
              rang: pile.length > 1 ? pile.findIndex((p) => p.id === lien.id) : null,
            }
          : null,
      },
    ];
  });
  const equipements = schema.equipements.map((e) => ({
    id: e.id,
    nom: e.nom,
    adresse: (page.affichage.adresses && moteur.adresseAffichee(e)) || null,
  }));
  return { equipements, cables };
}

const liste = (valeurs, retrait) =>
  valeurs.length === 0 ? "[]" : `[\n${valeurs.map((v) => `${retrait}  ${JSON.stringify(v)}`).join(",\n")}\n${retrait}]`;

/** Les étiquettes d'un témoin. Son schéma est celui de `cables/`. */
const ecrireEtiquettes = ({ cas, etiquettes }) =>
  [
    "{",
    `  "cas": ${JSON.stringify(cas)},`,
    `  "equipements": ${liste(etiquettes.equipements, "  ")},`,
    `  "cables": ${liste(etiquettes.cables, "  ")}`,
    "}\n",
  ].join("\n");

/** Le JSON d'un témoin : un équipement, un câble par ligne, pour qu'une différence se lise. */
function ecrire(temoin) {
  const schema = Object.entries(temoin.schema).map(
    ([cle, v]) => `    ${JSON.stringify(cle)}: ${Array.isArray(v) ? liste(v, "    ") : JSON.stringify(v)}`,
  );
  return [
    "{",
    `  "cas": ${JSON.stringify(temoin.cas)},`,
    `  "schema": {\n${schema.join(",\n")}\n  },`,
    `  "cables": ${liste(temoin.cables, "  ")},`,
    `  "visibles": ${JSON.stringify(temoin.visibles)}`,
    "}\n",
  ].join("\n");
}

const temoins = [];
const rates = [];
const dessins = new Map();
// Les modèles de kyfRev, et l'exemple de kyfTopo : tels quels, puis à angle, puis en peigne.
const exemples = [
  ...moteur.MODELES_INTEGRES.map((m) => [m.id, avecIdentifiantsFixes(m.id, m.construire)]),
  ["siege", moteur.lireSchema(readFileSync(join(racine, "assets/samples/siege.json"), "utf8")).schema],
];
for (const [nom, schema] of exemples) {
  temoins.push(relever(nom, schema));
  if (!schema.cablesCoudes) temoins.push(relever(`${nom}-a-angle`, { ...schema, cablesCoudes: true, cablesCourbes: undefined, cablesEnPeigne: undefined }));
  temoins.push(relever(`${nom}-en-peigne`, { ...schema, cablesCoudes: true, cablesCourbes: undefined, cablesEnPeigne: true }));
  dessins.set(nom, moteur.dessinerSchema(schema, { vue: PHYSIQUE }));
}
for (const cas of [...CAS, ...CAS_ETIQUETTES]) {
  const temoin = relever(cas.nom, cas.construire());
  if (!cas.verifier(temoin)) rates.push(cas.nom);
  temoins.push(temoin);
}

if (rates.length > 0) throw new Error(`ces cas ne montrent pas ce qu'ils annoncent : ${rates.join(", ")}`);

const noms = new Set(temoins.map((t) => `${t.cas}.json`));
if (noms.size !== temoins.length) throw new Error("deux cas portent le même nom");
let octets = 0;
for (const [dossier, texteDe] of [
  ["cables", ecrire],
  ["etiquettes", ecrireEtiquettes],
]) {
  const cible = join(sortie, dossier);
  mkdirSync(cible, { recursive: true });
  for (const temoin of temoins) {
    const texte = texteDe(temoin);
    octets += Buffer.byteLength(texte);
    writeFileSync(join(cible, `${temoin.cas}.json`), texte);
  }
  for (const nom of readdirSync(cible)) if (nom.endsWith(".json") && !noms.has(nom)) rmSync(join(cible, nom));
}
// Le dessin entier, par kyfRev lui-même : pour comparer à l'œil, hors du dépôt.
const galerie = join(racine, "artifacts/kyfrev");
mkdirSync(galerie, { recursive: true });
for (const [nom, svg] of dessins) writeFileSync(join(galerie, `${nom}.svg`), svg);
console.log(`${temoins.length} témoins, ${(octets / 1024).toFixed(0)} Kio ; ${dessins.size} dessins dans artifacts/kyfrev`);
