# RFC 0009: Contracts and Effects — Functions That State What They Promise

- **Status:** accepted (in development: step 1 of the implementation notes, the syntax, has landed; clauses are refused at run time until they are enforced)
- **Author:** Forge maintainers
- **Date:** 2026-12-01

## Summary

A function may declare, between its signature and its body, what it needs
(`requires`), what it guarantees (`ensures`) and which capabilities it may
use (`uses`). The declarations are checked: preconditions and postconditions
at run time on both engines, statically where the checker can decide them;
effects by narrowing the capability policy for the duration of the call, and
statically along known calls. A violation is a coded error that names the
function, the clause and the values involved.

```forge
fn withdraw(acct: Account, amount: Int) -> Account
    requires amount > 0
    requires amount <= acct.balance
    ensures result.balance == acct.balance - amount
    uses none
{
    return Account { id: acct.id, balance: acct.balance - amount }
}

fn fetch_rate(currency: String) -> Float
    requires len(currency) == 3
    ensures result > 0.0
    uses net("rates.example.com")
{
    let resp = http.get("https://rates.example.com/v1/{currency}")
    return float(resp.json.rate)
}
```

The syntax is additive in every edition. As with RFC 0008, the feature is
gated by measurement: it ships only if the eval harness shows it does not
lower first-try correctness and does raise the rate at which wrong programs
are caught.

## Motivation

RFC 0008 states Forge's best use: code that AI agents write and hosts run in
a sandbox. Two gaps remain for that use.

**The host cannot see what a function may do.** Capabilities are granted per
run (`--allow-net=HOST`, `--allow-read=PATH`, `Sandbox`, `forge mcp`). A
tool file with ten `@tool` functions gets one policy, so the function that
formats a date runs with the network grant that one other function needs.
A reviewer, human or agent, must read every body to learn which functions
touch the network, the database or the shell.

**The checker verifies shapes, not behaviour.** Edition 2027 enforces
declared types. `fn withdraw(acct: Account, amount: Int) -> Account` is
checked to take and return the right kinds of value; nothing checks that the
balance went down by `amount`. When an agent writes the body wrong, the
error surfaces later, far from its cause, or not at all.

Languages built for agent-written code are moving toward stated and checked
behaviour (contracts with `requires`/`ensures`/`effects` and mandatory
machine-checked proofs). The argument is that the cost of writing a
specification is no longer a human's time. Forge can take the part of that
idea that fits a dynamic, gradual language with two engines and a 96%
first-try rate: clauses are optional, always checked when written, and
enforced by machinery Forge already has (the permission policy, the
`--strict` instrumentation, stable error codes). Proofs are not required.

What an agent gains is a shorter repair loop. Today a wrong body produces a
wrong answer. With a postcondition it produces
`E0043 ... ensures result.balance == acct.balance - amount` and the values
that broke it, in `--error-format json`, on the first run.

## Design

### 1. Syntax

Clauses follow the return type (or the parameter list) and precede `{`, one
per line by convention, in any order, each any number of times:

```
fn name(params) [-> Type]
    [requires <expr>]...
    [ensures <expr>]...
    [uses <effect>, <effect>...]
{ body }
```

They apply to `fn`, `async fn`, methods in `impl` blocks and lambdas with a
block body. `requires`, `ensures`, `uses`, `none` and (inside `ensures`)
`old` and `result` are soft keywords in the sense of
`src/parser/soft.rs`: they are keywords only in the clause position, where
any word is a parse error today, so no existing program changes meaning and
all of them stay usable as names. `forge fmt` puts each clause on its own
line, indented once.

Interface methods may carry clauses. A type satisfies the interface only if
its method's `uses` is a subset of the interface's; the interface's
`requires` and `ensures` are checked on calls made through the interface in
addition to the implementing method's own.

### 2. `requires` and `ensures`

A clause is a Bool expression over the parameters. In `ensures`, `result`
is the returned value and `old(e)` is the value `e` had on entry.

- **Order.** Declared types are checked first (RFC 0008 §4), then every
  `requires` in source order, then the body, then the declared return type,
  then every `ensures` in source order.
