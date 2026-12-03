# Patch Pilot — Strategy & Architecture Review

_October 2026. The product thinking behind Patch Pilot. Decisions that came out of it are logged in [decisions.md](decisions.md); if this doc and the decisions log disagree, the log wins._

## The short version: what to change before building

1. **"Primary Rig" should be a Primary Rig *Profile*, not a physical machine.** The core question is "if this machine died today…". If the source of truth is a machine, then when the Primary Rig dies, the truth dies with it. The Primary Rig is a versioned manifest that lives apart from any one computer. A machine can be "seeded from" it or "promoted to" it. Users still see the simple "Primary Rig" idea in the interface.
2. **Not every machine should match everything.** A travel laptop shouldn't hold 600 GB of orchestral libraries or AAX plug-ins. We need **target profiles**, e.g. "Travel = Primary Rig minus Spitfire, minus AAX, minus Kontakt libraries over 20 GB." The parity score measures a machine against *its own target*. Otherwise every laptop permanently shows 60% and people learn to ignore the score.
3. **Changes happen on secondary machines too.** You buy a plug-in on the laptop in a hotel. We need a clean "propose this to Primary Rig" flow. Still one-directional (Primary Rig wins), but changes can enter from anywhere.
4. **It syncs a manifest, not software.** Plug-ins, licenses and big libraries can't be copied. "Bring This Machine Up To Speed" is an honest **guided checklist**: launch this vault installer, open Native Access to install these 4, run iLok License Manager. Only small user-owned files actually sync: presets, scripts, templates, configs. Marketing must never promise one-click restore.
5. **The Installer Vault is weaker than it looks.** The biggest vendors (Native Instruments, Waves, UA, Arturia, Spitfire, iZotope) install through their own download managers and usually leave no reusable installer behind. The vault matters most for indie and boutique developers who ship direct downloads. Worth building, not the headline.
6. **The Patch Notes Hub is a content business hiding inside a software product.** Cut from MVP.
7. **Retention is the existential risk.** Migrations happen every 2–4 years. Ongoing value has to come from drift detection and **template and project readiness**, which matters every week.
8. **The biggest under-exploited feature is dependency awareness.** Reaper `.RPP`/`.RTrackTemplate` files are text; Ableton `.als`/`.adg` files are gzipped XML. Parse them to see which plug-ins a template or rack needs. "Your mix template will open with 3 missing plug-ins on the MacBook" beats "you're 94% in sync."

## 1. Product vision

Patch Pilot keeps every machine in an audio professional's life ready for production. It knows what your ideal setup contains, notices when a machine falls out of step, and walks you back to readiness without touching anything you didn't approve.

**North-star metric:** time to production-ready on a new or drifted machine, in hours instead of days.

## 2. Positioning

> For audio professionals who work across more than one computer, Patch Pilot is the workstation parity tool that tells you exactly what a machine is missing and guides you to fix it. Backup tools copy everything blindly and plug-in managers only see one vendor. Patch Pilot understands your whole rig (plug-ins, DAWs, scripts, templates and libraries) and never clutters your folders with sync junk.

Taglines: _"Every rig, ready."_ / _"Know your rig."_

## 3. Personas

| Persona | Setup | Pain | Willingness to pay |
|---|---|---|---|
| **Two-rig mixer** (core MVP) | Windows studio PC + MacBook, Reaper, 300+ plug-ins | Sessions break on the laptop | Medium; hates subscriptions |
| **Reaper power user** | Heavy ReaPack, custom actions, themes, SWS | Rebuilding the Resource folder by hand | Medium-high; vocal community |
| **Ableton producer / performer** | Studio + touring laptop, Max for Live, racks | "Will my set open?" | Medium; strongest emotional pain |
| **Post / game audio team lead** | 5–30 seats, mixed OS | Seat parity, onboarding, audits | **High** — the real money |
| **Educator / lab admin** | 20–60 lab machines | Lab drift | High budget, slow sales |

Build for the first three; sell to team leads by year 2.

## 4. Competitive landscape

