# Rust build storage

Use the Cargo wrapper for local compilation:

```sh
python3 scripts/cargo.py build --locked
python3 scripts/cargo.py test -p kuluu-render-core --lib --locked
```

Preserve the arguments and feature selection required by your task.
The wrapper runs shared maintenance before and after Cargo and preserves Cargo's exit status.
The contract and installation runners use the same maintenance entry point.
An hourly macOS LaunchAgent covers direct Cargo commands and other agent harnesses.

## Build slots

The wrapper limits how many Cargo compilations run at the same time on this machine.
`build`, `check`, `test`, `clippy`, `bench`, `doc`, `rustc`, and `rustdoc` each wait for one of two slots.
`run` takes no slot, because it would hold one for the lifetime of the program.
A waiting command prints a `build slots:` line each minute, so output watchdogs do not end it.
A freed slot goes to the command that has queued longest in its lane. The line names how many are queued ahead.
The queue position starts when the command begins to wait for a slot, after any quiet hold.
Each waiter holds a locked ticket in `build-slot-queue/` or `check-slot-queue/`; the ticket of a dead process is removed.
A stopped process (`SIGSTOP`) keeps its ticket and holds back the commands behind it.
A wrapper from a worktree with an older copy of the scripts does not queue, so it can take a slot out of turn.
Each build runs at nice 10 (`KULUU_BUILD_NICE`) and gets an equal share of the processors through `CARGO_BUILD_JOBS`.
Clients preempt niced builds, so builds wait only for a quiet hold from `scripts/host_capacity.py quiet`.
`build-times.jsonl` records each build's worktree, target, load wait, slot wait, and run time.
An explicit `-j`, `--jobs`, or `CARGO_BUILD_JOBS` value is preserved.
Set `KULUU_BUILD_SLOTS` to change the number of slots. The value `0` disables the limit.
`check` and Clippy runs take one of two light slots instead, so they do not queue behind builds and tests.
Set `KULUU_CHECK_SLOTS` to change that number. The value `0` sends them back to the build slots.
The slots are file locks in the lease directory, shared by all linked worktrees and harnesses.
The operating system releases a slot when its wrapper process exits, including after a crash.
Direct `cargo` commands bypass the limit.

## Compiler cache

