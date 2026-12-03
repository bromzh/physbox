"""Export the light-baryon catalog from the PDG 2026.0 SQLite file.

Usage: python scripts/export_light_baryons.py pdg-2026.0.sqlite
Data: https://pdg.lbl.gov/2026/api/index.html (PDG, CC BY 4.0).
"""

import csv
import math
import re
import sqlite3
import sys
from collections import defaultdict
from dataclasses import dataclass
from fractions import Fraction
from itertools import product
from pathlib import Path

# The 3- and 4-star states in rpp2026-qtab-baryons.pdf, grouped by family.
ESTABLISHED = {
    "N": ([1700, 1875, 1880, 2060, 2100, 2120, 2600],
          [1440, 1520, 1535, 1650, 1675, 1680, 1710, 1720, 1895, 1900, 2190, 2220, 2250]),
    "Delta": ([1900, 1920, 1930, 2200], [1232, 1600, 1620, 1700, 1905, 1910, 1950, 2420]),
    "Lambda": ([1800, 1810, 2110, 2350], [1405, 1520, 1600, 1670, 1690, 1820, 1830, 1890, 2100]),
    "Sigma": ([1660, 1750, 1910], [1385, 1670, 1775, 1915, 2030]),
    "Xi": ([1690, 1820, 1950, 2030], [1530]),
    "Omega": ([2012, 2250], []),
}
GROUND = {
    "p": "N", "n": "N", "Lambda0": "Lambda",
    "Sigma+": "Sigma", "Sigma0": "Sigma", "Sigma-": "Sigma",
    "Xi0": "Xi", "Xi-": "Xi", "Omega-": "Omega",
}
# Twice isospin and strangeness are constant within each family.
QUANTUM = {
    "N": (1, 0), "Delta": (3, 0), "Lambda": (0, -1),
    "Sigma": (2, -1), "Xi": (1, -2), "Omega": (0, -3),
}


@dataclass(frozen=True)
class Particle:
    """Quantum numbers needed to resolve a charge-summed decay."""

    key: str
    mass: float
    charge: int
    isospin: int = 0
    strange: int = 0
    baryon: int = 0
    electron: int = 0
    muon: int = 0

    @property
    def i3(self):
        return 2 * self.charge - self.baryon - self.strange


# Meson masses in MeV. The mass of the broad f0(500) is a representative pole value.
# Neutral kaons here are flavor states. The symbol and TeX label are for the app.
MESONS = [
    ("pi+", "pi", "π+", r"\pi^+", 139.57039, 1, 2, 0),
    ("pi0", "pi", "π0", r"\pi^0", 134.9768, 0, 2, 0),
    ("pi-", "pi", "π-", r"\pi^-", 139.57039, -1, 2, 0),
    ("K+", "K", "K+", "K^+", 493.677, 1, 1, 1),
    ("K0", "K", "K0", "K^0", 497.611, 0, 1, 1),
    ("K-", "Kbar", "K-", "K^-", 493.677, -1, 1, -1),
    ("Kbar0", "Kbar", "anti-K0", r"\bar{K}^0", 497.611, 0, 1, -1),
    ("eta", "eta", "η", r"\eta", 547.862, 0, 0, 0),
    ("eta^'", "eta^'", "η′", r"\eta'", 957.78, 0, 0, 0),
    ("rho+", "rho", "ρ+", r"\rho^+", 775.11, 1, 2, 0),
    ("rho0", "rho", "ρ0", r"\rho^0", 775.26, 0, 2, 0),
    ("rho-", "rho", "ρ-", r"\rho^-", 775.11, -1, 2, 0),
    ("omega", "omega", "ω", r"\omega", 782.66, 0, 0, 0),
    ("phi", "phi", "φ", r"\phi", 1019.461, 0, 0, 0),
    ("sigma", "sigma", "f₀(500)", "f_0(500)", 475.0, 0, 0, 0),
    ("K^*(892)+", "K^*(892)", "K*(892)+", "K^*(892)^+", 891.67, 1, 1, 1),
    ("K^*(892)0", "K^*(892)", "K*(892)0", "K^*(892)^0", 895.55, 0, 1, 1),
    ("K^*(892)-", "Kbar^*(892)", "K*(892)-", "K^*(892)^-", 891.67, -1, 1, -1),
    ("Kbar^*(892)0", "Kbar^*(892)", "anti-K*(892)0", r"\bar{K}^*(892)^0", 895.55, 0, 1, -1),
    ("a_0(980)+", "a_0(980)", "a₀(980)+", "a_0(980)^+", 980.0, 1, 2, 0),
    ("a_0(980)0", "a_0(980)", "a₀(980)0", "a_0(980)^0", 980.0, 0, 2, 0),
    ("a_0(980)-", "a_0(980)", "a₀(980)-", "a_0(980)^-", 980.0, -1, 2, 0),
]
LEPTONS_AND_PHOTON = [
    Particle("gamma", 0.0, 0),
    Particle("e-", 0.51099895, -1, electron=1),
    Particle("e+", 0.51099895, 1, electron=-1),
    Particle("nu_e", 0.0, 0, electron=1),
    Particle("nubar_e", 0.0, 0, electron=-1),
    Particle("mu-", 105.6583755, -1, muon=1),
    Particle("mu+", 105.6583755, 1, muon=-1),
    Particle("nu_mu", 0.0, 0, muon=1),
    Particle("nubar_mu", 0.0, 0, muon=-1),
]