- **`old(e)`.** Evaluated once on entry, after `requires`. Forge collections
  are values, so the snapshot is exactly the value at entry with no aliasing
  question; engines may share storage until a write (the VM's `Gc::share`).
  A parameter named in `ensures` without `old` refers to its value at
  return, which differs from entry only for a `mut it` receiver.
- **Clauses are pure.** A clause may not assign, call a mutating method,
  `spawn`, `await` or use any capability. The checker rejects what it can
  see (T0022); at run time a clause is evaluated under `uses none`, so an
  indirect effect is a permission error rather than a silent side effect.
- **Non-Bool or failing clause.** A clause that evaluates to a non-Bool, or
  raises, is itself an error (E0044), distinct from a clause that is false.
- **`Result` returns.** `ensures` is checked on every normal return,
  including `Err(...)` values and `?` propagation; write
  `ensures is_err(result) || unwrap(result) > 0` to constrain only successes.
  A raised error skips `ensures`.
- **Always on.** A written clause is checked in every edition and on every
  engine. A contract that is sometimes unchecked is documentation, and the
  measurement in §6 would be meaningless. The cost model is §5.

Blame is part of the error: a false `requires` is the caller's fault and the
diagnostic's primary span is the call site; a false `ensures` is the
callee's and points at the clause.

```
error[E0042]: precondition of 'withdraw' failed: amount <= acct.balance
  --> bank.fg:41:12
   |  let a2 = withdraw(a, 500)
   |           ^^^^^^^^^^^^^^^^ amount = 500, acct.balance = 120
  hint: the caller must establish this before the call
```

`catch e` receives `e.code`, `e.type == "ContractError"`, and `e.clause`,
`e.function`, `e.values` (an object of the free names in the clause) in
addition to the usual fields (`errors::caught_error_fields`).

### 3. `uses`: effects are capabilities

An effect names one of the existing capabilities (`permissions::Capability`),
optionally scoped the way the corresponding `--allow-*` flag is:

| Effect | Capability | Scope argument |
|---|---|---|
| `read`, `read("./data")` | Read | path prefix |
| `write`, `write("./out")` | Write | path prefix |
| `net`, `net("api.example.com")` | Net | host or host:port |
| `env` | Env | none |
| `db` | Db | none |
| `run` | Run | none |
| `ai` | Ai | none |
| `process` | Process | none |
| `ffi`, `ffi("libfoo")` | native code | library path |

`uses none` declares a function that uses no capability. Scope arguments are
string literals. A function without a `uses` clause is unconstrained, exactly
as today.

**Run-time rule (sound, both engines).** Entering a function with a `uses`
clause installs the intersection of the current policy and the declared set
(`permissions::scope`) until the function returns or raises. Everything it
calls runs under that narrowed policy: callbacks, closures, imported
modules, and tasks it spawns (through `permissions::inherit`). A declaration
can therefore only remove authority. `uses net` inside a run started without
`--allow-net` grants nothing, and the existing permission error is raised at
the offending operation, now with the function that narrowed the policy in
its hint line:

```
error[E0045]: 'format_report' declares 'uses none' but called fs.read("./tmpl.txt")
  hint: add 'uses read("./tmpl.txt")' to format_report, or pass the text in as an argument
```

**Static rule (helpful, incomplete).** Every builtin and stdlib member gets
its capability in `src/builtins_registry.rs` (the registry that already
feeds both engines). The checker computes each function's effect set from
its body and the functions it calls by name, and reports T0023 when a
function with a `uses` clause directly calls a builtin, or a function with a
known effect set, outside what it declares. Calls through values whose
target the checker cannot see (callbacks, fields, dynamic dispatch) are not
reported; the run-time rule covers them. This keeps the checker's existing
contract: it errs only against declarations, never against inference alone.

T0023 is a warning in edition 2026 and an error in edition 2027 and under
`--strict`, like the other declaration diagnostics.

### 4. What hosts and tools get

- **`forge check --effects [--error-format json]`** prints each function's
  declared and inferred effect set. An MCP host or a reviewing agent learns
  what a file can do without running it.
- **`@tool` functions** (`src/mcp/tools.rs`). A tool's `uses` clause sets
  its annotations when they are not given explicitly: no `write`, `run`,
  `db`, `net` or `ffi` implies `readOnlyHint`; `net` implies `openWorldHint`.
  `forge mcp serve` refuses to load a tool whose declared effects the
  server's grants cannot satisfy, at start-up rather than at the first call.
  Each tool call already runs in its own fork under `run_contained`; the
  fork's policy becomes the server grants narrowed by the tool's `uses`.
- **Simple preconditions become schema.** `requires n >= 1 && n <= 100` on
  an `Int` parameter adds `minimum`/`maximum` to the tool's input schema;
  `requires len(s) <= 64` adds `maxLength`. Only these literal comparison
  shapes are translated; every clause is still checked at run time.
- **`llms.txt`** gains one section with the syntax, the error codes and the
  rule "state `uses` on every function that touches the outside world".

### 5. Static discharge and cost

Checks are inserted by AST instrumentation in the manner of
`typechecker::enforce` (hidden module `__contracts`, shared rule in
`src/semantics/contracts.rs`), so both engines run one implementation.

The checker removes a check it can decide, in increasing order of ambition:

1. Constant clauses and clauses implied by the declared types.
2. A `requires` at a call site whose arguments are literals or names bound
   by a dominating comparison (`if amount > 0 { withdraw(a, amount) }`),
   using the same flow facts the checker keeps for Option narrowing.
3. An `ensures` that is syntactically the returned expression.

A clause the checker decides to be *false* at a call site is T0024, reported
before anything runs. An SMT backend is out of scope for this RFC (see
Alternatives); the instrumentation is designed so one could later discharge
more checks without changing the language.

On the VM, an undischarged clause compiles to ordinary bytecode guarded like
`TypeCheck`, and pure clauses over Int/Float stay JIT-compilable (the JIT
verifier already admits pure functions). The budget, enforced by a new
`tools/bench.sh --suite contracts` in the perf gate: a function with two
arithmetic clauses costs at most 15% more than the same function with the
equivalent `assert`s in its body.

Effect narrowing costs one policy intersection per call of a function with a
`uses` clause. Intersections are cached per (policy, function) pair; a
function whose declared set already contains the current policy installs
nothing.

### 6. Measurement (the acceptance gate)

The feature is accepted only if all four hold on the eval harness
(`eval/forge_eval.py`), blind solvers, same model across rows.

| # | Question | Method | Gate |
|---|---|---|---|
| A | Does knowing about contracts make models worse at ordinary tasks? | Tiers v1–v3 unchanged, scored with the current `llms.txt` and with the contracts section added | pass@1 drops by at most 1 point on each tier |
| B | Can models write correct contracts first try? | New tier `v4` (below): the prompt states the contract in prose; hidden cases call the function with violating inputs and expect E0042, and with valid inputs expect the output | pass@1 within 5 points of the same tasks without the contract requirement |
| C | Do the contracts catch wrong code? | Mutation score: the harness replaces each accepted solution's body with 5 seeded-bug variants and counts how many the solution's own `ensures` clauses reject | at least 60% of mutants rejected |
| D | Does a contract error shorten repair? | For solutions that fail pass@1, feed back the JSON diagnostic once; compare pass@2 with contracts against the same tasks solved with plain asserts | pass@2 is higher with contracts |

Tier `v4` (about 30 tasks, `eval/tasks_v4/`):

- `contracts/` (12): pure functions with a stated pre- and postcondition
  (bounded arithmetic, sorted output, conservation of a total across a
  transfer, parser round-trips, interval merges).
- `effects/` (8): programs with several functions where the prompt says
  which may touch the network, files or database. The harness runs with a
  broad grant and a fixture that fails the task if a function reaches
  outside its stated effect; `forge check --effects` output is compared with
  the expected minimal sets.
- `tools/` (6): `@tool` files where the declared effects and preconditions
  must produce a given tool schema and annotations.
- `repair/` (4): a provided program with a contract and a wrong body; the
  solver sees the E0043 diagnostic and must fix the body, not the contract
  (the harness diffs the clauses).

The harness gains `expect_error_code` per case and a `mutants` directory per
task. Task files land with the implementation, because
`tests/eval_tasks.rs` validates every reference on both engines and they
cannot pass before the feature exists. Results are logged in
`eval/RESULTS.md` next to the edition 2027 runs.

If gate A fails, the feature stays out of `llms.txt` and is documented only
in the spec, for hosts that generate contracts themselves. If B or C fail,
the syntax is revised and re-measured before anything is stabilised.

### 7. Editions and stability

- All editions: syntax, run-time checking of clauses, run-time narrowing.
- Edition 2027 and `--strict`: T0022–T0024 are errors.
- A later edition may require a `uses` clause on every `pub` function of a
  package and on every `@tool`; that is not proposed here.
- `.fgc` bytecode: format bump (clause chunks and the per-function effect
  set are serialized; `verify.rs` gets rules for the new metadata).

## Alternatives Considered

- **Mandatory proofs (the Truss model).** Every function carries a contract
  and the compiler rejects a program without a checked proof. Strongest
  guarantee, but it needs a statically typed core with a decidable fragment,
  and it turns every task into a proof task. Forge's measured advantage is
  first-try correctness on everyday programs; a proof obligation on each
  function would give that up for a guarantee most sandboxed glue code does
  not need. Run-time checking with opportunistic static discharge keeps the
  repair loop and leaves room for a prover later.
- **Decorators (`@requires("amount > 0")`).** No new syntax, but the clause
  becomes a string: no highlighting, no rename, no type checking, and an
  unknown decorator sends the VM to the interpreter today.
- **`assert` in the body.** Already possible. It has no blame (the error
  points inside the callee for a caller's mistake), no `old`, cannot be read
  by tools without parsing bodies, and cannot express effects at all.
- **Refinement types (`Int where it > 0`).** Attractive for parameters, but
  relations between parameters (`amount <= acct.balance`) and between input
  and output need clauses anyway. Could be added later as sugar.
- **A separate effect system (`fn f() -> Int ! net`).** A second vocabulary
  beside capabilities. Reusing capability names means one concept for
  authors, hosts and the permission layer, and the run-time rule is the
  existing policy scope.
- **Static-only effects.** Unsound in a language with dynamic calls unless
  every callback type carries an effect annotation. The run-time narrowing
  is what makes the declaration trustworthy; the static rule is a
  convenience on top.

## Open Questions

- **A switch to disable clause checks** (`forge build --aot
  --no-contracts`)? Proposed answer: no, until the cost data from §5 exists.
- **Termination.** Not addressed. A `within <duration>` or `fuel` clause
  could reuse `timeout` and the fuel budget (`runtime/limits.rs`); measure
  demand first.
- **Loop invariants and struct invariants** (`struct Account { ... }
  invariant balance >= 0`). Struct invariants fit the same instrumentation
  (checked at construction and after `mut it` methods) and are the likely
  next step.
- **`uses` on a module** (a file-level default for every function in it).
- **VM `spawn` and narrowing.** Tasks inherit the narrowed policy on both
  engines; whether a task may outlive the function that narrowed it without
  widening needs a test on each engine (the policy is captured at spawn, so
  the expected answer is yes).
- **Path scopes are resolved when?** Proposed: at function entry against the
  current directory, through `permissions::checked_path`, like grants.

## Implementation Notes

One concern per PR, each with tests on both engines.

| # | Workstream | Main files |
|---|---|---|
| 1 | Syntax, AST, formatter, syntax index | `src/parser/` (`soft.rs`, new `clauses.rs`), `ast.rs`, `fmt`, `parser/index.rs` |
| 2 | Capability tags for builtins and stdlib members | `src/builtins_registry.rs`, `src/stdlib/*` (test: every member that calls `permissions::require*` is tagged) |
| 3 | Clause checking | `src/semantics/contracts.rs`, `src/typechecker/enforce.rs`, hidden module `__contracts`; codes E0042–E0044 with `tests/errors/` fixtures |
| 4 | Effect narrowing at run time | `src/permissions.rs` (intersection, cache), interpreter `call_function_inner`, VM `Call` path and `CallFrame`; E0045 |
| 5 | Static effects and discharge | `src/typechecker/` (new `effects.rs`), T0022–T0024, `forge check --effects` |
| 6 | MCP integration | `src/mcp/tools.rs`, `runtime/metadata.rs` |
| 7 | Eval tier v4, mutation scoring, bench suite | `eval/`, `tests/eval_tasks.rs`, `benchmarks/contracts/` |
| 8 | Docs | `llms.txt`, `spec/`, `docs/editions/`, `CHANGELOG.md` |

Order: 1 → 2 → 3 and 4 in parallel → 7 (measure gates A–D on 3 + 4 alone)
→ 5 → 6 → 8. The measurement runs before the static work so that a failed
gate costs the least.

Engine notes:

- The narrowed policy must be restored on every exit, including errors
  caught by an enclosing `try`, `timeout` expiry and cancellation. On the
  VM that means the frame owns the guard and frame unwinding drops it; a
  function with a `uses` clause is never entered through the JIT's native
  path (the verifier rejects it, as for `BindUpvalue`).
- `call_callback`'s cached entry conditions (`exec_epoch`,
  `Globals::version`) do not cover the policy. A callee with a `uses`
  clause must take the uncached path, or the policy identity joins the
  cache key.
- HTTP handlers and tool calls install their request policy before the
  handler's own `uses` is applied, so the order is: server grants, then
  request scope, then function clause.
- Clause expressions are compiled in the function's scope but must not see
  locals of the body; `ensures` sees parameters, `result` and `old(...)`
  snapshots only.
