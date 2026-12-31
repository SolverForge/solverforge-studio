# Build and share an optimizer

## Problems and directories

**Problems → New Problem** needs a name. Add a definition when you know what
must be decided, which constraints matter and what to optimize. Each save
preserves the previous definition. No working directory is required.

A Problem owns the work done in it: formulations, runs and experiments. Each
belongs to one Problem. Models, datasets and sessions are shared, so two
Problems can use the same stock model. **Activity** lists the Problem's work,
newest first, with each run's outcome, profile version and score. **New run**
adds a row in **Runs** that is already filed in the Problem.

Work started inside a Problem belongs to it, and the model and dataset it used
appear there too. From the global pages, choose a Problem beside **Solve** or
name a new one. Leave it **Unfiled** to try something first, then use
**File in Problem…** on the run, experiment or formulation. Opening a file never
creates a Problem. **Archive…** keeps the history and leaves shared models,
datasets and sessions alone. Under **Models** and **Datasets**, **Linked** marks
a current link, **Used** means an owned run or experiment used the record, and
**Also in** names the other Problems that link to it. **Unlink** changes this
Problem only and keeps that history. Fill, Move and replan save their new datasets under the
Problem selected in the inspector's workspace.

For an unused custom model, **Remove… → Remove engine** keeps the definition,
datasets, profiles and runs. **Build again** restores execution from the project.
The equivalent `model_remove` argument is `keep_data: true`. Selecting **Also
delete the model and its data** permanently removes those records, but leaves
project files alone. Existing uses can block a deletion. Studio lists them, and
each opens the record to unlink or remove first.

**Formulations → Versions** lists every content Studio recorded for a file.
Each opens from Studio's own copy, even after the file changed or moved.

A Problem can prefer one of a model's profiles: in **Runs**, choose the profile
and Problem in a new run's row, then **Prefer … for …** beside the plan. It keeps that exact version when the shared profile is
edited, until you choose **Use v2** under the Problem's **Models**.

**Trace** on a run names its Problem and definition revision, experiment,
dataset, build, profile version and formulation. Press T to move there and
Enter to open one. **Back** (Alt+Left) restores the previous page with its
filters, selection and position.

In **Sessions**, **Directory** is the agent's working path; the separate Problem
control links the conversation to the work.

**New directory** creates an empty folder. By default **New model** creates a folder
under `projects/managed/<name>` in Studio’s data directory and prepares an
agent brief. Use **Choose location** to pick another parent. Registering a model builds existing source. For LP and MPS files,
start with the [formulation guide](formulations.md).

## Bring your own scheduling or routing model

Choose **Models → Register model from folder** and point Studio at the folder that
contains `solverforge.app.toml` and `Cargo.toml`. Choose **Review project**,
check the resolved folder and warnings, then choose **Build and register**.
This runs project code on your machine, so use a project you trust.
You need Cargo and a working Rust toolchain. The first build downloads dependencies unless you already have them.

The [crew assignment](../../crates/service/tests/fixtures/custom/crew-tasks) and
[route planning](../../crates/service/tests/fixtures/custom/route-visits) examples
show the project layout. Edit a rule in the source, then register the folder
again to rebuild. Your source stays in that folder. New runs use the new
build. Runs already queued keep the executable they started with, even if
you rebuild before they start solving.

