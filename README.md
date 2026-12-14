# Ludus: a real PS5 driven from pixels only — wake to home 10/10 in 7.8 s, menu tasks 7/10, phase 2 of 6

Declared in [`docs/MISURE.md`](docs/MISURE.md) (§F1.11 for ten `ludus up` / `ludus down` cycles, median wake-to-home
7.8 s; §Chiusura della fase 2 for the ten unseen menu tasks run with `scripts/agent/cancello.sh`, 7/10 and then 6/10),
not re-verified: both need the console and the home PC.

A body that lets an AI agent use a PlayStation 5 the way a person does: it sees the screen and hears the sound through
Remote Play (chiaki-ng), and acts through a virtual gamepad with analogue sticks. No console API, no game state: the
only signal is the video and audio stream, the only actuator is the controller.

**Status: research prototype, phase 2 of 6.** The agent can wake the console, connect, and navigate the system menus
(Settings, Library, Store, Control Center, Downloads). It cannot yet play a game. Phases 3-6 (reflexes triggered by
sound or image, learned micro-models, game play) are planned in [`docs/ROADMAP.md`](docs/ROADMAP.md) and not built.
This is a personal test tool, not a product, and it is not distributed.

*Built by directing AI coding agents; every claim below is backed by a test or a measurement in this repository. The method and its tools: [turncost](https://github.com/GabryXnLab/turncost).*

## What was measured

All numbers are on one home PC (Ryzen 5 2400G, 4 cores, integrated Vega GPU) and one console. Source for each:
[`docs/MISURE.md`](docs/MISURE.md) (Italian, the section is named in the table).

| Claim | Result | Source section |
|---|---|---|
| Standby to PS5 home screen (`ludus up`) | 10/10 cycles, median 7.8 s (first cycle 18 s). An earlier series had 4 cycles of 45-56 s from slow console wake; not reproduced, cause unknown | §F1.11 |
| Input to first changed pixel | p50 166 ms, p95 194 ms (n=30, stream running). An earlier, busier series: p50 183 ms | §F0.5 |
| Navigation of 10 unseen system-menu tasks | 7/10 in one run, 6/10 in the next, same code; average cost 0.002 USD per task; 0 protected inputs | §Chiusura della fase 2 |
| Regression set of 30 tasks | 22, 23 and 24 of 30 in three runs (target 24) | §Chiusura della fase 2 |
| Compact observation sent to the LLM | 42.6 tokens on average (26 hand-written observations, not yet re-measured live) | §F2.4 |
| OCR of a narrow region | 78 ms tuned, 3034 ms with library defaults | §F0.3 |
| Audio/video offset | +187 ms from the desktop audio server, +2 ms taking PCM from the client | §DB.9 |

## Limits and negative results

- Phase 2 was closed by the owner at the threshold, not above it: the average over runs is below the 70% / 80% targets.
  Failures observed: the model ignoring an instruction while perception was right, look-alike screens (home vs. its
  media tab), pages inside a game's menus that the classifier does not know, and time-outs.
- Small sample: tasks are written by the author; one console, one PC, one (throwaway) game account.
- The 166 ms contains no agent time: it is the body's loop (virtual pad → chiaki-ng → network → console UI → encode,
  decode → capture). The agent's model call is a separate, slower loop: p50 1.05 s per call reading one frame (§F0.6).
  Inside the 166 ms, console/network and local capture have not been split.
- The 42.6-token figure comes from a hand-written set of observations.
- Requires a PS5 and a registered Remote Play session; the tests below do not.

## What it does not do

Ludus is not a bot to distribute or to use against other people: no competitive play, no main accounts, no circumvention
of anti-cheat. Purchases, deletions and account changes require explicit owner confirmation. Tests run on a throwaway
account in PvE content. See [`docs/VISIONE.md`](docs/VISIONE.md) (Italian).

## Risks

- **PlayStation Network terms.** §10.7 of the PSN Terms of Service (version of April 2026) forbids "automated methods,
  such as bots or scripts to interact with Content, or otherwise in connection with your Account"; §10.6 forbids
  circumventing security or authentication. Remote Play itself is not named. An agent driving the console very likely
  falls under §10.7: the risk is suspension of the account used. That is why runs use a throwaway account, PvE only,
  never online against other players. Not legal advice; notes in [`docs/VIDEO.md`](docs/VIDEO.md) (Italian).
- **Third-party images.** The screen captures used by the perception tests (`fixtures/frames/`, about 170 images of the
  PS5 interface and of games) are Sony's and the publishers' material. They are ignored by git and have never been in
  any commit: the repository holds only their index and hashes (`fixtures/frames/INDEX.json`). Tests that need them are
  skipped without them. A demo video shows short system-menu screens, not gameplay.
- **Copyleft upstream.** `bridge/chiaki-tap/` is compiled into chiaki-ng (AGPL-3.0), so it is a derivative work and
  inherits the AGPL; see the license section below.

## Quickstart (no console needed)

The unit and contract tests run on recorded data (the screen images themselves are not in the repository, only their
index and hashes; tests that need them are skipped or marked as requiring the PC).

```bash
git clone <this repository> && cd ludus
cargo test --workspace                       # Rust: daemon, pad, perception, reflexes, recording
uv run --directory harness --group ocr pytest -q   # Python harness and JSON-Schema contracts in proto/
```

Running the agent needs the home PC with chiaki-ng, a registered console and a DeepSeek API key; see
[`CLAUDE.md`](CLAUDE.md) for the commands and [`docs/ARCHITETTURA.md`](docs/ARCHITETTURA.md) for the design.

## Layout

`crates/` Rust workspace (`ludusd` daemon and `ludus` CLI, virtual pad, perception cascade, reflexes, recording);
`harness/` Python agent and contract tests; `proto/` JSON Schema contracts; `bridge/chiaki-tap/` patch for chiaki-ng
that copies decoded frames and audio to a FIFO; `bench/` measurement scripts; `app/` Android remote-control app;
`docs/` design, measurements and research (Italian).

## Documentation language

Documentation for the agents that build this project is in Italian and stays so: start from `CLAUDE.md`.

## Third-party components and license

Ludus talks to the console through [chiaki-ng](https://github.com/chiaki-ng/chiaki-ng), which is licensed under
AGPL-3.0, and ships a patch to it (`bridge/chiaki-tap/`). Ludus is not affiliated with or endorsed by Sony Interactive
Entertainment. Ludus is licensed under the **GNU AGPL-3.0-only** (see `LICENSE`), because `bridge/chiaki-tap/` is
a derivative of chiaki-ng and the whole is distributed under the same terms.
