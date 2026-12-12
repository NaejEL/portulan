# Supply chain of the front end (npm)

This document applies the safeguards of ADR 0016 to the npm side, as the maintainer decided on 10 December 2026 (SPEC-front-end-v1, Q3). The Rust side is in `docs/supply-chain.md`; nothing here changes it.

The policy reduces and confines the risk. It does not remove it.

All commands run from the repository root. Only `bash tools/supply-chain/npm/<script>.sh`, `docker` and `git` are used on the host: `npm`, `node` and `npx` run only inside the containers the scripts start.

## What is pinned

- Dependency versions are exact in `front/package.json` and fixed by hash in `front/package-lock.json` (`lockfileVersion` 3, every entry with a `resolved` URL on `https://registry.npmjs.org/` and a `sha512-` integrity). Dependencies are not vendored.
- `registry.npmjs.org` is the only source. No `file:`, git or HTTP dependency is allowed.
- Install scripts are disabled: `front/.npmrc` holds `ignore-scripts=true`, and the fetch also passes `--ignore-scripts`.
- Both container images are named by digest:

| Use | Image | Tag the digest was taken from |
|---|---|---|
| fetch, build, serve, checks | `node@sha256:f3690d9da7fcdea20facb2f14f08cbd0f6e442164d8b4bae44f11e850597b48f` | `node:24-bookworm-slim` |
| end-to-end tests | `mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5` | `v1.65.2-noble` |

The Playwright image holds the browsers, not the npm package. `@playwright/test` is a development dependency pinned at 1.65.2, the version of the image.

## Direct dependencies

One row per direct dependency of `front/package.json`. `@testing-library/dom` is a mandatory peer of `@testing-library/react`: npm installs it automatically, it is transitive and not a direct dependency.

| Package | Version | Licence | Reason |
|---|---|---|---|
| `react` | 19.3.1 | MIT | The user interface library (ADR 0012). |
| `react-dom` | 19.3.1 | MIT | React's renderer for the browser. |
| `@mantine/core` | 9.9.0 | MIT | Components: shell, modals, inputs, tables. |
| `@mantine/hooks` | 9.9.0 | MIT | Hooks used by the components (media queries, element size). |
| `@mantine/charts` | 9.9.0 | MIT | Time-series charts in the style of Grafana. |
| `recharts` | 3.11.3 | MIT | Peer of `@mantine/charts`; draws the charts. |
| `react-grid-layout` | 2.4.0 | MIT | The Home grid: drag, resize, keyboard move. |
| `@xyflow/react` | 13.0.3 | MIT | The topology map; its attribution stays visible. |
| `@tabler/icons-react` | 3.56.0 | MIT | Icons, so that no font is loaded. |
| `vite` | 8.4.2 | MIT | Development build tool and production bundler. |
| `@vitejs/plugin-react` | 6.3.1 | MIT | React support in Vite. |
| `typescript` | 7.0.2 | Apache-2.0 | Type checking with `strict`. |
| `@types/react` | 19.3.3 | MIT | Types of React. |
| `@types/react-dom` | 19.3.0 | MIT | Types of React DOM. |
| `vitest` | 5.1.2 | MIT | Component and unit tests. |
| `@testing-library/react` | 16.3.3 | MIT | Component tests. |
| `jsdom` | 22.1.0 | MIT | The DOM of the component tests. Held at 22.1.0 for a licence reason: later lines pull in transitive packages under BlueOak-1.0.0 (`lru-cache`) or MIT-0 (`@csstools/color-helpers`), which the licence allow-list refuses. |
| `@playwright/test` | 1.65.2 | Apache-2.0 | End-to-end tests and screenshots. |

The production build contains no web font file (`.woff`, `.woff2`, `.ttf`, `.otf`): system font stacks only.

## Install scripts

No lockfile entry has `hasInstallScript: true` except `fsevents` (an optional macOS file-watching package, not installed on Linux). Scripts are disabled, so even that one never runs. `check-all.sh` re-reads the lockfile and fails if an entry with `hasInstallScript: true` is not listed here. The list is: `fsevents`.

A fixture, `tools/supply-chain/npm/fixtures/install-script/`, holds a local package whose `preinstall`, `install` and `postinstall` each write a marker file. `check-all.sh` runs the fetch procedure on it and requires that no marker exists, then runs a control with scripts allowed to prove that the fixture would have written them.

## The scripts

| Script | Network | What it does |
|---|---|---|
| `fetch.sh` | yes | `npm ci --ignore-scripts` into `.cache/front/node_modules`, then `npm audit`, then the audit stamp. |
| `build.sh` | no | Isolation probe, audit-stamp check, licence check, `tsc`, component tests, production build. |
| `e2e.sh` | no | Isolation probe, then the end-to-end tests and screenshots in the Playwright image. |
| `serve.sh [scenario] [--port N] [--fault NAME]` | local only | Serves the built front end and the mock API on `127.0.0.1`. |
| `check-all.sh` | fetch only if the cache is empty | Prints one `FE-AC<n>: PASS` or `FAIL` line per supply-chain criterion. |
| `lock.sh` | yes | Regenerates `front/package-lock.json` (maintenance). Run `fetch.sh` afterwards. |