From general knowledge — re-scan the market before pitching anyone.

| Category | Examples | Why it isn't Patch Pilot |
|---|---|---|
| Vendor managers | Native Access, Waves Central, UA Connect, Arturia Software Center, iLok License Manager | One vendor each, no cross-machine view |
| Backup / imaging | Time Machine, Macrium, Backblaze | Copies everything, same-OS restore, no idea what a plug-in is |
| File sync | Dropbox, iCloud, OneDrive, Syncthing | Creates the conflict-copy junk we want to eliminate |
| Package / dotfile managers | winget, Homebrew, chezmoi | Dev-oriented, no audio catalog; good architectural inspiration |
| DAW-native | ReaPack, Ableton Packs / Cloud | Own content only |
| **Status quo** | Spreadsheets, screenshots, "deal with it when it breaks" | **The real competitor** |

Defensible advantages: (a) cross-platform canonical plug-in identity catalog, (b) deep Reaper/Ableton understanding incl. dependency parsing, (c) sync that never creates conflict files.

## 5. MVP

**In:**
- Plug-in inventory (VST2, VST3, AU, CLAP, AAX) by **reading metadata only — never loading plug-ins**
- Canonical product matching across formats and OSes
- Primary Rig, target profiles with exclusions, parity score per machine
- Machine comparison view and "Up To Speed" guided checklist
- Reaper: Resource folder sync (scripts, JSFX, themes, toolbars/menus, `reaper-kb.ini`, templates), ReaPack package-list restore, path remapping in `reaper.ini`
- Ableton: User Library sync (racks, presets, templates, M4L devices, clips) + plug-in dependency checks
- Vendor apps and iLok: detect installed/version, launch
- Installer Vault: Downloads watcher, manual import, hashing, organized by vendor/version, on **user-owned storage**
- Snapshot before every apply, rollback
- Drift notifications via filesystem watchers

**Out:** Patch Notes Hub, update detection for third-party plug-ins (needs catalog), Ableton `Preferences.cfg`, third-party preset sync (curated top-50 later), team features, other DAWs.

## 6. Architecture

```
+--------------------- Desktop app (per machine) ---------------------+
|  UI (webview)  <-->  Core service (Rust)                            |
|                      |- Scanners: plugins / reaper / ableton /      |
|                      |            vendor apps / folders             |
|                      |- Watcher (FSEvents / ReadDirectoryChangesW)  |
|                      |- Parity engine (diff + scoring)              |
|                      |- Snapshot + content-addressed store          |
|                      |- Apply engine (staged, atomic)               |
|                      '- Vault manager                               |
|  SQLite (local index)          Blob store (user files only)         |
+-------------------------------+-------------------------------------+
                                |  E2E-encrypted manifests + small blobs
                 +--------------v-------------+   +----------------------------+
                 |  Sync relay (dumb store)   |   |  Catalog service           |
                 |  cannot read user data     |   |  plugin identities,        |
                 +----------------------------+   |  vendor app versions       |
                                                  +----------------------------+
```

The client does all the intelligent work. The server stores encrypted data it can't read, plus a public catalog.

## 7. Tech stack

- **Tauri 2 + Rust core** — ~30–80 MB idle vs 200+ MB for Electron; fast startup; Windows and Mac first-class. Rust for FS walking, BLAKE3 hashing, PE/plist/XML parsing.
- **UI:** Svelte or React + Tailwind (open decision). Raycast-style command palette.
- **Storage:** SQLite via `rusqlite` + content-addressed blob directory.
- **Sync relay:** Cloudflare Workers + R2, or Fly.io + S3; managed auth (Clerk / Supabase Auth).
- **Signing:** Apple Developer ID + notarization; Azure Trusted Signing on Windows. Budget from day one.
- **RigSync:** proposal — absorb as the Reaper/config module rather than maintaining two codebases (open decision).

## 8. Local-first vs cloud

