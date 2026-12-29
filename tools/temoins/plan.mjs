// Petit atelier : écrire un schéma d'essai en quelques lignes. Chaque câble a ses deux ports à lui, créés au passage.

export class Plan {
  constructor(titre, reglages = {}) {
    this.schema = {
      format: 2,
      id: "",
      titre,
      modeles: [],
      equipements: [],
      liens: [],
      relations: [],
      vlans: [],
      agregats: [],
      groupes: [],
      annotations: [],
      vue: "physique",
      ...reglages,
    };
  }

  /** Un équipement ; `position` est son centre. */
  poser(id, type, x, y, taille) {
    this.schema.equipements.push({
      id,
      type,
      nom: id.replace(/^d_/, ""),
      statut: "actif",
      tags: [],
      proprietes: {},
      membres: [{ numero: 1, groupes: [] }],
      interfaces: [],
      position: { x, y },
      ...(taille ? { taille } : {}),
    });
    return id;
  }

  /** Un port de plus sur un équipement ; rend son identifiant. */
  port(id) {
    const { interfaces } = this.schema.equipements.find((e) => e.id === id);
    const numero = interfaces.length + 1;
    interfaces.push({ id: `i_${numero}`, nom: `${numero}`, genre: "cuivre", nature: "physique", admin: "actif", macs: [], adresses: [] });
    return `i_${numero}`;
  }

  /** Une interface nommée ; `reste` : vitesse, vlan, adresses… Rend son identifiant. */
  interface(id, nom, reste = {}) {
    const cle = this.port(id);
    Object.assign(this.schema.equipements.find((e) => e.id === id).interfaces.at(-1), { nom }, reste);
    return cle;
  }

  /** Un câble de `a` à `b` ; `reste` : forme, points, palier, courbure, support, et au besoin les ports `pa`, `pb`. */
  cabler(a, b, { id, pa, pb, ...reste } = {}) {
    const lien = {
      id: id ?? `l_${String(this.schema.liens.length + 1).padStart(2, "0")}`,
      a: { equipement: a, interface: pa ?? this.port(a) },
      b: { equipement: b, interface: pb ?? this.port(b) },
      support: "cuivre",
      statut: "actif",
      points: [],
      ...reste,
    };
    this.schema.liens.push(lien);
    return lien.id;
  }

  /** Un agrégat de `nombre` ports neufs sur un équipement ; rend ses ports. */
  agreger(equipement, nombre) {
    const membres = Array.from({ length: nombre }, () => this.port(equipement));
    const { agregats } = this.schema;
    agregats.push({ id: `a_${agregats.length + 1}`, equipement, nom: `Trk${agregats.length + 1}`, mode: "lacp", membres });
    return membres;
  }

  /** Un agrégat de `ports` ports aux deux bouts, dessiné par un seul câble. */
  cablerAgregat(a, b, ports, reste = {}) {
    const [pa] = this.agreger(a, ports);
    const [pb] = this.agreger(b, ports);
    return this.cabler(a, b, { pa, pb, ...reste });
  }
}

export const FORMES = ["droite", "coudee", "courbe"];

/** Le même essai pour les trois tracés, côte à côte : `dessiner(forme, x, rang)`. */
export function troisFormes(titre, dessiner, pas = 400) {
  const plan = new Plan(titre);
  FORMES.forEach((forme, rang) => dessiner(plan, forme, rang * pas, rang + 1));
  return plan;
}
