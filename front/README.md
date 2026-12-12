# Portulan front end

A single-page application in React and TypeScript, built with Vite. It talks to the Portulan core over the HTTP API described in `docs/api/core-http-api.md`. Until the core serves that API, a small mock (`front/mock/`, Node standard library only) stands in for it.

Everything below runs from the repository root. There is no `npm` or `node` on the host: each step runs in a pinned container, as `docs/supply-chain-npm.md` explains.

## Steps

| Command | What it does | Network |
|---|---|---|
| `bash tools/supply-chain/npm/fetch.sh` | Installs the locked dependencies without running install scripts, audits them (any advisory blocks), and stamps the lockfile | yes, the only step |
| `bash tools/supply-chain/npm/build.sh` | Typechecks (strict), runs the component tests, builds `dist/` | none |
| `bash tools/supply-chain/npm/e2e.sh` | Runs the end-to-end tests and writes the screenshots, in the pinned Playwright image | none |
| `bash tools/supply-chain/npm/serve.sh [scenario]` | Serves the built front and the mock on `127.0.0.1` | none |
| `bash tools/supply-chain/npm/check-all.sh` | Prints one `FE-AC<n>: PASS` or `FAIL` line per supply-chain criterion | none |

`front/.npmrc` must contain `ignore-scripts=true`.

## Looking at it with `serve.sh`

```
bash tools/supply-chain/npm/serve.sh problems
```

The address is printed (default `http://127.0.0.1:4173`). Pass `--port N` to change it. The scenario is the first argument:

| Scenario | What you see |
|---|---|
| `problems` (default) | A home lab with trouble: an unreachable source (its values frozen, with their age), a stale source, a stopped service that must run, drift, an ended version series, an opaque device and a hostile text from "equipment" shown as plain text |
| `healthy` | The same lab with nothing to attend to: Home says so and still shows what is watched |
| `loading` | Every data request is held, so each page stays on its skeleton |
| `empty` | Nothing is watched yet: the empty states of every page |

Other flags go to the mock: `--fault malformed-series|drop-sse|expire-session`, `--auth open|first_run|locked`, `--transport secure|insecure`. With `--auth locked` the credentials are the user `alice` and the password `example-password-1`; with `--auth first_run` the setup token is `setup-token-example`. The user name `throttled` answers 429.

The mock holds generic example data only (documentation address ranges, invented names). The product has no scenario switch: scenarios and faults exist only in the mock.

## Screenshots

`e2e.sh` writes PNG files into `.cache/front/out/shots/` (not committed). Desktop shots are 1440 x 900, phone shots 390 x 844. The test `shots_are_valid_png` checks that each file is a PNG of the size of its viewport and that none is missing.

- `page-<page>-<desktop|phone>-<light|dark>.png`, with `<page>` one of `home`, `inventory`, `topology`, `versions`, `sources`, `settings` (Nord): 24 files.
- `home-<palette>-<light|dark>.png`, with `<palette>` one of `industrial`, `tokyo-night`, `dracula`, `nord`, `rose-pine`, `catppuccin`: 12 files.
- `home-healthy.png`, `home-empty.png`
- `modal-entity-hv-1.png`
- `modal-service-with-admin-page.png`, `modal-service-without-admin-page.png`
- `home-edit-tile-settings.png`: edit mode with a tile settings panel open.
- `settings-opt-in-confirmation.png`: the confirmation asked before a module may use a method beyond GET.
- `auth-sign-in.png`, `auth-first-run.png`

The test reports are `.cache/front/out/component.xml` and `.cache/front/out/e2e.xml` (JUnit).

## Layout

- `src/api/`: types, the state ranking, the HTTP client, the store with the event stream, series, formatting.
- `src/app/`: palettes, theme, routing, the view model of entities.
- `src/home/`: Home tiles, layout grid, tile settings, the "needs attention" block.
- `src/pages/`: Home, Inventory, Topology, Versions & drift, Sources, Settings, sign-in and first-run.
- `src/modals/`, `src/ui/`: the detail modals and shared parts.
- `src/test/`: component tests.
- `e2e/`: end-to-end tests and screenshots.
- `mock/`: the mock API (`server.mjs`, `world.mjs`) and `routes.json`, the list of routes the front may call.
