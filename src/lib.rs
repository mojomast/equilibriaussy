use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    Chore,
    Resource,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BidTable {
    pub items: Vec<String>,
    pub members: Vec<String>,
    /// bids[item][member]. For chores, lower is better (disutility). For resources, higher is better.
    pub bids: Vec<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Allocation {
    pub owner_by_item: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DivisionResult {
    pub allocation: Allocation,
    pub member_scores: Vec<f64>,
    pub fairness_score: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnvyReport {
    pub envy_pairs: Vec<(String, String, f64)>,
    pub is_envy_free: bool,
    pub is_pareto_efficient: bool,
    pub pareto_rank: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LedgerReport {
    pub totals: Vec<(String, f64)>,
    pub average: f64,
    pub spread: f64,
    pub warnings: Vec<String>,
    pub recommendation: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Compromise {
    pub option: String,
    pub utilities: Vec<(String, f64)>,
    pub min_normalized: f64,
    pub nash_product: f64,
    pub explanation: String,
}

pub fn parse_bid_csv_text(text: &str) -> Result<BidTable, String> {
    let rows = parse_csv(text);
    let rows: Vec<Vec<String>> = rows
        .into_iter()
        .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
        .collect();
    if rows.len() < 2 {
        return Err("CSV must have a header and at least one item row".into());
    }
    let header = &rows[0];
    if header.len() < 3 || header[0].trim().to_lowercase() != "item" {
        return Err("CSV header must be: item,<member1>,<member2>,...".into());
    }
    let members: Vec<String> = header[1..].iter().map(|s| s.trim().to_string()).collect();
    if members.iter().any(|m| m.is_empty()) {
        return Err("member names cannot be empty".into());
    }
    let mut items = Vec::new();
    let mut bids = Vec::new();
    for (line_idx, row) in rows.iter().enumerate().skip(1) {
        if row.len() != header.len() {
            return Err(format!(
                "row {} has {} columns but expected {}",
                line_idx + 1,
                row.len(),
                header.len()
            ));
        }
        let item = row[0].trim().to_string();
        if item.is_empty() {
            return Err(format!("row {} has empty item name", line_idx + 1));
        }
        let mut values = Vec::new();
        for cell in &row[1..] {
            values.push(
                cell.trim()
                    .parse::<f64>()
                    .map_err(|_| format!("invalid numeric bid '{}'", cell))?,
            );
        }
        items.push(item);
        bids.push(values);
    }
    Ok(BidTable {
        items,
        members,
        bids,
    })
}

pub fn read_bid_csv(path: impl AsRef<Path>) -> Result<BidTable, String> {
    let text = fs::read_to_string(path.as_ref()).map_err(|e| e.to_string())?;
    parse_bid_csv_text(&text)
}

pub fn divide(table: &BidTable, kind: ProblemKind) -> DivisionResult {
    let n = table.members.len();
    let mut owner_by_item = Vec::with_capacity(table.items.len());
    let mut member_scores = vec![0.0; n];
    for bids in &table.bids {
        let owner = match kind {
            ProblemKind::Chore => arg_min_with_load(bids, &member_scores),
            ProblemKind::Resource => arg_max_with_load(bids, &member_scores),
        };
        owner_by_item.push(owner);
        match kind {
            ProblemKind::Chore => member_scores[owner] -= bids[owner],
            ProblemKind::Resource => member_scores[owner] += bids[owner],
        }
    }
    let fairness_score = fairness_from_scores(&member_scores);
    DivisionResult {
        allocation: Allocation { owner_by_item },
        member_scores,
        fairness_score,
    }
}

fn arg_min_with_load(values: &[f64], scores: &[f64]) -> usize {
    (0..values.len())
        .min_by(|&a, &b| {
            values[a]
                .partial_cmp(&values[b])
                .unwrap()
                .then_with(|| scores[b].partial_cmp(&scores[a]).unwrap())
        })
        .unwrap_or(0)
}

fn arg_max_with_load(values: &[f64], scores: &[f64]) -> usize {
    (0..values.len())
        .max_by(|&a, &b| {
            values[a]
                .partial_cmp(&values[b])
                .unwrap()
                .then_with(|| scores[b].partial_cmp(&scores[a]).unwrap())
        })
        .unwrap_or(0)
}

pub fn score_allocation(table: &BidTable, allocation: &Allocation, kind: ProblemKind) -> Vec<f64> {
    let mut scores = vec![0.0; table.members.len()];
    for (item_idx, &owner) in allocation.owner_by_item.iter().enumerate() {
        match kind {
            ProblemKind::Chore => scores[owner] -= table.bids[item_idx][owner],
            ProblemKind::Resource => scores[owner] += table.bids[item_idx][owner],
        }
    }
    scores
}

pub fn envy_report(table: &BidTable, allocation: &Allocation, kind: ProblemKind) -> EnvyReport {
    let n = table.members.len();
    let mut envy_pairs = Vec::new();
    for i in 0..n {
        let own = bundle_utility(table, allocation, i, i, kind);
        for j in 0..n {
            if i == j {
                continue;
            }
            let others = bundle_utility(table, allocation, j, i, kind);
            if others > own + 1e-9 {
                envy_pairs.push((
                    table.members[i].clone(),
                    table.members[j].clone(),
                    others - own,
                ));
            }
        }
    }
    let all = enumerate_allocations(table.items.len(), n);
    let scores = score_allocation(table, allocation, kind);
    let mut dominated_by = 0;
    let mut rank = 1;
    for candidate in all {
        let cand_scores = score_allocation(table, &candidate, kind);
        if pareto_dominates(&cand_scores, &scores) {
            dominated_by += 1;
        }
        if sum_scores(&cand_scores) > sum_scores(&scores) + 1e-9 {
            rank += 1;
        }
    }
    EnvyReport {
        is_envy_free: envy_pairs.is_empty(),
        is_pareto_efficient: dominated_by == 0,
        envy_pairs,
        pareto_rank: rank,
    }
}

fn bundle_utility(
    table: &BidTable,
    allocation: &Allocation,
    owner: usize,
    viewer: usize,
    kind: ProblemKind,
) -> f64 {
    allocation
        .owner_by_item
        .iter()
        .enumerate()
        .filter_map(|(idx, &o)| {
            if o == owner {
                Some(match kind {
                    ProblemKind::Chore => -table.bids[idx][viewer],
                    ProblemKind::Resource => table.bids[idx][viewer],
                })
            } else {
                None
            }
        })
        .sum()
}

pub fn enumerate_allocations(items: usize, members: usize) -> Vec<Allocation> {
    if items == 0 || members == 0 {
        return Vec::new();
    }
    let total = members.pow(items as u32);
    let mut out = Vec::with_capacity(total);
    for mut code in 0..total {
        let mut owner_by_item = Vec::with_capacity(items);
        for _ in 0..items {
            owner_by_item.push(code % members);
            code /= members;
        }
        out.push(Allocation { owner_by_item });
    }
    out
}

fn pareto_dominates(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(x, y)| *x >= *y - 1e-9) && a.iter().zip(b).any(|(x, y)| *x > *y + 1e-9)
}

fn sum_scores(xs: &[f64]) -> f64 {
    xs.iter().sum()
}

pub fn bargaining_recommendation(table: &BidTable) -> Compromise {
    let mut best: Option<(usize, f64, f64, Vec<f64>)> = None;
    for (idx, utilities) in table.bids.iter().enumerate() {
        let normalized = normalize_row(utilities);
        let min_norm = normalized.iter().copied().fold(f64::INFINITY, f64::min);
        let product = normalized.iter().map(|v| v.max(0.001)).product::<f64>();
        let candidate = (idx, min_norm, product, utilities.clone());
        let better = best
            .as_ref()
            .map(|b| min_norm > b.1 + 1e-9 || ((min_norm - b.1).abs() < 1e-9 && product > b.2))
            .unwrap_or(true);
        if better {
            best = Some(candidate);
        }
    }
    let (idx, min_normalized, nash_product, raw) = best.expect("nonempty table");
    Compromise {
        option: table.items[idx].clone(),
        utilities: table.members.iter().cloned().zip(raw).collect(),
        min_normalized,
        nash_product,
        explanation:
            "maximizes the weakest normalized satisfaction, with Nash product as tie-breaker".into(),
    }
}

fn normalize_row(row: &[f64]) -> Vec<f64> {
    let min = row.iter().copied().fold(f64::INFINITY, f64::min);
    let max = row.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if (max - min).abs() < 1e-9 {
        vec![1.0; row.len()]
    } else {
        row.iter().map(|v| (v - min) / (max - min)).collect()
    }
}

pub fn ledger_from_csv_text(text: &str) -> Result<LedgerReport, String> {
    let rows = parse_csv(text);
    if rows.len() < 2 {
        return Err("ledger CSV must have header and rows".into());
    }
    let header = rows[0]
        .iter()
        .map(|s| s.trim().to_lowercase())
        .collect::<Vec<_>>();
    let member_col = header
        .iter()
        .position(|h| h == "member")
        .ok_or("ledger needs member column")?;
    let points_col = header
        .iter()
        .position(|h| h == "utility" || h == "points" || h == "score")
        .ok_or("ledger needs utility, points, or score column")?;
    let mut totals: HashMap<String, f64> = HashMap::new();
    for row in rows
        .iter()
        .skip(1)
        .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
    {
        if row.len() <= member_col || row.len() <= points_col {
            return Err("ledger row has too few columns".into());
        }
        let member = row[member_col].trim().to_string();
        let points = row[points_col]
            .trim()
            .parse::<f64>()
            .map_err(|_| "invalid ledger numeric score".to_string())?;
        *totals.entry(member).or_insert(0.0) += points;
    }
    let mut totals_vec: Vec<(String, f64)> = totals.into_iter().collect();
    totals_vec.sort_by(|a, b| a.0.cmp(&b.0));
    let average = totals_vec.iter().map(|(_, v)| *v).sum::<f64>() / totals_vec.len().max(1) as f64;
    let variance = totals_vec
        .iter()
        .map(|(_, v)| (*v - average).powi(2))
        .sum::<f64>()
        / totals_vec.len().max(1) as f64;
    let sd = variance.sqrt();
    let spread = totals_vec
        .iter()
        .map(|(_, v)| *v)
        .fold(f64::NEG_INFINITY, f64::max)
        - totals_vec
            .iter()
            .map(|(_, v)| *v)
            .fold(f64::INFINITY, f64::min);
    let mut warnings = Vec::new();
    for (member, value) in &totals_vec {
        if sd > 0.0 && (*value - average).abs() > 1.5 * sd {
            warnings.push(format!(
                "{} is far from the family balance line ({:.1} vs avg {:.1})",
                member, value, average
            ));
        }
    }
    let recommendation = if let (Some(low), Some(high)) = (
        totals_vec
            .iter()
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap()),
        totals_vec
            .iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap()),
    ) {
        if spread <= 1.0 {
            "ledger is balanced; continue rotating choices".to_string()
        } else {
            format!(
                "favor {} next; {} has received the most historical utility",
                low.0, high.0
            )
        }
    } else {
        "no ledger data".to_string()
    };
    Ok(LedgerReport {
        totals: totals_vec,
        average,
        spread,
        warnings,
        recommendation,
    })
}

pub fn ledger_from_csv(path: impl AsRef<Path>) -> Result<LedgerReport, String> {
    let text = fs::read_to_string(path.as_ref()).map_err(|e| e.to_string())?;
    ledger_from_csv_text(&text)
}

pub fn format_division(table: &BidTable, result: &DivisionResult, kind: ProblemKind) -> String {
    let mut out = String::new();
    writeln!(out, "Equilibria sealed-bid division ({:?})", kind).unwrap();
    for (idx, owner) in result.allocation.owner_by_item.iter().enumerate() {
        writeln!(
            out,
            "- {} -> {} (bid {:.2})",
            table.items[idx], table.members[*owner], table.bids[idx][*owner]
        )
        .unwrap();
    }
    writeln!(out, "Scores:").unwrap();
    for (member, score) in table.members.iter().zip(&result.member_scores) {
        writeln!(out, "- {}: {:.2}", member, score).unwrap();
    }
    writeln!(out, "Fairness score: {:.1}/100", result.fairness_score).unwrap();
    out
}

pub fn format_analysis(table: &BidTable, allocation: &Allocation, kind: ProblemKind) -> String {
    let report = envy_report(table, allocation, kind);
    let mut out = String::new();
    writeln!(out, "Equilibria diagnostics").unwrap();
    writeln!(out, "Envy-free: {}", yes_no(report.is_envy_free)).unwrap();
    if !report.envy_pairs.is_empty() {
        writeln!(out, "Envy pairs:").unwrap();
        for (a, b, gap) in report.envy_pairs {
            writeln!(out, "- {} envies {} by {:.2}", a, b, gap).unwrap();
        }
    }
    writeln!(
        out,
        "Pareto efficient: {}",
        yes_no(report.is_pareto_efficient)
    )
    .unwrap();
    writeln!(
        out,
        "Pareto utility rank (1 is best by total utility): {}",
        report.pareto_rank
    )
    .unwrap();
    out
}

pub fn format_ledger(report: &LedgerReport) -> String {
    let mut out = String::new();
    writeln!(out, "Equilibria repeated-game ledger").unwrap();
    for (member, total) in &report.totals {
        writeln!(out, "- {}: {:.2}", member, total).unwrap();
    }
    writeln!(
        out,
        "Average: {:.2}; spread: {:.2}",
        report.average, report.spread
    )
    .unwrap();
    if report.warnings.is_empty() {
        writeln!(out, "Warnings: none").unwrap();
    } else {
        for w in &report.warnings {
            writeln!(out, "Warning: {}", w).unwrap();
        }
    }
    writeln!(out, "Recommendation: {}", report.recommendation).unwrap();
    out
}

pub fn format_compromise(compromise: &Compromise) -> String {
    let mut out = String::new();
    writeln!(out, "Equilibria compromise recommendation").unwrap();
    writeln!(out, "Recommended option: {}", compromise.option).unwrap();
    for (member, utility) in &compromise.utilities {
        writeln!(out, "- {} utility: {:.2}", member, utility).unwrap();
    }
    writeln!(
        out,
        "Weakest normalized satisfaction: {:.2}",
        compromise.min_normalized
    )
    .unwrap();
    writeln!(
        out,
        "Nash product tie-breaker: {:.4}",
        compromise.nash_product
    )
    .unwrap();
    writeln!(out, "Reason: {}", compromise.explanation).unwrap();
    out
}

pub fn demo_text() -> String {
    let csv = "item,Ava,Ben,Cam\nDishes,8,3,5\nLaundry,2,7,4\nTrash,4,6,1\nMovie pick,5,9,4\n";
    let table = parse_bid_csv_text(csv).unwrap();
    let result = divide(&table, ProblemKind::Chore);
    let mut out = format_division(&table, &result, ProblemKind::Chore);
    out.push('\n');
    out.push_str(&format_analysis(
        &table,
        &result.allocation,
        ProblemKind::Chore,
    ));
    out.push('\n');
    let compromise = bargaining_recommendation(&table);
    out.push_str(&format_compromise(&compromise));
    out
}

fn fairness_from_scores(scores: &[f64]) -> f64 {
    if scores.is_empty() {
        return 100.0;
    }
    let max = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min = scores.iter().copied().fold(f64::INFINITY, f64::min);
    let denom = scores.iter().map(|v| v.abs()).sum::<f64>().max(1.0);
    (100.0 * (1.0 - (max - min).abs() / denom)).clamp(0.0, 100.0)
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;
    while let Some(ch) = chars.next() {
        match ch {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                row.push(field.trim().to_string());
                field.clear();
            }
            '\n' if !in_quotes => {
                row.push(field.trim().to_string());
                field.clear();
                rows.push(row);
                row = Vec::new();
            }
            '\r' => {}
            _ => field.push(ch),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> BidTable {
        parse_bid_csv_text("item,A,B\nDishes,5,1\nLaundry,2,8\n").unwrap()
    }

    #[test]
    fn parses_bid_csv() {
        let t = sample();
        assert_eq!(t.members, vec!["A", "B"]);
        assert_eq!(t.items, vec!["Dishes", "Laundry"]);
        assert_eq!(t.bids[0][1], 1.0);
    }

    #[test]
    fn parses_quoted_csv() {
        let t = parse_bid_csv_text("item,A,B\n\"Movie, night\",7,4\n").unwrap();
        assert_eq!(t.items[0], "Movie, night");
    }

    #[test]
    fn rejects_bad_header() {
        assert!(parse_bid_csv_text("thing,A\nx,1\n").is_err());
    }

    #[test]
    fn chore_division_uses_lowest_disutility() {
        let r = divide(&sample(), ProblemKind::Chore);
        assert_eq!(r.allocation.owner_by_item, vec![1, 0]);
    }

    #[test]
    fn resource_division_uses_highest_value() {
        let r = divide(&sample(), ProblemKind::Resource);
        assert_eq!(r.allocation.owner_by_item, vec![0, 1]);
    }

    #[test]
    fn score_allocation_for_chores_is_negative_cost() {
        let t = sample();
        let scores = score_allocation(
            &t,
            &Allocation {
                owner_by_item: vec![1, 0],
            },
            ProblemKind::Chore,
        );
        assert_eq!(scores, vec![-2.0, -1.0]);
    }

    #[test]
    fn enumerates_allocations() {
        assert_eq!(enumerate_allocations(3, 2).len(), 8);
    }

    #[test]
    fn detects_envy_free_assignment() {
        let t = sample();
        let rep = envy_report(
            &t,
            &Allocation {
                owner_by_item: vec![1, 0],
            },
            ProblemKind::Chore,
        );
        assert!(rep.is_envy_free);
    }

    #[test]
    fn detects_envy_pair() {
        let t = sample();
        let rep = envy_report(
            &t,
            &Allocation {
                owner_by_item: vec![0, 0],
            },
            ProblemKind::Resource,
        );
        assert!(!rep.is_envy_free);
        assert!(!rep.envy_pairs.is_empty());
    }

    #[test]
    fn pareto_dominance_works() {
        assert!(super::pareto_dominates(&[2.0, 2.0], &[1.0, 2.0]));
        assert!(!super::pareto_dominates(&[2.0, 1.0], &[1.0, 2.0]));
    }

    #[test]
    fn bargaining_picks_balanced_option() {
        let t = parse_bid_csv_text("item,A,B\nA favorite,10,0\nB favorite,0,10\nCompromise,6,6\n")
            .unwrap();
        assert_eq!(bargaining_recommendation(&t).option, "Compromise");
    }

    #[test]
    fn ledger_sums_members() {
        let rep = ledger_from_csv_text("round,member,utility\n1,A,3\n1,B,1\n2,A,-1\n").unwrap();
        assert_eq!(rep.totals, vec![("A".into(), 2.0), ("B".into(), 1.0)]);
    }

    #[test]
    fn formatting_mentions_fairness() {
        let t = sample();
        let r = divide(&t, ProblemKind::Chore);
        assert!(format_division(&t, &r, ProblemKind::Chore).contains("Fairness score"));
    }
}