def summary_value(db, pdgid, kind, charge):
    """Read a nominal value, preferring a charge-specific summary entry."""
    rows = db.execute(
        """
        WITH RECURSIVE properties(id) AS (
            SELECT id FROM pdgid WHERE pdgid=?
            UNION ALL SELECT i.id FROM pdgid i JOIN properties p ON p.id=i.parent_id
        )
        SELECT i.flags, d.value, d.display_value_text, d.unit_text
        FROM properties p JOIN pdgid i ON p.id=i.id JOIN pdgdata d ON d.pdgid_id=i.id
        WHERE i.data_type=? AND i.flags LIKE 'D%' AND d.in_summary_table=1
            AND COALESCE(d.limit_type,'') NOT IN ('L','U')
        ORDER BY i.sort, d.sort
        """,
        (pdgid, kind),
    )
    candidates = []
    expected_unit = {"M": "MeV", "G": "MeV", "T": "s"}[kind]
    for flags, value, display, unit in rows:
        if unit != expected_unit:
            continue
        if ("0" in flags and charge != 0
                or "+" in flags and charge < 1
                or "-" in flags and charge >= 0):
            continue
        if value is None:
            nominal = re.search(r"\(~\s*([\d.]+)", display or "")
            if nominal:
                value = float(nominal.group(1))
            else:
                interval = re.match(r"([\d.]+) to ([\d.]+)", display or "")
                if interval:
                    value = (float(interval.group(1)) + float(interval.group(2))) / 2
        if value is not None and value > 0:
            candidates.append((len(flags), value))
    return max(candidates, key=lambda pair: pair[0])[1] if candidates else None


def baryons(db):
    """Collect all charge components of the selected baryon multiplets."""
    selected = {
        f"{family}({level})": (family, stars, level)
        for family, groups in ESTABLISHED.items()
        for stars, levels in enumerate(groups, start=3)
        for level in levels
    }
    rows = db.execute(
        """
        SELECT i.pdgid, i.description, p.name, p.charge, p.quantum_j, p.quantum_p
        FROM pdgparticle p JOIN pdgid i ON i.id=p.pdgid_id
        WHERE i.flags='B' AND p.cc_type='P' ORDER BY i.sort, p.charge DESC
        """
    )
    for pdgid, description, key, charge, spin, parity in rows:
        charge = int(charge)
        if key in GROUND:
            family, stars, level = GROUND[key], 4, 0
        else:
            resonance = selected.get(description.removesuffix("-"))
            if resonance is None:
                continue
            family, stars, level = resonance
        mass = summary_value(db, pdgid, "M", charge) or level
        width = summary_value(db, pdgid, "G", charge)
        lifetime = summary_value(db, pdgid, "T", charge)
        iso, strange = QUANTUM[family]
        row = (key, family, level, charge, number(mass), spin or "?", parity or "?",
               stars, number(width), number(lifetime), pdgid)
        yield Particle(key, mass, charge, iso, strange, baryon=1), row


def couples(j1, m1, j2, m2, total):
    """Test a Clebsch–Gordan coefficient for a nonzero value in integer arithmetic."""
    if abs(m1 + m2) > total:
        return False
    a = (j1 + j2 - total) // 2
    b = (j1 - m1) // 2
    c = (j2 + m2) // 2
    d = (total - j2 + m1) // 2
    e = (total - j1 - m2) // 2
    terms = range(max(0, -d, -e), min(a, b, c) + 1)
    return sum(
        Fraction((-1) ** k, math.prod(math.factorial(n) for n in (k, a-k, b-k, c-k, d+k, e+k)))
        for k in terms
    ) != 0


def strong_isospin(parent, products):
    """Find a coupling of all daughter isospins with the parent's I and I3."""
    spins = {products[0].isospin}
    projection = products[0].i3
    for particle in products[1:]:
        spins = {
            total
            for spin in spins
            for total in range(abs(spin - particle.isospin), spin + particle.isospin + 1, 2)
            if couples(spin, projection, particle.isospin, particle.i3, total)
        }
        projection += particle.i3
    return parent.isospin in spins and projection == parent.i3


