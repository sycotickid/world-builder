//! Markdown chronicle export (SPEC §6.10.1, §8). Depth follows the population tier.

use std::fmt::Write as _;

use crate::config::PopulationDetail;

use super::eras::{Cause, Era};
use super::{People, SettlementTier};

fn kyr(t: f32) -> String {
    if t.abs() < 0.05 {
        "present".into()
    } else {
        format!("{t:.1} kyr BP")
    }
}

fn people_count(p: f64) -> String {
    if p >= 1e9 {
        format!("{:.2} billion", p / 1e9)
    } else if p >= 1e6 {
        format!("{:.1} million", p / 1e6)
    } else if p >= 1e3 {
        format!("{:.1} thousand", p / 1e3)
    } else {
        format!("{p:.0}")
    }
}

fn era_line(out: &mut String, e: &Era, level: &str) {
    let _ = writeln!(
        out,
        "{level} {} ({} – {})\n\n*{}*. {}\n",
        e.name,
        kyr(e.start_kyr_bp),
        kyr(e.end_kyr_bp),
        e.kind.label(),
        e.summary
    );
}

pub fn markdown(p: &People) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Chronicle\n");
    let _ = writeln!(
        out,
        "{} years of history, from {} to the present. {} people live in the world today.\n",
        (p.start_kyr_bp * 1000.0).round(),
        kyr(p.start_kyr_bp),
        people_count(p.total_population)
    );
    if !p.warnings.is_empty() {
        let _ = writeln!(out, "> **Warnings:** {}\n", p.warnings.join("; "));
    }
    let Some(eras) = &p.eras else {
        let _ = writeln!(out, "_Historical eras were not computed._");
        return out;
    };
    let _ = writeln!(out, "## Ages of the world\n");
    for e in &eras.global {
        era_line(&mut out, e, "###");
        for c in &e.causes {
            if let Cause::Landfall { index } = c
                && let Some(x) = p.crossings.get(*index as usize)
            {
                let _ = writeln!(
                    out,
                    "- Seafarers crossed {:.0} km of open sea to new shores ({}).",
                    x.distance_km,
                    kyr(x.kyr_bp)
                );
            }
        }
    }
    if p.detail >= PopulationDetail::Medium && !p.settlements.is_empty() {
        let _ = writeln!(out, "## Settlements\n");
        let mut cities: Vec<_> = p
            .settlements
            .iter()
            .filter(|s| s.tier == SettlementTier::City && !s.ruin)
            .collect();
        cities.sort_by_key(|a| a.rank);
        for s in cities.iter().take(12) {
            let colony = s
                .colony_of
                .and_then(|c| p.settlements.get(c as usize))
                .map(|c| format!(", a colony of {}", c.name))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- **{}**: {} people, founded {}{colony}.",
                s.name,
                people_count(f64::from(s.population)),
                kyr(s.founded_kyr_bp)
            );
        }
        let ruins: Vec<_> = p.settlements.iter().filter(|s| s.ruin).collect();
        if !ruins.is_empty() {
            let _ = writeln!(out, "\n{} sites lie in ruins. The oldest:\n", ruins.len());
            for s in ruins.iter().take(8) {
                let _ = writeln!(
                    out,
                    "- {} (settled {}, abandoned {}).",
                    s.name,
                    kyr(s.founded_kyr_bp),
                    kyr(s.abandoned_kyr_bp.unwrap_or(0.0))
                );
            }
        }
        let _ = writeln!(out);
    }
    if p.detail >= PopulationDetail::High {
        if !p.regions.is_empty() {
            let _ = writeln!(out, "## Lands and peoples\n");
            for g in &p.regions {
                let folk = p
                    .cultures
                    .get(usize::from(g.culture))
                    .map_or("", |c| c.name.as_str());
                let _ = writeln!(
                    out,
                    "### {}\n\nHome of the {folk}; {} people.\n",
                    g.name,
                    people_count(g.population)
                );
                if let Some(re) = eras.regional.iter().find(|r| r.region == g.id) {
                    for e in &re.eras {
                        let _ = writeln!(
                            out,
                            "- **{}** ({} – {}): {}",
                            e.name,
                            kyr(e.start_kyr_bp),
                            kyr(e.end_kyr_bp),
                            e.summary
                        );
                    }
                    let _ = writeln!(out);
                }
            }
        }
        if p.detail == PopulationDetail::Extreme {
            let _ = writeln!(out, "## The tree of peoples\n");
            for c in &p.cultures {
                let indent = "  ".repeat(usize::from(c.depth.min(8)));
                let fate = match (c.extinct_kyr_bp, c.absorbed_into) {
                    (Some(t), Some(a)) => format!(
                        ", absorbed into the {} {}",
                        p.cultures
                            .get(usize::from(a))
                            .map_or("", |x| x.name.as_str()),
                        kyr(t)
                    ),
                    (Some(t), None) => format!(", vanished {}", kyr(t)),
                    _ => format!(", {} today", people_count(c.population)),
                };
                let _ = writeln!(
                    out,
                    "{indent}- **{}** (from {}){fate}",
                    c.name,
                    kyr(c.founded_kyr_bp)
                );
            }
            let _ = writeln!(out);
            if !p.migrations.is_empty() {
                let _ = writeln!(out, "## Great migrations\n");
                for m in &p.migrations {
                    let _ = writeln!(
                        out,
                        "- **{}**: {:.0} km, {} – {}{}.",
                        m.name,
                        m.distance_km,
                        kyr(m.start_kyr_bp),
                        kyr(m.end_kyr_bp),
                        if m.sea_crossing {
                            ", across the sea"
                        } else {
                            ""
                        }
                    );
                }
                let _ = writeln!(out);
            }
            let renamed: Vec<_> = p
                .settlements
                .iter()
                .filter(|s| s.names_by_era.iter().any(|n| !n.is_empty() && *n != s.name))
                .take(10)
                .collect();
            if !renamed.is_empty() {
                let _ = writeln!(out, "## Names through the ages\n");
                for s in renamed {
                    let forms: Vec<String> = s
                        .names_by_era
                        .iter()
                        .zip(&eras.global)
                        .filter(|(n, _)| !n.is_empty())
                        .map(|(n, e)| format!("{n} ({})", e.name))
                        .collect();
                    let _ = writeln!(out, "- {}: {}", s.name, forms.join(" → "));
                }
                let _ = writeln!(out);
            }
        }
        if !eras.events.is_empty() {
            let _ = writeln!(out, "## Event log\n");
            for e in &eras.events {
                let _ = writeln!(out, "- **{}**: {}", kyr(e.kyr_bp), e.text);
            }
            let _ = writeln!(out);
        }
    } else if !eras.events.is_empty() {
        let _ = writeln!(out, "## Notable foundings and abandonments\n");
        for e in eras.events.iter().take(40) {
            let _ = writeln!(out, "- **{}**: {}", kyr(e.kyr_bp), e.text);
        }
    }
    out
}