Outputs and caches are under `.cache/front/` (git-ignored): `npm-cache/`, `node_modules/`, `state/audit.stamp`, `dist/`, `out/component.xml`, `out/e2e.xml`, `out/shots/`, `out/build.log`.

### Fetch

`fetch.sh` is the only step that uses the network. The container:

- is the Node image by digest, run with the invoking user's UID and GID, never root (the script refuses to run as root);
- has `--read-only`, `--cap-drop ALL`, `--security-opt no-new-privileges`, a process limit and a `/tmp` tmpfs;
- gets a read-only copy of the sources without `.git` (only `front/`, the core schema, and two documents), the read-only scripts, and writable `.cache/front/npm-cache`, `.cache/front/node_modules` and `.cache/front/state`;
- gets no host home, no Docker socket and no SSH agent;
- has an environment limited to these variables, started with `env -i`: `PATH`, `HOME` (inside the container), `npm_config_cache`, `npm_config_ignore_scripts`, `npm_config_update_notifier`, `npm_config_fund`, `npm_config_maxsockets`, `npm_config_fetch_retries`, `npm_config_fetch_timeout` (the last three only make downloads robust on slow links).

It writes only under `.cache/`. On a fresh `git clone`, it exits 0 and leaves `git status --porcelain` unchanged.

### Audit

After `npm ci`, the fetch runs `npm audit` on the lockfile. **Any advisory, of any severity, makes the fetch exit non-zero and print the package name.** An audit that cannot run is also a failure. Only the maintainer grants an exception. On success the fetch records `.cache/front/state/audit.stamp`: the SHA-256 of `front/package-lock.json`. The build refuses to run when the stamp is missing or differs, with `audit stamp missing or stale`.

`check-all.sh` tests the audit against a synthetic advisory served by a registry stub, in a container with `--network none` (`fixtures/advisory/`), and against an empty answer.

### Licences

The build checks, offline, the `license` of every installed package against the allow-list of ADR 0016, read from `deny.toml` (the same list as the Rust side). `A OR B` passes if one branch is allowed; `A AND B` passes only if every part is allowed; a missing licence is refused. Fixtures: `tools/supply-chain/npm/fixtures/licence/`.

### Build

`build.sh` runs in the Node image with `--network none`, a read-only root, `--cap-drop ALL`, and an environment of `PATH` and `HOME` only. `node_modules` is mounted read-only. Before anything is compiled, the log shows `isolation probe: PASS`. The probe passes only if:

1. the only network interface is loopback;
2. DNS resolution of a public name fails;
3. a TCP connection to a public IP address fails;
4. a TCP connection to the host's default gateway, read at run time, fails.

It also checks the environment variable names and that no container-runtime socket and no `.git` entry is present. The log then shows the audit-stamp check, the licence check, `tsc` with `"strict": true`, the component tests (JUnit XML in `.cache/front/out/component.xml`) and the Vite build into `.cache/front/dist/`.

### End-to-end tests

`e2e.sh` runs in the Playwright image by digest with `--network none` and `--ipc=host` (needed by the browser), the same user, read-only root, `--cap-drop ALL`, the same probe, and an environment of `PATH`, `HOME`, `PLAYWRIGHT_BROWSERS_PATH`, `E2E_OUT` and `E2E_DIST`. The built files are mounted read-only. Results: `.cache/front/out/e2e.xml` and PNG files in `.cache/front/out/shots/`. The mock API runs inside the same container, in the test process.

### Serve

`serve.sh [scenario]` starts the mock API and the built front end in the Node image and publishes the port on `127.0.0.1` only (default 4173). Scenarios: `problems` (default), `healthy`, `loading`, `empty`. Extra arguments such as `--fault NAME` go to the mock.

### Check all

`check-all.sh` prints one line per supply-chain criterion, `FE-AC1` to `FE-AC9`. It runs the real build (and the real fetch when the cache is empty).

## Updating a pinned image

Pull the tag, read its digest, then replace the digest in `tools/supply-chain/npm/lib.sh` and in the table above:

```sh
docker pull node:24-bookworm-slim
docker image inspect --format '{{index .RepoDigests 0}}' node:24-bookworm-slim

docker pull mcr.microsoft.com/playwright:v1.65.2-noble
docker image inspect --format '{{index .RepoDigests 0}}' mcr.microsoft.com/playwright:v1.65.2-noble
```

A new Playwright image goes with the same version of `@playwright/test` in `front/package.json`. After any change, run `fetch.sh`, `build.sh`, `e2e.sh` and `check-all.sh`.

## Limits

- `npm audit` needs the network. The stamp binds a build to the last fetch; an advisory published later is seen at the next fetch only.
- Docker shares the host kernel. Containers confine the build; they do not isolate it like a virtual machine.
- Rootful Docker gives root-equivalent power over its socket (ADR 0016). No container gets the socket.
- The isolation probe proves that the build container has no route out at the time it runs. It does not prove anything about code that has not run yet.
- Transitive licences come from each package's own `package.json`; the check trusts what a package declares.