Local-first with a cloud relay. Every machine works offline. The cloud only: moves manifests and small blobs between machines, keeps Primary Rig history off any single machine, and serves the catalog. Never use the user's Dropbox/iCloud folder as transport (conflict copies). LAN peer-to-peer for cloud-averse studios (decision #94: synced files can go straight between machines on the home network, no cloud).

## 9. Database (per machine, SQLite)

| Table | Contents |
|---|---|
| `machines` | id, name, os, arch, target_profile_id, last_seen |
| `products` | canonical_id, vendor, name (catalog cache) |
| `items` | id, machine_id, kind (plugin / daw_asset / vendor_app / license_tool / folder / config), product_id, format, platform, version, path, content_hash, size, mtime, platform_portable |
| `snapshots` | id, machine_id, created_at, reason, parent_id, manifest_hash |
| `snapshot_items` | snapshot_id, item_id, hash (immutable) |
| `profiles` + `profile_rules` | Primary Rig and target profiles; include/exclude by vendor, kind, format, size, glob |
| `path_maps` | machine_id, logical name (e.g. `SAMPLES_ROOT`), physical path |
| `vault_entries` | hash, vendor, product_id, version, os, arch, filename, source, verified_sig |
| `dependencies` | asset item → product (from templates, racks, projects) |
| `events` / `decisions` | Drift log; ignored diffs so warnings don't repeat |

## 10. Parity engine

1. **Identity resolution** (the hard, valuable part). VST3: class ID is identical on Windows and Mac; `moduleinfo.json` when present. AU: type/subtype/manufacturer from `Info.plist`. CLAP: reverse-DNS ID. VST2/AAX: bundle plist on Mac, PE version resource on Windows, then fuzzy catalog match.
2. **Normalize** to (product, kind, format, platform, version, hash).
3. **Filter** through the target profile; mark portable vs platform-specific (JSFX portable, SWS binary not).
4. **Diff** into: missing, outdated, newer-than-golden, modified, extra, n/a-on-this-OS.
5. **Score** with weights (a plug-in a template needs >> a theme). Always show reasons: "92% · 3 plug-ins your templates need are missing."
6. **Plan** ordered actions: vault install, vendor-app handoff, file sync, manual step — with dependencies (iLok before PACE plug-ins).

## 11. Snapshots