def channel_rows(db, pdgid, aliases):
    """Read exclusive summary modes with a measured fraction or a seen signal."""
    rows = db.execute(
        """
        SELECT DISTINCT i.id, i.pdgid, i.sort FROM pdgid i
        JOIN pdgdata d ON d.pdgid_id=i.id AND d.in_summary_table=1
        WHERE i.pdgid LIKE ? AND i.data_type LIKE 'BFX%'
          AND COALESCE(d.limit_type,'') NOT IN ('U','L')
          AND COALESCE(d.display_value_text,'') <> ''
          AND d.display_value_text NOT LIKE '%possibly%'
          AND d.display_value_text NOT LIKE '%not seen%'
        ORDER BY i.sort
        """,
        (pdgid + ".%",),
    )
    for mode, source, _ in rows:
        labels = []
        for name, count in db.execute(
            "SELECT name,multiplier FROM pdgdecay WHERE pdgid_id=? AND is_outgoing=1 ORDER BY sort",
            (mode,),
        ):
            # A partial wave or helicity is sometimes stored as one combined item.
            name = name.split(",", 1)[0].split(" (not ", 1)[0].strip()
            labels.extend(([name] if name in aliases else name.split()) * count)
        if len(labels) >= 2 and all(label in aliases for label in labels):
            yield source, (aliases[label] for label in labels)


def decay_modes(db, baryon_rows):
    """Resolve charges, filter thresholds, and keep one entry per final state."""
    aliases = defaultdict(list)
    for part, row in baryon_rows:
        _, family, level, *_ = row
        group = f"{family}({level})" if level else family
        aliases[part.key].append(part)
        aliases[group].append(part)
    aliases["Delta"] = aliases["Delta(1232)"]
    for key, group, _, _, mass, charge, iso, strange in MESONS:
        part = Particle(key, mass, charge, iso, strange)
        aliases[key].append(part)
        if group != key:
            aliases[group].append(part)
    for part in LEPTONS_AND_PHOTON:
        aliases[part.key].append(part)

    for parent, row in baryon_rows:
        level, pdgid = row[2], row[-1]
        if parent.key == "p":
            continue
        accepted = set()
        for source, candidates in channel_rows(db, pdgid, aliases):
            for daughters in product(*candidates):
                kind = "W" if not level and parent.key != "Sigma0" else "S"
                if kind == "S" and any(p in LEPTONS_AND_PHOTON for p in daughters):
                    kind = "E"
                if (sum(p.baryon for p in daughters) != 1
                        or sum(p.charge for p in daughters) != parent.charge
                        or sum(p.mass for p in daughters) >= parent.mass
                        or sum(p.electron for p in daughters) != 0
                        or sum(p.muon for p in daughters) != 0):
                    continue
                strange_change = sum(p.strange for p in daughters) - parent.strange
                if abs(strange_change) > (1 if kind == "W" else 0):
                    continue
                ordered = sorted(daughters, key=lambda p: -p.baryon)
                if kind == "S" and not strong_isospin(parent, ordered):
                    continue
                keys = [p.key for p in ordered]
                identity = tuple(sorted(keys))
                if identity not in accepted:
                    accepted.add(identity)
                    yield parent.key, kind, source, " ".join(keys)
        if not accepted:
            raise ValueError(f"No open, supported decay for {parent.key} ({pdgid})")


def number(value):
    """Keep significant digits without exporting SQLite's float noise."""
    return "" if value is None else f"{value:.12g}"


def write_table(path, header, rows):
    """Write a reproducible UTF-8 table with a schema header."""
    with path.open("w", encoding="utf-8", newline="") as output:
        writer = csv.writer(output, delimiter="\t", lineterminator="\n")
        writer.writerow(header)
        writer.writerows(rows)


def main(database):
    """Export only the data used by the app, with PDG identifiers for traceability."""
    with sqlite3.connect(Path(database).resolve().as_uri() + "?mode=ro", uri=True) as db:
        rows = list(baryons(db))
        modes = list(decay_modes(db, rows))
    if len(rows) != 146:
        raise ValueError(f"Expected 146 charge states, found {len(rows)}")
    data = Path(__file__).resolve().parents[1] / "crates" / "hadron" / "data"
    data.mkdir(exist_ok=True)
    write_table(data / "baryons.tsv",
                ("key", "family", "level", "charge", "mass_MeV", "J", "P", "stars", "width_MeV", "life_s", "PDG"),
                (row for _, row in rows))
    write_table(data / "mesons.tsv", ("key", "name", "tex", "mass_MeV", "charge", "strangeness"),
                ((key, name, tex, mass, charge, strange) for key, _, name, tex, mass, charge, _, strange in MESONS))
    write_table(data / "decays.tsv", ("parent", "interaction", "PDG_mode", "products"), modes)
    print(f"Exported {len(rows)} baryon states and {len(modes)} decay channels.")


if __name__ == "__main__":
    main(sys.argv[1])