To check a change, select the original build and the new build in
[Experiments](plans.md#compare-optimizer-versions). Keep the profile fixed
to isolate a code change. To test a profile instead, use the same build twice
with different settings. Variants must share a parent and accept the same
data. Check the paired results on each dataset before using the held-out
ones. The Markdown report records which builds ran and the budget they used.

### How Studio draws your plan

A registered model is drawn as an assignment board until its project says
where its records are and when they happen. Ask the agent ("show my
deliveries on a map, mark the late stops") or run the bundled CLI yourself:

```bash
solverforge generate semantics visits --place lat,lon --late late_visit
solverforge generate semantics vans --start-place-via depot_idx:depots
solverforge generate semantics shifts --start start --end end --time-unit datetime
```

This writes `[semantics]` into `solverforge.app.toml` and leaves your Rust
untouched. Coordinates are whole microdegrees (degrees × 1,000,000), because
SolverForge records cannot hold floats. Register the folder again: records with places draw as routes on
a map, with a timeline when they also have times; records with times alone
draw as a timeline. Runs you already have redraw with the new build, with the
same plan and score. Studio refuses a declaration it cannot draw (a missing
field, a field of the wrong type, an unknown constraint) before it builds.
The [delivery rounds](../../crates/service/tests/fixtures/custom/delivery-rounds)
and [press line](../../crates/service/tests/fixtures/custom/press-line)
examples show both.

To start from a description, connect the tools below, then choose **Models →
New model**. Name the project and describe the decisions and rules. **Create
and review** opens an editable draft in the new project's chat. Send it when
you're ready. For example:

> I have twelve stewards and ten gates. Give each gate one steward and keep
> two people free. Check which SolverForge CLI the host accepts, generate the
> project in this folder, register it, then show me the first feasible plan.

Studio bundles SolverForge CLI 4.4.0 and its complete `solverforge-modeling`
skill. You don't need to install either. **New model** checks the toolkit and
Rust 1.95 or newer with Cargo. If Rust is missing, follow the installer link,
restart Studio and try again. The first build needs access to crates.io unless
the dependencies are cached.

Pi loads the bundled skill and CLI privately. The editable model draft tells
Hermes where to read the skill and which executable to use without changing
your profile. A remote Hermes session must be able to access the project and
Studio tools at the same paths. If it cannot, use a local connection or start
a new model with Pi. Studio never switches agents for an existing conversation.

Studio runs SolverForge 0.32.2, the scaffold target of SolverForge CLI 4.4.0.
The host accepts both the generated `0.32.2` requirement and an exact `=0.32.2`
pin. To use the same release outside Studio, run `cargo update -p solverforge
--precise 0.32.2` in your project and keep its `Cargo.lock`.

## Verify a model before comparing it

1. Generate an isolated CLI project, implement every placeholder, build, register, and expose it in the same catalog as the stock models. Score weights and search settings stay separate from business truth. The build identity is recorded, and Studio shows that the binary running contains the intended change.
2. **Check before measuring speed.** First score fixed plans without search and compare every rule with the judge, or with the parent model for a variant. Then run with SolverForge's `full_assert` mode, which compares incremental and fresh scores after every move. Only then search.
3. Practitioner-directed moves, replanning, decomposition and custom algorithms are reviewed source. External implementations run through a versioned file and process contract, and every output they produce is checked.

## Edit a variant

![A registered model: its rules, source folder, build actions and datasets](../../assets/screens/build.webp)

Record the build identity before comparing results. Two runs with the same
model name can use different source. Match the build first, then compare the
profile, dataset and termination settings.

Open the registered model and choose **Edit variant…**. Select a Rust file
or `solver.toml`. Studio saves edits as a draft and restores the newest draft
when you return. The draft selector also lists changes proposed by your agent.

Choose **Review** to see additions and removals. **Revise** keeps your edits;
**Discard** deletes the draft. Choose a new folder and model ID, then **Accept**
to build the copy. The original folder stays untouched.

The completed build shows the binary, source, `Cargo.lock` and `solver.toml`
hashes alongside the compiler, target and profile. Hover for full values or
open `build.json` beside the executable. **Base build** shows these details
when editing another variant. If you edit the source on disk, choose **Build
again** before starting another solve or experiment.

Open the built variant in **Edit variant**, select a working dataset and choose
**Check against** the parent. **Fixed plan** compares the same assignments in
both models. If they disagree, open the dated regression dataset to inspect
the reduced case. **Search** runs a separate build with full assertions for
up to 2,000 steps. A mismatch means the scores disagree. Unknown means the
check could not finish. You can still run an experiment; the report keeps
the warning shown when you started it.

## Give another engineer the optimizer

If your colleague only needs the plan, export it as JSON. To let them solve
another instance without Studio, open a completed run and choose **Export
optimizer**. You can export any of the four built-in models or a registered,
self-contained SolverForge CLI project that uses crates.io dependencies.
For a registered project, review the listed Rust files, manifests, solver settings and licenses before including them.
Check for private data embedded in the code. Studio refuses symlinks in the
source tree, build scripts and local dependencies. If the code changed or
the run predates source tracking, register the project and run it again.

The default export includes the source and a Cargo lockfile. It leaves out
your dataset. To reproduce a particular run, select **Include private dataset,
saved plan and effective settings**. Check who can read the folder before
you share it. On Linux, run
`sh replay.sh` in the folder to check the saved score and feasibility, reject
malformed input and start a fresh solve. See `MODEL.md` for prerequisites.

For the built-in two-crate example, open **Check → Export sample optimizer**
and choose a new folder. The CLI equivalent is `studio-service export-dispatch dispatch-kit`.
The folder contains the SolverForge source, locked dependencies and an
independent checker. Follow `MODEL.md` in that folder to build without Studio,
reproduce the six-minute plan and check why Van 3 rejects both crates together.
This command exports only the fixed example. It does not read your projects or chats.
Follow `MODEL.md` to extract `request.json` or `pinned-request.json` from the checker output.
Choose **Check → Import plan** and select that file. Studio rechecks the assignments
and pins against the original LP and the independent crate count. It saves
the last verified import beside the active plan without replacing it.

For worked examples, see the
[packing check](case/packing.md) and [model export notes](case/export.md).

## Find records

The sidebar works with or without a Problem. **Datasets** and **Profiles**
list records from all models. Search for a model name to narrow the list.
Click the same sidebar icon again to return from a detail view. **Runs**
includes jobs started in chat. Runs, Experiments and Formulations name the
owning Problem and filter by it, or by **Unfiled**.

Right-click a record for everything you can do with it: open it, start a run
from it, rename, duplicate, export or delete it. Bars in a plan, stops on a map,
chat messages, plan changes and digests answer too. `Shift+F10` or the Menu key
opens the same menu beside the selected row, and the edit menu in a text field.
A right-click never starts or removes anything by itself, and **Delete…** first
shows what would go with the record. In a table, `F2` renames, `Ctrl+C` copies
the ID and Delete asks to remove.

Under **Artifacts**, paste part of a SHA-256 digest and click
**Inspect**. Studio verifies the whole file before showing the first 32 KiB.

## Connect Pi

Studio includes the standalone [Pi](https://github.com/earendil-works/pi) runtime.
In **Settings → Connections**, enter your provider ID (for example `openai`)
and API key under **Pi · this computer**. Save the key and select the mint π
for new sessions. Pi stores the key in its own agent directory under Studio’s
data folder. Saving a key does not test the provider. Send a message to check it.

Pi tools run locally as your user. The selected directory is the starting folder; tools
can change files outside it. Hermes approvals do not apply to Pi.

## Connect Hermes

Chat and local tools have separate connections. A working chat session alone
does not confirm that Hermes can call the local Studio service. Check both
entries here before asking the agent to edit a project.

In **Settings → Connections**, leave **Gateway address** blank for automatic
discovery on this computer. For another gateway, enter its HTTPS address and
choose **Connect**. Studio asks for a session token or a username and password,
depending on what that gateway supports. HTTP and WS send credentials without
encryption. Use HTTPS or WSS over untrusted networks.

By default, sign in again after closing Studio. **Remember me** saves only the
verified session token in the system credential store for that address and
profile. Studio never saves your password. A former SSH alias needs a gateway
address before Studio can connect.

Studio uses the same workspace tools as Hermes Desktop. Hermes controls which
tools are available and when they need approval. Solves run on this computer.
A remote gateway can chat without access to this computer’s files or service.

Where the Hermes terminal can run the local `studio-service` executable,
`studio-service catalog` lists operations and their input schemas. Pass one
JSON object on standard input. For example, in a shell:

```sh
printf '%s\n' '{}' | studio-service call project_list
```

Use the returned `project` directory ID for Check and relative paths.
Catalog calls accept absolute paths without it. `problem_list` returns separate
IDs; pass `problem` and `problem_revision` together to scope a submission. Keep the same `request_id` when retrying a write.
Each command exits after printing its result; ongoing solves stay in Studio.

**Upgrading:** If you previously connected Studio as an MCP server, open
Hermes Connections and inspect the server commands. Remove only entries that
launch `studio-service` with `--mcp`, including any per-project copies. Leave
other servers, including standalone SolverForge Workbench, in place. Studio
never edits your profile.

Every caller still needs a current revision for edits and a matching digest
to apply a checked preview.

Studio works fully without an agent. Solving, checking and history never need
one.

## Manage conversations

The three most recent Studio chats
stay within reach. Use `Ctrl+N` for a new chat, `Ctrl+B` for the sidebar and `Ctrl+J` for the chat pane. Open **Sessions** (`Ctrl+Shift+F`) to search all your Studio
conversations, pin a favorite or filter by directory, harness and model. The gold
winged helmet identifies Hermes; the mint π identifies Pi. Hover for names.
Search matches session metadata, including the title and harness, without
loading transcripts. Choose the icon next to **New session** to set the owner
of future chats, including `Ctrl+N`. Open a result to return to its original
harness. Both can work at once, even in one folder. They share changes to
files but keep their own history and memory. Avoid simultaneous edits to the
same file. Other [Hermes](https://hermes-agent.nousresearch.com)
conversations stay out of the list.

Choose **HUD** to keep chatting while you work. Drag the title to move the chat
or the bottom-right corner to resize it. **Minimize** leaves a status pill you
can click to restore the chat. **Full chat** expands the same conversation.

**New session** uses the filtered directory. With **All directories** or **No directory**
selected, it starts a conversation without a directory. Turn on automatic resume in
**Settings → Connections** for each directory where you want it. When Hermes asks
for approval or asks you a question, answer in the conversation. Type `/` to run
one of your Hermes skills or read-only commands such as `/help`. **Stop** ends
the running turn, and **Rename** changes the conversation's title in its harness and
in the list. Closing a conversation leaves the Problem and its runs intact.