- Immutable hashed JSON manifest + refs into a content-addressed blob store. Blobs **only for user-owned files**; plug-ins/libraries are metadata only.
- Taken on: first scan, before every apply, on drift acceptance, daily if changed, manually.
- Diff chain from parent with periodic full snapshots; dedupe by hash.
- Rollback restores user files exactly and produces a reverse checklist for software.
- Retention: everything 30 days, then weekly/monthly. Primary Rig versions someone saved forever; ones saved automatically from the Primary machine while among the latest 10 (decision #146).

## 12. Conflict resolution

1. **3-way detection** — Primary Rig, target, last common snapshot. One side changed = no conflict.
2. **Classify** by file type; key-level diff for `.ini` (e.g. `reaper-kb.ini`); "which version?" for binaries.
3. **Explain** in plain language.
4. **Recommend**: keep Primary Rig / promote to Primary Rig / merge by key (ini only) / ignore permanently.
5. **Snapshot, then apply atomically** — stage, fsync, rename. Refuse to touch DAW configs while the DAW runs (Reaper rewrites `reaper.ini` on exit).

**Hard rules:** never write `(1)` / "conflict copy" files; never leave hidden sync folders in user directories (state lives in app-data); never apply without a snapshot.

## 13. Installer Vault

- **Location:** user-chosen (external SSD, NAS, own cloud drive). We do **not** host installers (EULA/redistribution risk, cost).
- **Layout:** `Vault/<Vendor>/<Product>/<version>/<os-arch>/file` + `vault.db`. Human-readable even if Patch Pilot disappears.
- **Intake:** watch Downloads for .exe/.msi/.pkg/.dmg/.zip; identify by filename, code signature, catalog; ask once, then move/copy.
- **Integrity:** BLAKE3 + signature check; warn when the signer changes.
- **Restore:** launch with user present. Never silent installs.

## 14. Security

- Scans reveal what someone owns and their folder layout: **E2E-encrypt manifests**, device-derived keys, user-held recovery key.
- Never touch license credentials, iLok passwords or vendor sessions.
- Least privilege: narrow privileged helper for `/Library/Audio/Plug-Ins`; avoid Full Disk Access.
- Sign/notarize everything; signed auto-updates.
- Vault installers are a malware vector: verify signatures, alert on signer change, never auto-execute.
- Catalog contributions opt-in, stripped of paths/usernames.

## 15. Vendor & licensing challenges

- **No public APIs.** We read undocumented local files (Native Access, Waves, …). Isolate each in an adapter with fixture tests; degrade to "unknown".
- **iLok/PACE:** detect License Support install + version; cannot query licenses. Say so in the UI.
- **Update detection** needs a latest-version source per product: vendor adapters → community-observed versions → scraping last.
- **EULAs:** personal vault on user storage is generally reasonable; hosting/sharing installers isn't. Lawyer review before launch.
- **Plug-in naming is chaos** ("x64", "(Mono)", "Stereo"). Budget real time for matching.

## 16. UX & onboarding

1. Install → first scan (<60 s for 500 plug-ins, metadata only) → **"Here's your rig."**
2. "Make this your Primary Rig?" → profile + first snapshot.
3. **Readiness:** "Your 4 Reaper templates depend on 61 plug-ins, all present."
4. Pair second machine with a code.
5. Second machine scans, shows score, offers **"Bring this machine up to speed."**

Tray/menu-bar app + Cmd/Ctrl+K palette. Three-pane window (Machines · Diff · Detail). Daily digest, not a ping per change.

## 17. New machine migration

1. Install, pair, choose target profile ("Studio clone" / "Travel").
2. Scan + diff → phased plan:
   - **Foundation:** DAWs, iLok, vendor managers
   - **Vault installs:** batched, user present
   - **Vendor handoffs:** "Open Native Access and install these 7"
   - **DAW assets:** Reaper Resource sync, ReaPack restore, User Library
   - **Paths:** map `SAMPLES_ROOT` etc. to new drives
   - **Manual:** authorizations, Kontakt re-linking
3. Live progress via rescans.
4. Readiness check until every template is green.
5. Export migration report.

## 18. Pricing

| Tier | Price | Includes |
|---|---|---|
| **Free** | $0 | 1 machine: inventory, readiness checks, shareable Rig Report |
| **Pro** | $59 one-time (1 yr updates; ~$29/yr to continue) | Unlimited personal machines, Primary Rig, LAN/manual sync, Vault, snapshots |
| **Pro Sync** | ~$4/mo or $39/yr | Hosted encrypted sync, cloud Primary Rig history, update alerts |
| **Studio** | ~$12/seat/mo, min 5 | Fleet dashboard, shared profiles, onboarding, audit reports |

## 19. Monetization

- Year 1: Pro licenses. Long term: **Studio** (post, game audio, schools).
- Labeled, optional **affiliate links** for missing plug-ins.
- Later: vendor "verified integration" partnerships.
- Never sell usage data. Say so publicly.

## 20. Go-to-market

1. **Reaper community first** — Cockos forum, r/Reaper, ReaPack-aware features.
2. **Free Rig Report** as the viral loop.
3. Creator content: "I rebuilt my studio PC in 3 hours."
4. **Ableton second** — touring/live performers.
5. **Studio** — 3–5 design partners from our own network.

## 21. Risks

| Risk | Severity | Mitigation |
|---|---|---|
| Low usage between migrations → churn | High | Readiness checks, drift digest, template dependencies |
| Wrong identity matches → lost trust | High | Conservative matching, visible confidence, one-click corrections feeding the catalog |
| Vendor formats change | Medium | Adapter isolation, fixture tests, graceful "unknown" |
| Sync damages a DAW config | **Critical** | Snapshot before write, DAW-running check, atomic writes, heavy beta logging |
| Catalog maintenance | Medium | Community-observed versions; defer patch notes |
| Scope creep | High | Every feature must answer "does this make a machine production-ready?" |
| Two-founder friction | Medium | Written agreement, area ownership, decisions log |
| Vendor builds it | Low-med | They won't go cross-vendor; acquisition target instead |

## 22. 12-month roadmap

_Updated 2026-10-26 to match what is built and what the founders have asked for since the original plan; the original table is kept at the end of this section. Work has run well ahead of the month numbers, and live sync between machines came forward from M9 because linking a Mac and a PC by export file was too clumsy to use._

Status: **Shipped** = in a published release. **On main** = merged, goes out in the next release. **In progress** = being built now. **Not started** = in the plan, nobody is working on it yet.

### Done

| Area | What | Status |
|---|---|---|
| Scanning | Rust scanners for Windows + macOS, VST2/VST3/AU/AAX/CLAP, metadata only; identity v1; SQLite index; 500 plug-ins under 60 s | Shipped (v0.1.0) |
| Primary Rig | Primary Rig (versioned, promote), target profiles per machine, comparison with parity score and reasons | Shipped (v0.1.0) |
| Readiness | Reaper template / FX chain plug-in checks in the score; "templates not ready" grouped by app and plug-in, Reaper's own plug-ins ignored | Shipped (v0.1.0); compact view on main |
| Up To Speed | Guided checklist: licensing tools first, then vendor apps, then the rest | Shipped (v0.1.0) |
| App | Tauri desktop app, compact "Mica + Frost" look in light and dark, pixel-plane logo | Shipped (v0.1.0) |
| App | Tray / menu bar popover that expands into the main window | Shipped (v0.1.0) |
| App | Self-update with release notes; one-click release workflow to the public releases repo, copied to the main repo's Releases (decision #120) | Shipped (v0.1.0) |
| App | First-run tour (5 steps, reopen from "How it works"); plain-language copy on every screen | Shipped (v0.2.0) |
| App | First-run setup questions: main machine, DAWs, how files sync (cloud folder / home network / GitHub, with benefits and limits), what stays the same; answers set the Primary Rig, DAWs, sync and linking (#121) | On main |
| Always on | Opens at login hidden in the tray; rescans by itself when plug-in folders change (OS watchers, no polling) | Shipped (v0.2.0) |
| Live sync | Link machines with a short code; live view of every machine in Compare; end-to-end encrypted relay on Cloudflare (server can't read anything); no accounts | Shipped (v0.2.0) |
| Docs | README in plain language, refreshed for v0.4.30 (download, Mac fix, how syncing works) | Shipped |

### Now

| Area | What | Status |
|---|---|---|
| Up To Speed | Rename the button to "Get up to speed" | In progress (in review) |
| Bring over | One click to bring Reaper templates, FX chains, scripts, themes, toolbars and keymaps from a linked machine, grouped by app; whole folders from Compare, and scripts, ReaPack packages, JSFX and themes always with every file they need (#62) | In progress |
| Ignore | Ignore anything Bring over, Get Up To Speed or a suggestion asks for (a file, folder, package, app, step or category), on this machine or every machine; it leaves the score and every count, and "N ignored" brings it back (#65) | Shipped (v0.4.3) |
| Ableton | Bring over Collections, User Library, templates and Options.txt; check racks and sets for missing plug-ins | In progress |
| Safety | Snapshots before every write, with rollback | In progress |
| Reaper | ReaPack restore and path remap between Windows and macOS; shortcuts macOS keeps for itself (Cmd+H, Cmd+Space…) move to Control on a Mac and back on a PC (#81) | In progress |
| Reaper | Extensions just work: SWS, ReaPack, js_ReaScriptAPI and ReaImGui compared across machines; scripts' extension needs found; a check on This machine and Up To Speed for blocked by macOS, in a subfolder, wrong build, incomplete, two copies, or missing, with Unblock / Move / Remove and the right download for each OS and CPU (#104) | On main |
| Reaper | Startup action follows the Primary Rig: SWS's global startup action (and the scripts it runs) compared, set in one click from This machine and Up To Speed, and kept in sync (#108) | On main |
| Installer Vault | Keep installers for each plug-in version; detect vendor apps and iLok (never sign in to them) | In progress |
| Rig Report | Shareable report of a rig | In progress |
| New machine | Guided setup of a new machine from the Primary Rig (migration workflow v1) | In progress |
| Primary Rig | "Propose this to Primary Rig" from any machine, and alerts when a machine drifts | In progress |
| Catalog | Plug-in catalog service and update alerts | In progress |
| Presets | Find presets in the top 30 vendors' preset locations; bring them over to linked machines (files up to 1.9 MB) | In progress |
| Presets | Find the same preset saved in several folders and clean up the extra copies, undoable from History (#66) | Shipped (v0.4.3) |
| Backup | Back up every tracked template, script, theme, setting, preset and the Installer Vault index to a cloud folder, incrementally with every earlier version kept; restore onto any machine, also a fresh one from Set up | Shipped (v0.4.4) |
| Sync | Keep files in sync: new, changed and renamed templates, scripts and presets reach every linked machine on their own through the cloud folder picked in the tour; never deletes (a rename removes the old name, undoable) or overwrites an edit, conflicts asked until #128, every placement undoable, tray switch (#70). Portable settings travel too: Reaper key map, menus/toolbars, mouse modifiers, theme adjuster, toolbar icons, FX presets; Live Collection names, Options.txt, tunings, control surface scripts (#77; list in docs/what-syncs.md) | On main |
| Sync | Sync over the home network with no cloud: linked machines on the same network copy synced files straight from each other, encrypted with the rig key (#94) | On main |
| Sync | Fewer asks: a file changed on two machines keeps its newest copy on both (the other is saved in History; Settings can make the Primary Rig's copy win, or ask), and big files other machines need send themselves through the cloud folder (#128) | On main |
| This machine | One status line and only the things that need you; the Primary Rig, Sync & backup, updates, plug-ins, drives and folders sit under Advanced (#128). The tray lists only this machine's needs (#129) | On main |
| Machines | Drive space on every machine: free and total for every local drive (with its label and what it holds: plug-ins, presets, DAW files, home, Installer Vault), in Compare, the tray and This machine; warns when one is nearly full and checks before bringing files over or running an installer (#101, #102) | On main |

### Not started

| Area | What | Notes |
|---|---|---|
| Testers | Closed alpha (30 Reaper users), then public beta | Needs a decision on who and when |
| Business | Pro launch: pricing, accounts, payments | Pricing ideas in section 18 |
| Studios | Studio design partners | Original M10–12 |
| Apple signing | Developer ID signing and notarization so macOS stops warning | $99 a year; not decided |

### Original plan (October 2026)

| When | Milestone |
|---|---|
| M1–2 | Rust scanners (Win + Mac, all formats), identity v1, SQLite index, first-scan UI. Closed alpha, 30 Reaper users. |
| M3–4 | Primary Rig, target profiles, comparison + score, snapshots, LAN/file manifest exchange. |
| M5–6 | Reaper module (Resource sync, ReaPack restore, path remap, template deps). Public beta, Rig Report. |
| M7–8 | Ableton module, Installer Vault, vendor app + iLok detection. |
| M9 | Hosted encrypted sync, migration workflow v1. **Pro launch.** |
| M10–12 | Catalog service, update alerts, top-30 preset locations, Studio design partners. |

## 23. 3-year vision

- **Year 1:** best parity tool for Reaper + Ableton on Windows + Mac.
- **Year 2:** Studio/Edu fleets; Bitwig, Logic, then Cubase/Nuendo; Patch Notes Hub on catalog data; client-session readiness.
- **Year 3:** **the identity layer for audio software** — session portability between studios, vendor update partnerships, a public API.

## Verdict

Patch Pilot can become the definitive parity tool if we (1) build the Primary Rig *Profile* with target profiles, (2) lead with readiness and dependency checks rather than the vault, (3) treat the plug-in identity catalog as the core asset, and (4) aim the business at studios and teams by year 2.