The wrapper puts [kache](https://github.com/kunobi-ninja/kache) in front of rustc when `kache` is on `PATH`.
Install the tested version with `cargo install kache --locked --version 2.1.1`. Do not run `kache init` for this workspace.
A build in another worktree or target directory then restores unchanged crates instead of compiling them.
On a file system with copy-on-write clones, restored files share blocks with the cache.
Keep the cache on the same volume as the target directories.
In the trial of 2026-11-15, a cold client build took 21 min 35 s.
A second worktree restored 625 of 637 crates in about 30 s, and its client binary linked in 5 s.

The wrapper sets these values unless the environment already defines them:

| Variable | Value | Reason |
| --- | --- | --- |
| `KACHE_CACHE_DIR` | `~/Library/Caches/kuluu-kache` on macOS, else `$XDG_CACHE_HOME/kuluu-kache` | One cache for this workspace only. |
| `KACHE_MAX_SIZE` | `64GiB` | The kache default is 5% of the disk. The working set is about 42 GiB, and `20GiB` pruned variants that new worktrees need. |
| `KACHE_CACHE_EXECUTABLES` | `false` | Executable caching runs `dsymutil` on each link. That took 7 minutes for the client. |
| `KACHE_LOCAL_ONLY` | `1` | No remote cache or planner. |
| `KACHE_AUTO_CLEAN_UNUSED_UNITS_DAYS`, `KACHE_AUTO_CLEAN_ORPHANED_TARGETS`, `KACHE_AUTO_CLEAN_IDLE_TARGETS_DAYS` | `0` | Target directories stay under this policy and the build leases. |
| `KACHE_AUTO_RECOVER_TARGETS`, `KACHE_CLEAN_INCREMENTAL` | `false` | Same reason. |
| `KACHE_SEPARATE_CHECK_TARGETS` | `0` | `check` and `clippy` keep the selected target directory. |
| `KACHE_INCREMENTAL_CRATES` | `kuluu` | kuluu compiles incrementally from its first build in a target. Adaptive mode makes the second build a cold seed. A repeat compile took 7 to 21 s against 70 to 95 s. The state is about 1.1 GiB in `incremental.kache-auto`, under the 16 GiB incremental limit. A dev-profile kuluu unit then skips the artifact cache: it is not stored or restored. |
| `KACHE_ADAPTIVE_INCREMENTAL` | `false` | Adaptive mode keeps incremental state for each other workspace crate that changed since the last build in a target. After a merge that is most crates. Coordinator passes left 7.9 to 13 GiB in the main target and 3.0 GiB in the gate tree; a build lease keeps the sweep away from both. With it off they held 0.95 to 1.9 GiB and 0.71 GiB, and the gate took 185 s against 168 s (laptop, 2026-12-24). Set `KACHE_ADAPTIVE_INCREMENTAL=true` in the environment for a long edit loop in a crate other than kuluu. The wrapper reads it for each compile; the daemon needs no restart. |

kache starts a background daemon on first use. The daemon keeps the settings of the command that started it.
After a settings change, run `KACHE_CACHE_DIR=<directory> kache daemon stop`; the next build starts a new one.
The cache directory is outside the aggregate target budget. kache enforces its own size limit.
An existing `RUSTC_WRAPPER` takes precedence. Set `KULUU_BUILD_CACHE=0` to build without the cache.
Direct `cargo` commands do not use the cache.
The cache key does not contain the worktree path. A first build of a profile or feature set, such as `--release`, compiles every crate once.
A build into an empty target directory that restores under half of its 20 or more cacheable crates prints a `build cache:` line.
`build-times.jsonl` then also records `cache_hits`, `cache_misses`, `cache_hit_rate`, `cache_miss_compile_s`, and `fresh_target`.
After the limit changes, stop the daemon once on each host, as described above, so that the new limit takes effect.
Use `kache stats --last-build` and `kache explain <crate>` with the same `KACHE_CACHE_DIR` to inspect hits and misses.

## Budget

The aggregate limit is 100 GiB. A cleanup triggered by size targets 80 GiB.
Maintenance also targets 60 GiB of available space on the workspace filesystem.
If a sweep starts below half that reserve, it targets 120% of the reserve for headroom.
Incremental caches have a separate 16 GiB limit and are reclaimed first.
A profile's incremental caches are `incremental` and each `incremental.*` directory, such as the `incremental.kache-auto` that kache selects.

When pressure remains, maintenance evicts intermediate artifacts from idle Cargo profiles.
These include `deps`, `.fingerprint`, `build`, and `incremental`, including release and custom profiles.
Eviction preserves final executables, bundles, examples, dynamic libraries, and symlinks.
Dynamic libraries and their ancestor directories remain available for existing runnable outputs.
The next affected build may require a cold compilation.
A profile whose activity is newer than `warm_hours` keeps its caches (default 3; `KULUU_WARM_HOURS` overrides it).
Each build's own sweep would otherwise evict the caches of the other active worktrees. Reports list them as `kept_warm`.
The rule does not apply in an emergency, when the sweep started below half the reserve.

When free space on the workspace filesystem stays below the reserve after that eviction, the sweep retires whole idle profiles.
This phase ignores the aggregate cap: a full disk triggers it even when the targets total less than the cap.
Intermediate eviction leaves each profile with its final executables, `examples`, and libraries, which add up across hundreds of `idx-*` targets.
Retirement removes the profile directory, and its isolated target directory when only small files remain.
It starts with the profile that shows the oldest activity and stops when the free-space target is reached.
Activity is the newest of the wrapper receipt and the mtimes of the profile and its direct children, read before the sweep deletes anything.
A profile stays when its activity is newer than `retire_idle_hours` (default 12; `KULUU_RETIRE_IDLE_HOURS` overrides it).
A profile also stays when a running process has a command line below it, a live `build:` lease covers it, or a Cargo lock is busy.
Reports list `retired_profiles` and `retired_bytes`. Retired profiles rebuild cold, or restore crates through the compiler cache.
APFS clone sharing makes the freed space smaller than the removed bytes. The 2026-12-02 sweep removed 105 GiB and freed 32 GiB.

Every sweep also deletes each kache incremental unit that no build has written for `retire_idle_hours`.
A unit's key covers the checkout path, so builds from removed worktrees leave units that no later build reads.
On 2026-12-26 these units held 18.6 of 24 GiB. Reports list them as `idle_incremental_bytes`.

Every sweep also deletes superseded debug objects, with or without budget pressure.
rustc 1.88 and later keep one set of `*.rcgu.o` files for each invocation when split debug information is unpacked.
That is the macOS default; see [rust-lang/rust#161824](https://github.com/rust-lang/rust/issues/161824).
The sweep keeps the newest set for each compilation unit and deletes the older sets.
It also keeps the previous set when the newest one is newer than the unit's other outputs.
Cargo still reports the unit as fresh. Binaries from an older build of that unit lose line information in backtraces.
A build lease does not prevent this step. A profile that Cargo has locked is skipped.

Every sweep also deletes the Cargo layout from before 1.100 in a profile whose latest build used the current layout.
Cargo 1.100 keeps each unit in `build/<package>/<hash>` and no longer reads `deps`, `.fingerprint`, or `build/<package>-<hash>`.
The fingerprint times of the two layouts establish which one built last, so an older toolchain keeps its own output.
Runtime libraries and symlinks in the old layout stay. A build lease does not prevent this step.

Auxiliary workspace profiles are considered first, followed by worktree profiles and the main debug profile.
Within each group, wrapper receipts establish least recent use.
Profiles without receipts precede recorded profiles, with larger profiles first.
File age does not establish whether a dependency remains useful.

The budget is opportunistic, rather than a filesystem quota.
Active builds, preserved outputs, unrecognized paths, and unrelated disk usage can prevent reaching it.
Reports distinguish unmet limits, skipped profiles, and the cleanup target.
Planned bytes include stale objects, superseded layouts, and pressure cleanup without double counting.
The pressure-phase total is also reported separately. Estimates do not establish APFS clone savings.
No whole-workspace `cargo clean` or dependency eviction by file age is used.

## One sweep for caches and artifacts

`scripts/storage_hygiene.py` is the single front door. The hourly job and a direct `--apply` run tier artifacts in the same sweep.
Both use the same reserve, the same emergency headroom, the same maintenance lock, and the same report.
The sweep takes these steps in order and stops as soon as free space reaches the target:

1. Stale objects and superseded layouts.
2. Incremental caches, then intermediates of idle Cargo profiles.
3. Artifact directories. This runs `artifact_store.tier_until`, which archives idle directories to the tier.
   It first moves worker directories (`build/<session>-wN` and `-rN`) idle for 24 hours to `artifacts/build-<actor>`.
   `build/<actor>` becomes a link to the new path, so cited paths still resolve. A directory with a Cargo target stays.
   It then moves each `build/worktree-archive/<branch>` entry idle for `artifact_idle_hours`, largest first, to
   `artifacts/worktree-archive-<branch>`, and leaves a link at the old path.
   An entry with a Cargo target, a live worktree, a live lease, or an open handle stays.
   Tiering then archives the moved entries to one `tar.zst` each, with a verified manifest and an index entry.
4. Retirement of whole idle Cargo profiles.

Step 3 comes before step 4 because tiering keeps every byte and costs no rebuild.
It runs only when free space is below the target after step 2. It uses the same target as steps 2 and 4.
The directories it moves pass the same checks as `artifact_store.py`: idle time, tracked files, leases, and open handles.

Settings in `artifacts/storage-hygiene/config.json`:

| Key | Default | Meaning |
| --- | --- | --- |
| `artifact_tiering` | `true` | Set `false` to leave artifacts alone. |
| `artifact_tier` | `kuluu` | Tier that receives the archives. |
| `artifact_idle_hours` | `6` | A directory must be idle this long. |
| `artifact_jobs` | `2` | Directories packed at the same time. |
| `artifact_minutes` | `60` | No new directory starts after this time. Running jobs finish first. |

The Cargo wrapper never runs step 3, because packing takes minutes and a build must not wait for it.
`--no-artifacts` skips step 3 for one run. A report-only run plans step 3 and changes nothing.
The report holds an `artifacts` object. It lists archived bytes, failures with reasons, and blocked directories.
When the tier is not mounted or another `artifact_store.py` run holds its lock, `artifacts.unavailable` gives the reason.
The sweep then goes on to step 4, so a missing volume can still end in retired Cargo profiles.
Free space stays below the reserve in that case, so `limits_unmet` is true.

## Discovery and safety

The tool discovers Git worktrees from explicitly configured repository sources.
It also checks each source's `.claude/worktrees` for linked worktrees with the same Git common directory.
Recognizable Cargo profiles below `target*` directories are enrolled, including nested and cross-target outputs.
Worker target directories at `build/<worker>/target*` are also enrolled.
The current workspace's Cargo metadata supplies configured target and build directories.
CLI target overrides are preserved and recognized by the wrapper.
A linked worktree can share outputs below another explicitly discovered, eligible owner.
Cargo metadata must still identify the invoking workspace.
Shared roots use their registered owner; usage receipts identify the selected output profiles.

Protected paths also exclude overlapping targets and profiles, including protected descendants inside intermediates.
An overlapping target is omitted conservatively before traversal.
The sweep repeats this check for stale or directly supplied profiles.
Reports mark protected cache skips as unproven budget coverage, rather than observed excess bytes.
Unrelated eligible profiles remain available for cleanup.

The default sources are this repository and the legacy `/Users/jon/src/ffxi` worktree registry.
The original `/Users/jon/src/ffxi` directory and its descendants remain protected.
Configuration cannot remove that guard.
Legacy worktrees outside that directory can contribute independently owned caches.
Symlinked target paths are refused, including links into the original repository.
A source checkout, session history, game asset directory, or verification recording is never an eviction candidate.
Submodule build outputs and arbitrary external target overrides are not enrolled automatically.

Deletion holds nonblocking exclusive locks on every existing Cargo profile lock:
`.cargo-build-lock`, `.cargo-lock`, and `.cargo-artifact-lock`.
Those files remain in place. Busy profiles are skipped without waiting.
Cargo holds none of those locks while it runs tests.
`cargo.py` therefore publishes a locked marker for the target directory of each `test` and `bench` command.
The markers are in `running-tests/` in the lease directory, and a sweep preserves every profile below a marked directory.
This holds under emergency pressure too. A sweep from a worktree with an older copy of the scripts ignores the markers.
A live `build:idx-X` lease also preserves profiles below `target/idx-X`, including cross-target profiles between commands.
An absolute `build:<directory>` lease preserves that enrolled directory and its descendant profiles.
For example, `build:/Users/jon/src/kuluu/target/idx-X` protects the same profiles as `build:idx-X`.
An absolute profile path protects that profile without protecting its siblings.
Use `scripts/lease.py` to acquire, renew, and release that lease during a verification sequence.
Lease-protected bytes remain counted; reports can show unmet limits while those profiles remain unavailable for eviction.
The existing Git common-directory registry shares protection across linked worktrees; `KULUU_LEASE_DIR` selects the same explicit override.
Cleanup holds the registry lock through its lease check and deletion, so a concurrent lease grant waits until deletion finishes.
Expired leases permit eviction. Busy, malformed, or unreadable registries prevent eviction and produce a reported skip.
Report-only runs never create a registry or lock; an existing registry without its lock also produces a skip.
A shared maintenance lock serializes foreground and background cleanup.
Cleanup refuses symlinked path components and unrecognized or remote filesystems.
Profiles on another filesystem are reported, rather than used to satisfy this disk's reserve.

## Artifact tiers

`scripts/artifact_store.py` moves idle `artifacts/<name>` directories to removable volumes and keeps them reachable.
One tier is defined: `kuluu` (`/Volumes/Kuluu/src/kuluu/artifacts/.store`). Both hosts reach it at that path.
Do not add a tier on a volume that only one host mounts. A link into it dangles on the other host.
`/Volumes/Kuluu` is the Mac mini checkout shared over SMB. The store uses only its `.store` subdirectory and never the mini's live artifact directories.
Every offloaded directory has `artifacts/.index/<name>.json` and a gzipped manifest with the size, SHA-256, link target, and mode of each entry.
`artifacts/<name>` becomes a symlink to the first available tier, so existing paths keep working.

```sh
python3 scripts/artifact_store.py status
python3 scripts/artifact_store.py plan
python3 scripts/artifact_store.py offload --until-free-gib 100
python3 scripts/artifact_store.py relink           # fail over after a volume change
python3 scripts/artifact_store.py fetch NAME       # bring a copy back to local disk
```

- A tier is usable only when its mount point is a distinct mounted filesystem and its root holds the marker that `init <tier>` wrote.
  A missing mount is never created, so a write cannot land on the local disk by mistake.
- A directory moves only when nothing in it changed for 48 hours, no live lease names it, `lsof` finds no open handle, and git tracks none of its files.
- The tool copies with `rsync` to a `.partial` path and compares the whole tree with the manifest before the rename. A mismatch keeps the partial copy and the source.
- It then hashes the source again. The local directory is deleted only after the link resolves to the verified copy.
- SMB does not keep file modes, so verification ignores them and `fetch` restores them from the manifest.
- `relink` switches a link to the next available tier. When no tier is available the link dangles, and `status` and `relink` name the volumes to mount.
- `archive` packs a directory into one `NAME.tar.zst` on a tier and links `artifacts/NAME` to that file. It takes the same `--tier`, `--until-free-gib`, `--jobs`, and `--exclude` options as `offload`. One large sequential write is far faster than many small SMB writes. Zstd saves only about 25%, because most bytes are PNG.
- The archive is verified by streaming it back through the hash manifest. An archived directory is not browsable. Run `fetch NAME` to unpack and verify it.
- `--exclude NAME` leaves a directory in place, such as one a live session writes. A directory that changes during its copy stays local, and its copy becomes a `.partial` that `rsync --delete` tops up on the next run.
- `--until-free-gib` skips a directory that does not fit in the tier instead of stopping, and the tool never fills a tier.
- Raise the file-descriptor limit (`ulimit -n 20000`) before a run with `--jobs 4`; rsync fails with "Too many open files" otherwise.
- A measured write to the Kuluu share ran at about 29 MB/s, so `offload --until-free-gib` runs best in the background, largest directories first.
- `stage-workers [--dry-run]` moves idle worker directories from `build/` to `artifacts/build-<actor>`, as step 3 of the sweep does.

### Uploads over ssh

A host that reaches the tier over a slow or unreliable network writes to it over ssh, not through the SMB mount.
Set `"ssh": "<host>"` on the tier in that host's `artifacts/.index/config.json`. Leave it out on the Mac mini, where the tier is a local disk.
`archive`, `publish`, and the sweep then need no mount. `offload`, `replicate`, `fetch`, `relink`, and `share-index` still use it.

- The tool packs and checks the archive in `artifacts/.index/outbox`, uploads it once, and compares the SHA-256 on the host before the rename.
  Through the mount, the same checks read each archive back twice over the network.
- A lost connection resumes at the last byte that arrived. After six attempts without progress the run fails and keeps the packed archive; the next run continues it.
- Every remote command first checks the tier marker, so an unmounted volume on the host receives nothing.
- Packing needs local free space for the directory plus 15 GiB. A directory that does not fit is reported and stays.
- After `archive`, the link at `artifacts/NAME` dangles until the share is mounted.

### Shared index and publishing

`artifacts/*` is ignored by Git, so a path a runsheet or Bead cites exists only on the host that made it.
Workers write cited evidence to the main checkout's `artifacts/<actor>/`, so a worktree removal cannot take it.
`worker_worktree.py` links a worktree's `artifacts/<actor>` to that directory. The bead-cycle skill states the rule.
The kuluu tier therefore holds a shared index in `.store/.index`, next to the archives. It has one `<name>.json` entry and one gzipped manifest per directory.
Each host reads it through the mount. The Mac mini reads it as a local path.
The per-host `artifacts/.index` stays as a local record of directories this host replaced with links.

```sh
python3 scripts/artifact_store.py [--wait SECONDS] publish NAME [--replace]   # archive now; keep the local copy
python3 scripts/artifact_store.py fetch NAME                                  # on any host without NAME
python3 scripts/artifact_store.py share-index                                 # copy existing local entries to the shared index
python3 scripts/artifact_store.py evidence-dir [--actor ACTOR]                 # print artifacts/<actor> in the main checkout; link a worktree to it
python3 scripts/artifact_store.py locate PATH...                              # find where an old cited path went; read-only
```

- `publish` ignores idle age and size. It refuses a name that a live lease mentions, a link, a hidden name, a directory without files, and `artifacts/network`, which holds `login.cert`.
  It records `origin_host` and `published` in the entry. A name that is already published needs `--replace`.
- Run `publish` from a worker worktree. It reads that worktree's `artifacts/NAME` first, then the main checkout's. The index, tier ids and store lock stay in the main checkout.
- `evidence-dir` takes the actor from `BEADS_ACTOR`. In the worktree of a worker of that actor, it takes the worker's name.
  It moves a worktree's real `artifacts/<actor>` to the main checkout once.
  It refuses when both directories exist; move the files by hand, then rerun.
- `locate PATH` checks a live worktree, `build/worktree-archive/<branch>`, `artifacts/worktree-archive-<branch>`, then the local and shared indexes.
  It prints the path, or the store name to `fetch` and the host that published it. It exits 1 when a path is missing.
- `scorecard_store.py set --evidence` refuses a cited path under `build/` or in a worktree.
  It also refuses an `artifacts/<name>` path in neither the main checkout nor the shared index, and a missing `docs/` path.
- A busy store lock makes any locking command wait up to `--wait` seconds (default 120). `--wait 0` refuses at once. Stdout stays JSON. `publish` also prints one `published NAME: ...` line to stderr.
- `publish` changes no local index entry or link, so it takes only the shared index lock, for up to `--wait` seconds.
  An offload sweep that holds the local store lock for many minutes does not block it.
- The archive is verified against the manifest before its rename. The tool refuses a directory that changes while it is packed, so publish after the run ends.
- `fetch NAME` with no local `artifacts/NAME` unpacks from the shared index. It checks the archive SHA-256 and then the manifest, and restores modes. It refuses an existing local name.
- `archive --tier kuluu` also lists its result in the shared index. `share-index` covers entries made before this existed.
- Writes to the shared index hold `.store/.index/share.lock`, so two hosts cannot interleave them. Writes to the local index also hold the local store lock.
- Each host runs `init kuluu` once. It records the id from the existing tier marker and does not change the marker.
  Until then, every command on that host refuses the tier. The Mac mini's `/Volumes/Kuluu` is a mounted volume, so the mini needs it too.
- On a host where `.store` is a plain directory, set `KULUU_ARTIFACT_SHARED_ROOT` to it. The override still needs the tier marker.
- `--artifacts DIR` points any command at another artifacts root.
- `runsheet_check.py` reports a missing `artifacts/<name>/...` path as `shared` when the shared index holds it. Otherwise it reports it as local-only on no host.
- A worker publishes every artifact directory that a runsheet or Bead cites, at the end of its run.

This is host tooling with no reference-client counterpart. `python3 -m unittest discover -s scripts -p test_artifact_store.py` covers unmounted tiers, marker mismatch, corrupt copies, failover, and fetch.

## External volumes and worktree retirement

The reserve applies to the workspace filesystem, not to the sum of mounted volumes.
Check both filesystems before selecting a storage action:

```sh
df -h / /Volumes/Kuluu
python3 scripts/storage_hygiene.py
python3 scripts/lease.py list
git worktree list --porcelain
```

Move artifact directories only with `artifact_store.py`; it checks leases, open files, and idle age, and verifies each copy.
Do not link Kuluu paths onto a volume that only one host mounts, such as a personal external disk.
Do not move the Git common directory, the original `/Users/jon/src/ffxi`, or live databases.
Do not replace a shared checkout, a running executable, or an active Cargo target.

The current hygiene tool does not follow symlinked targets or evict external-volume profiles.
Moving a target behind a symlink removes it from this tool's enforced target budget and cleanup coverage.
Do not assume an external target contributes to the workspace free-space reserve.
Inspect both volumes separately, and do not weaken the existing symlink or filesystem guards.
Builds also need their target, cache, leases, and executable provenance checked after a move.
Prefer leaving active targets in place and using existing idle-intermediate cleanup first.

A registered worktree is not unused merely because it is old or marked prunable.
Before retiring one, check its owner, active sessions, leases, processes, builds, and open files.
Inspect `git status`, untracked and ignored evidence, submodules, and commits not preserved elsewhere.
Keep the worktree if any state or ownership is uncertain.
For a confirmed unused worktree, use Git's worktree removal workflow from its owning repository.
Do not force removal, prune shared metadata, or delete its branch without independently checking the consequences.
Keep the original `/Users/jon/src/ffxi` repository unchanged unless explicitly authorized.
Record the worktree, preserved changes and evidence, checks, and resulting free space in its Bead.

## Inspection and configuration

Report without creating configuration, receipts, logs, or maintenance locks:

```sh
python3 scripts/storage_hygiene.py
```

Apply the policy or override thresholds for one invocation:

```sh
python3 scripts/storage_hygiene.py --apply
python3 scripts/storage_hygiene.py --cap-gib 100 --target-gib 80 --min-free-gib 60
```

Foreground and background maintenance read `artifacts/storage-hygiene/config.json` in the primary Git checkout.
Installation writes the default configuration when no configuration exists.
Its fields are `cap_gib`, `target_gib`, `min_free_gib`, `incremental_cap_gib`, `retire_idle_hours`, `warm_hours`, `worktree_sources`, and `protected`.
Environment overrides are `KULUU_CAP_GIB`, `KULUU_TARGET_GIB`, `KULUU_MIN_FREE_GIB`, and `KULUU_INCREMENTAL_CAP_GIB`.
Environment values override configuration and command-line thresholds.

Applied runs keep only `latest.json` and `previous.json` beside the configuration.
Reports include enrolled roots, allocated bytes, proposed actions, free space, and skipped paths.
Action paths name intermediate roots; individual runtime libraries and symlinks within those roots are retained.
Allocated blocks are deduplicated by inode across the inventory.
Native physical `du` traversal avoids slow individual file-stat calls.
Python counting handles large argument lists and concurrent file removal.
Projected savings remain estimates because hardlinks, APFS sharing, and concurrent writes affect physical recovery.
Actual free space is read again after deletion.

Linked worktrees resolve the Git common directory to share configuration, receipts, reports, and maintenance locks.
Wrapper receipts record profile use without changing compiler flags or artifact identities.
Avoid separate target directories unless isolation is required for a concrete build or verification task.
Keep justified auxiliary outputs below an enrolled `target*` root and remove their intermediates through this policy.

The previous incremental-only policy remains available for narrow troubleshooting:

```sh
python3 scripts/storage_hygiene.py --incremental-only
python3 scripts/storage_hygiene.py --incremental-only --apply --examples-days 3
```

That compatibility mode retains its previous 32 GiB free-space default and never evicts dependency artifacts.
It does not enforce the shared output budget.

## Background operation

Install or remove the hourly job:

```sh
python3 scripts/storage_hygiene.py --install-launchagent
python3 scripts/storage_hygiene.py --remove-launchagent
launchctl print gui/$(id -u)/com.kuluu.storage-hygiene
```

The job uses the existing Python interpreter and workspace script, without copying or renaming executable artifacts.
It lowers CPU priority without applying macOS background I/O throttling.
It runs hourly while the user session is available. It does not start a sweep during installation.
Each background run first calls `claim_reap.py tidy`, which removes finished worktrees; see `build/flow/worktree-prune.log`.
The job includes the artifact step. It needs `/opt/homebrew/bin` on its `PATH` for `zstd`, which the job sets.
Standard streams go to `/dev/null`; the two structured reports provide bounded operational logs.
Removing the job leaves configuration and reports available for inspection.
The job requires this workspace and interpreter to remain at their installed paths.

## Names from before the rename

This tool was `target_hygiene.py`, and its LaunchAgent was `com.kuluu.target-hygiene`.
Linked worktrees run their own copies of these scripts, so the rename has two stages.
Stage 1 is in place. Old and new copies share one state directory and one lock.

| Old name | Status in stage 1 |
| --- | --- |
| `scripts/target_hygiene.py` | A shim that runs `storage_hygiene.py`. An installed LaunchAgent keeps working through it. |
| `com.kuluu.target-hygiene` | `--install-launchagent` replaces it with `com.kuluu.storage-hygiene` after the new job loads. |
| `artifacts/target-hygiene/` | The real directory. `artifacts/storage-hygiene` is a link to it, made at the first write. |
| `.target-hygiene.lock` | Held together with `.storage-hygiene.lock` in the target directory. |

On each host, run `python3 scripts/storage_hygiene.py --install-launchagent` once.

Start stage 2 only when each host, the Mac mini and the MacBook, meets all these conditions:

- The main checkout has stage 1.
- Each path from `git worktree list` that has `scripts/build_storage.py` defines `link_state` in it.
  A worktree without it must merge `main` or retire. It counts even when no session uses it.
- `launchctl print gui/$(id -u)/com.kuluu.storage-hygiene` finds the job.
- `launchctl print gui/$(id -u)/com.kuluu.target-hygiene` finds no job.

Stage 2 removes the shim, the old lock name, and the old state name from the scripts.
Then, on each host, hold `maintenance.lock` in the state directory while you replace the link with the directory.

## Source provenance

Cargo compares timestamps, so another checkout's older sources can look fresh.
`scripts/cargo_provenance.py` stores a source receipt in each output directory and removes stale fingerprints before Cargo starts.
The receipt records one digest for each local package root and one global digest.
Local packages include workspace members and path packages outside the member list, such as `[patch]` entries.

A changed package invalidates itself and each package whose files name a path inside it.
Examples are `#[path]`, `include_str!`, C includes and symlinks.
Then the guard also invalidates every package that depends on an invalidated package.

Other packages stay cached.

A file outside every package root is an input only of packages that may read it at compile time.
Rust code that includes a data file, such as `include_str!("../../docs/x.json")`, reads that file only.
Data files have extensions such as `json`, `txt`, `yaml`, `png` and `ttf`.
Markdown is not data, because doctests can include code.
A read of code, a directory, or a symlink reaches the whole top-level directory, such as `vendor/`.
A build script or procedural macro reaches the whole top-level directory of each path it names.
The guard also scans each reached directory for further paths.
Paths inside a data file of a package without build code are not reads, such as a web manifest's `"scope": "../"`.
In these cases a package reads every other package and every file outside the package roots:

- build or macro code that calls `parent()`, `ancestors()` or `Command::new`
- a file that names the absolute workspace path
- a package file that is not UTF-8 and not data
- a read of a file in the workspace root that is not data
- any listed `.cargo` directory, which can pass paths through `[env]`

Each reader's selected files are part of its package digest.
Files that no package reads, such as most of `docs/`, `scripts/` and `.agents/`, are in no digest.
Edits to them keep fingerprints and receipts valid.

The receipt covers tracked and nonignored files only. Ignored artifacts and `.beads` are excluded.
Tests that open files at run time read current bytes on each run, so the guard does not certify those reads.
Examples are `docs/` evidence records and `vendor/server` data that tests locate through `parent()`.

After Cargo exits, the guard repeats the snapshot. A changed input fails with "Sources changed during Cargo".
An edit to a file that no package reads does not fail the check.
Do not edit package sources, manifests or read files while the wrapper runs.
Preserve the failed receipt, then rerun the wrapper against a stable tree. Do not disable the guard to excuse concurrent edits.

These changes invalidate every local package and its dependents:

- any `Cargo.toml`, `Cargo.lock`, `rust-toolchain`, `rust-toolchain.toml`, `clippy.toml` or `.clippy.toml`
- any file below a `.cargo` directory, or a changed package layout or dependency graph
- a missing receipt, a receipt from an older schema, or a different source root
- `cargo metadata` that does not give the complete local package set

The guard always runs its own `cargo metadata` with `--locked --offline`.
So the guard never writes `Cargo.lock` or uses the network.
A stale lockfile makes the query fail, and then the guard invalidates every package.

The guard does not see paths that a build script gets from environment variables.
It does not see Cargo configuration outside the checkout, such as in a parent directory or `CARGO_HOME`.

## Verification and provenance

```sh
python3 -m unittest discover -s scripts -p test_storage_hygiene.py
python3 -m unittest discover -s scripts -p test_build_storage.py
python3 -m unittest discover -s scripts -p test_build_slots.py
python3 -m unittest discover -s scripts -p test_build_cache.py
```

Fixtures verify real Cargo build locks, cold rebuilds, preserved runnable outputs, and unaffected profile reuse.
Additional cases cover discovery, protected paths, symlinks, accounting, receipts, configuration, and LaunchAgent lifecycle.
This is host build tooling and has no executable game-reference counterpart.

The original incremental strategy and its source identities remain recorded in `storage-hygiene-sources.json`.
The shared storage policy extends that strategy to compiled intermediates.
Cargo's [global cache collection](https://doc.rust-lang.org/cargo/reference/config.html#global-caches) does not manage compiled build artifacts.
The [build-cache documentation](https://doc.rust-lang.org/cargo/reference/build-cache.html) describes the intermediate layout as internal.
The safety fixtures verify the installed Cargo implementation instead of assuming the layout remains unchanged.
