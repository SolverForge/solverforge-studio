# SolverForge Studio walkthrough

[Install Studio](installation.md) · [Check a formulation](formulations.md) · [Inspect plans](plans.md) · [Build a model](projects.md) · [Export an optimizer](case/export.md)

## Check a plan

### Find an assignment that the equations allow but the business rejects

![Placement check with intersecting cartons](../../assets/screens/packing.webp)

The [packing example](case/packing.md) has a three-minute optimum if you count cartons alone. Inspect the placements to see why two cartons overlap. Compare this with the [van sample](formulations.md), where the original equation itself rejects the extra crate.

### Follow a field-service route

![Turin field-service plan using cached roads on Linux](../../assets/screens/turin.webp)

Roads and background tiles are separate. A cached network covering the area can supply a route offline. A missing path interrupts the line. Select the affected leg to see the reason. [Compare the map and timeline](plans.md#follow-a-delivery-across-milan) to distinguish time driving from time spent at each stop.

### Hand off the result

Share a plan as JSON. To solve another instance outside Studio, [export the optimizer](projects.md#give-another-engineer-the-optimizer). Include run data only when the recipient may see it. [Replay and check the exported result](case/export.md#export-a-completed-optimizer-run) before relying on it.

## Windows 11

![Studio’s Projects window on the Windows 11 desktop](../../assets/screens/windows.webp)

The portable ZIP opens with `studio.exe`. The MSI adds a Start menu entry. Both use a per-user service, so closing the window does not stop a solve. Back up the data folder and project files before changing versions. [Installation and rollback](installation.md#windows) covers both packages.

### From a model to a plan

Open **Models** to see the rules in each model. A rule count describes the model; it does not tell you how many rules a particular plan breaks.

![The four built-in models in the Windows desktop application](../../assets/screens/models.webp)

In **Datasets**, choose a scheduling example. Choose **Inspect plan** to see when tasks start and which resources they occupy. For staff schedules, [replay the roster](plans.md#replay-a-roster) to inspect a particular moment in the search.

![Task scheduling on Windows 11 with the timeline and resource lanes visible](../../assets/screens/windows-schedule.webp)

### What happens when a comparison stops?

![An interrupted comparison on Windows 11 with the two repeats and their budget](../../assets/screens/windows-experiment.webp)

Studio keeps the results it recorded. In the Windows 11 VM, two runs executed concurrently. **Stop** left both incomplete. Interrupting the service during another pair left two failed runs after recovery. Neither experiment retained CPU or memory reservations. Compare only completed, checked results when choosing a winner.

### How these images were captured

The Windows captures show Studio 0.1.0 at `98c2d52` on Windows 11 Pro with a VirtIO display adapter and no hardware acceleration. Qt selected software rendering. At 1440 × 900 the 1,000-crate view took 32.84, 33.26 and 36.06 ms per frame at p95 for 100%, 150% and 200% scale. Explicit software mode took 33.66, 33.81 and 34.96 ms. The project accepted the VM readings above the 33 ms target. These measurements do not describe a hardware GPU.

## For contributors

[Architecture](installation.md#how-it-fits-together) · [API map](../../WIREFRAME.md) · [Product plan](PLAN.md) · [Development and verification](WORK.md) · [Design history](direction/DIRECTION.md)
