"""Export PDG 2026 branching weights for supported, non-overlapping channels.

Usage: python scripts/export_branching.py target/pdg-2026.0.sqlite
PDG CC BY 4.0: https://pdg.lbl.gov/2026/api/index.html
Unmeasured charge-resolved multibody fractions are deliberately left blank.
"""
import csv
import math
import re
import sqlite3
import sys
from collections import Counter
from fractions import Fraction
from pathlib import Path
from export_light_baryons import baryons, MESONS

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / 'crates/hadron/data'


def value(db, pdg):
    """Measured nominal fraction, or explicitly labelled midpoint of a PDG range."""
    rows = db.execute("""SELECT value,display_value_text FROM pdgdata
        WHERE pdgid=? AND in_summary_table=1 AND coalesce(limit_type,'') NOT IN ('U','L')
        ORDER BY sort""", (pdg,)).fetchall()
    for number, text in rows:
        if number is not None and number > 0:
            return number, 'PDG'
        interval = re.fullmatch(r'([\d.]+)\s*(?:--|to)\s*([\d.]+)', text)
        if interval:
            return sum(map(float, interval.groups())) / 200, 'range'
        if '100' in text:
            return 1., 'nominal'
    return None, 'unknown'


def cg2(j1, m1, j2, m2, j, m):
    """Squared Clebsch-Gordan coefficient; all angular momenta are doubled."""
    if m1 + m2 != m or abs(m) > j:
        return 0.
    a, b, c = (j1+j2-j)//2, (j1-m1)//2, (j2+m2)//2
    d, e = (j-j2+m1)//2, (j-j1-m2)//2
    f = math.factorial
    series = sum(Fraction((-1)**k, math.prod(f(n) for n in (k,a-k,b-k,c-k,d+k,e+k)))
                 for k in range(max(0,-d,-e), min(a,b,c)+1))
    prefactor = Fraction((j+1)*f((j+j1-j2)//2)*f((j-j1+j2)//2)*f(a), f((j1+j2+j)//2+1))
    prefactor *= math.prod(f(n) for n in ((j+m)//2,(j-m)//2,(j1-m1)//2,(j1+m1)//2,(j2-m2)//2,(j2+m2)//2))
    return float(prefactor * series**2)


def main(path):
    """Keep source identifiers beside every weight for auditing and reproduction."""
    db = sqlite3.connect(path)
    particles = {p.key: p for p, _ in baryons(db)}
    from export_light_baryons import Particle
    for key, _, _, _, mass, charge, iso, strange in MESONS:
        particles[key] = Particle(key, mass, charge, iso, strange)
    rows = list(csv.DictReader((DATA/'decays.tsv').open(), delimiter='\t'))
    counts = Counter((r['parent'], r['PDG_mode']) for r in rows)
    output = []
    for r in rows:
        parent, source, products = r['parent'], r['PDG_mode'], r['products']
        weight, quality = value(db, source)
        keys = products.split()
        if counts[parent, source] > 1:
            if r['interaction'] == 'S' and len(keys) == 2:
                p, a, b = particles[parent], particles[keys[0]], particles[keys[1]]
                weight = None if weight is None else weight * cg2(a.isospin,a.i3,b.isospin,b.i3,p.isospin,p.i3)
                quality += '+CG'
            else:
                weight, quality = None, 'unresolved-charge'
        output.append((parent, '-', products, weight, quality, source))

    # Explicit mapping prevents confusing inclusive radiative submodes with exclusive modes.
    mapping = {
        'pi+': ['S008.1','S008.2'], 'pi-': ['S008.1','S008.2'],
        'pi0': ['S009.1','S009.2'],
        'K+': ['S010.1','S010.2','S010.3','S010.6','S010.5','S010.4'],
        'K-': ['S010.1','S010.2','S010.3','S010.6','S010.5','S010.4'],
        'K0': ['S012.1','S012.2','S013.4','S013.4','S013.1','S013.3','S013.3','S013.2'],
        'Kbar0': ['S012.1','S012.2','S013.4','S013.4','S013.1','S013.3','S013.3','S013.2'],
        'eta': ['S014.1','S014.2','S014.3','S014.4'],
        "eta^'": ['M002.1','M002.2','M002.9','M002.7','M002.6'],
        'rho+': ['M009.11','M009.3'], 'rho-': ['M009.11','M009.3'],
        'rho0': ['M009.12','M009.40','M009.4'],
        'omega': ['M001.1','M001.3'], 'phi': ['M004.1','M004.24','M004.4','M004.2'],
        'K^*(892)+': ['M018.1','M018.1','M018.3'],
        'K^*(892)-': ['M018.1','M018.1','M018.3'],
        'K^*(892)0': ['M018.1','M018.1','M018.4'],
        'Kbar^*(892)0': ['M018.1','M018.1','M018.4'],
        'sigma': ['M014.1','M014.1','M014.5'],
        'a_0(980)+':['M036.1'], 'a_0(980)0':['M036.1','M036.5'], 'a_0(980)-':['M036.1'],
    }
    indices = Counter()
    for r in csv.DictReader((DATA/'meson_decays.tsv').open(), delimiter='\t'):
        parent = r['parent']; index = indices[parent]; indices[parent] += 1
        source = mapping[parent][index]
        weight, quality = value(db, source)
        if parent == 'sigma' or parent.startswith('a_0(980)'):
            # PDG lists these as seen, not measured exclusive branching fractions.
            # At fixed nominal mass use the dominant OPEN strong sector, labelled model.
            if r['force'] == 'S':
                if parent == 'sigma':
                    masses = {key: mass for key,_,_,_,mass,*_ in MESONS}
                    mass = masses['sigma']
                    charged = math.sqrt(mass*mass/4-masses['pi+']**2)
                    neutral = math.sqrt(mass*mass/4-masses['pi0']**2)
                    weight = (2*charged if index == 0 else neutral)/(2*charged+neutral)
                else:
                    weight = 1.0  # KK and eta-prime pi are closed at M=980 MeV.
                quality = 'nominal open-strong saturation; isospin+phase-space'
            else:
                weight, quality = None, 'unknown'
        else:
            assert weight is not None, (source, parent)
        if parent in ('K0','Kbar0') and source in ('S013.4','S013.3'): weight /= 2
        if parent.startswith(('K^*','Kbar^*')) and source == 'M018.1':
            weight *= 2/3 if index == 0 else 1/3
            quality += '+CG'
        output.append((parent, r['via'], r['products'], weight, quality, source))

    # Disjoint exclusive tau final states; do not add overlapping rho/a1 subchannels.
    tau = [
        ('S035.1','mu- nubar_mu nu_tau'), ('S035.2','e- nubar_e nu_tau'),
        ('S035.12','pi- nu_tau'), ('S035.7','K- nu_tau'),
        ('S035.16','pi- pi0 nu_tau'), ('S035.201','pi- pi0 pi0 nu_tau'),
        ('S035.258','pi- pi+ pi- nu_tau'), ('S035.262','pi- pi+ pi- pi0 nu_tau'),
    ]
    conjugates = {'mu-':'mu+','e-':'e+','pi-':'pi+','pi+':'pi-','K-':'K+',
                  'nubar_mu':'nu_mu','nubar_e':'nu_e','nu_tau':'nubar_tau','pi0':'pi0'}
    for source, products in tau:
        w, q = value(db, source)
        output.append(('tau-', '-', products, w, q, source))
        output.append(('tau+', '-', ' '.join(conjugates[p] for p in products.split()), w, q, source))
    with (DATA/'branching.tsv').open('w', encoding='utf-8', newline='') as f:
        writer = csv.writer(f, delimiter='\t', lineterminator='\n')
        writer.writerow(('parent','via','products','weight','quality','PDG'))
        writer.writerows((p,v,d,'' if w is None else f'{w:.12g}',q,s) for p,v,d,w,q,s in output)
    print(f'Exported {len(output)} branching rows')


if __name__ == '__main__':
    main(sys.argv[1])
