# Symposium

Symposium is a Rust orchestration daemon that connects issue trackers to pluggable coding agents. It loads a workflow file, validates tracker/workspace/agent configuration, normalizes issue data, selects an agent runtime, manages isolated workspaces, and maintains retry and reconciliation state.

The core is agent-neutral. Claude Code, Codex app-server, generic shell agents, and Ollama all sit behind the same runner boundary so orchestration code never depends on adapter-specific protocol details.

## Prerequisites

- **Rust** — install via [rustup](https://rustup.rs)
- **Node.js** (18+) — for the frontend board UI and desktop app
- **cargo-watch** — for dev-mode hot reload (`cargo install cargo-watch`)
- **Ollama** (optional) — for local LLM agent runs, available at `http://localhost:11434`

## Quick Start

### 1. Build the frontend

```bash
cd frontend/board
npm install
npm run build
```

### 2. Build the Rust backend

```bash
cargo build
```

### 3. Initialize the local board

The board stores project-scoped tickets, states, templates, agents, and runs in SQLite under `.symposium/symposium.db` inside your project directory.

```bash
cargo run -- board --init
```

### 4. Run the board server

```bash
cargo run -- board --port 7349 --no-open
```

Then open [http://127.0.0.1:7349](http://127.0.0.1:7349) in your browser.

To run against a specific project folder:

```bash
cargo run -- board --repo /path/to/your/project --port 7349 --no-open
```

## Running the App

### Validate a workflow

```bash
cargo run -- --once                          # default WORKFLOW.md
cargo run -- /path/to/WORKFLOW.md --once      # specific file
```

### Daemon mode

```bash
cargo run -- /path/to/WORKFLOW.md
```

### Dev mode (hot reload)

```bash
./scripts/dev.sh                    # defaults: board :7349, vite :5173
BOARD_PORT=8080 ./scripts/dev.sh    # custom board port
```

Dev mode starts three services:
- **Rust board server** — rebuilt and restarted on backend changes (cargo-watch)
- **Vite dev server** — hot module replacement for React frontend changes
- **Electron app** — loads the Vite URL instead of spawning its own binary

### Full rebuild

```bash
./scripts/rebuild.sh          # debug build
./scripts/rebuild.sh release  # release build
```

## Testing

### Rust tests

```bash
cargo test
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
```

### Frontend tests

```bash
cd frontend/board
npm test
npm run build
```

### Desktop app tests

```bash
cd desktop
npm test
```

### End-to-end board test

```bash
cargo test --test e2e_local_board_test
```

## Board API

Useful smoke checks while the server is running:

```bash
curl http://127.0.0.1:7349/api/board
curl http://127.0.0.1:7349/api/tickets
```

Fetch available Ollama models:

```bash
curl 'http://127.0.0.1:7349/api/models?runner=ollama&provider=ollama&endpoint=http%3A%2F%2Flocalhost%3A11434'
```

Create a ticket:

```bash
curl -X POST http://127.0.0.1:7349/api/tickets \
  -H 'content-type: application/json' \
  -d '{"title":"Manual board smoke","state":"Todo","labels":["local"]}'
```

Move a ticket (replace `<ticket-id>` with the id returned above):

```bash
curl -X POST http://127.0.0.1:7349/api/tickets/<ticket-id>/move \
  -H 'content-type: application/json' \
  -d '{"state":"In Progress"}'
```

## Project Structure

```
src/                Rust backend (daemon, board server, orchestrator, agents)
frontend/board/     React board UI (Vite + TypeScript)
desktop/            Electron desktop shell (macOS)
agents/marketplace/ Agent definition templates (markdown)
scripts/            Dev and rebuild shell scripts
tests/              Integration and unit tests
```

## Configuration

Use a `WORKFLOW.md` file with YAML front matter to configure tracker, workspace, hooks, agents, and dispatch rules. The board also supports a `tracker` block pointing to the local board database:

```yaml
tracker:
  kind: local_board
  database_path: ./.symposium/symposium.db
  active_states:
    - Todo
    - In Progress
    - Review
  terminal_states:
    - Done
```

Agent templates can live in the repository at `.symposium/agent-templates/` or globally at `~/.symposium/agent-templates/`. Secrets must be referenced by environment variable names (e.g. `$OPENAI_API_KEY`); raw secret values are rejected.

## Safety

Symposium v1 is a local trusted-runner daemon. It enforces:

- Workspace names are sanitized and paths must remain under `workspace.root`
- Hooks and agent processes are timeout-bound
- Secrets loaded from environment variables are redacted in debug output
- Adapter-specific behavior stays inside adapter implementations

OS sandboxing, containers, VMs, and network policy are deployment concerns outside v1 scope.
