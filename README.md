# Equilibria

Equilibria is a Rust command-line tool that applies practical game-theory mechanisms to family negotiation. It turns chores, shared resources, and recurring choices into transparent sealed-bid games and reports whether the outcome looks fair over both the current round and repeated history.

The implementation is a focused MVP for the tournament spec: pure local computation, no network services, no database requirement, and no Python fallback.

## Features

- **Sealed-bid fair division** for chores or resources.
  - Chores: each number is a disutility/cost; the lowest-cost family member receives the chore.
  - Resources: each number is a utility/value; the highest-value family member receives the resource.
- **Envy and Pareto diagnostics** over the recommended allocation.
- **Bargaining-zone compromise recommendation** for candidate options, maximizing the weakest normalized satisfaction and using Nash product as a tie-breaker.
- **Repeated-game fairness ledger** that totals historical utility and recommends who should be favored next.
- **Built-in demo** for quick evaluation.

## Install / Build

```bash
cd ~/builds/equilibria
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release
cargo install --path .
```

Run without installing:

```bash
cargo run -- demo
./target/release/equilibria --help
```

## CSV Formats

### Bids / preferences

Use the same shape for `divide`, `analyze`, and `bargain`:

```csv
item,Ava,Ben,Cam
Dishes,8,3,5
Laundry,2,7,4
Trash,4,6,1
Movie pick,5,9,4
```

The first column must be `item`; every other header is a family member. Values must be numeric.

### Ledger

Ledger input must contain `member` plus one score column named `utility`, `points`, or `score`:

```csv
round,member,utility
1,Ava,5
1,Ben,1
2,Ava,2
2,Cam,6
```

Positive values mean a member's preferences were honored; negative values can represent concessions or burdens.

## Usage Examples

### Demo

```bash
equilibria demo
```

### Divide chores

```bash
equilibria divide --input examples/chores.csv --kind chore
```

Output includes each item assignment, member scores, and a 0-100 fairness score.

### Divide resources

```bash
equilibria divide --input examples/resources.csv --kind resource
```

### Analyze the recommended allocation

```bash
equilibria analyze --input examples/chores.csv --kind chore
```

This reports:

- whether any member envies another member's assigned bundle;
- whether another enumerated allocation Pareto-dominates the recommendation;
- a simple total-utility rank among feasible allocations.

### Recommend a compromise

```bash
equilibria bargain --input examples/options.csv
```

For options such as dinner choices or vacation destinations, Equilibria selects the option with the best minimum normalized satisfaction. This avoids choosing an option that delights one person while making another person the clear loser.

### Score historical balance

```bash
equilibria ledger --input examples/history.csv
```

The ledger summarizes historical utility by member, flags large imbalances, and recommends who should receive priority next.

## Algorithm Notes

### Sealed-bid division

For every item, each member submits a private numeric intensity. Equilibria treats the numbers as preference intensity rather than simple votes.

- In chore mode, lower disutility wins because the chore hurts that member least.
- In resource mode, higher utility wins because the item is most valuable to that member.
- Ties are broken toward the member with the weaker running score to reduce accumulated imbalance.

This is intentionally simple and explainable for family use. It approximates mechanism-design goals without requiring a general Nash equilibrium solver.

### Envy diagnostics

For a proposed allocation, each member evaluates their own bundle and every other bundle using their own bids. If someone values another bundle more than their own, the report lists an envy pair and the utility gap.

### Pareto diagnostics

For small household problems, Equilibria enumerates every possible assignment of items to members. An allocation is marked Pareto efficient if no other allocation makes at least one person better off without making anyone worse off.

### Bargaining compromise

For each candidate option, utility values are normalized within that option row and the weakest member satisfaction is considered first. The selected option maximizes this minimum; if tied, it maximizes the product of normalized utilities, a Nash-welfare style tie-breaker.

### Repeated-game ledger

The ledger aggregates historical utility by member. A large spread indicates the repeated game is drifting out of balance; the recommendation favors the member with the lowest accumulated utility next.

## Tests

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test
```

The project includes 10+ unit tests in `src/lib.rs` and 3+ CLI integration tests in `tests/cli.rs`.

## Development Notes

- Rust CLI built with Clap.
- Core logic lives in `src/lib.rs`; `src/main.rs` only parses commands and prints formatted results.
- `.gitignore` excludes `/target`.
- No external APIs, no ML, and no Python runtime are used.
