# Checking fixed placements

Copy [packing.lp](packing.lp) and [its mapping](packing.lp.mapping.json) into the
same folder. Keep the filenames together so Studio can associate each carton
with the variables in the model.

![The placement check highlights intersecting cartons in Rack X](../../../assets/screens/packing.webp)

Open a project containing `packing.lp` and `packing.lp.mapping.json`. In Formulation, select `packing.lp`, solve the original, then choose Assignment → Use result values. Review the coordinates and choose **Approve and check placements**.

The optimum costs three minutes. The three cartons meet the count limit in Rack X. A and B intersect: A ends at x = 60 cm and B starts at x = 50 cm. C only touches them at y = 40 cm. Select B in 3D to reveal the oriented dimensions and its matrix column. Save the regression before changing the assignment. Moving B to Rack Y (`ax=1, bx=0, cx=1, ay=0, by=1, cy=0, az=0, bz=0, cz=0`) removes the intersection at a total cost of five minutes. Rack Z costs less but is only 90 cm wide. B extends to x = 110 cm there. Moving A to Rack Z instead costs four minutes and fits.

![A corrected assignment separates the cartons across racks](../../../assets/screens/corrected.webp)

The three-minute bound belongs to the count model. It does not certify
physical fit. If a placement is missing from the mapping, treat that part of
the plan as unknown, even when the mapped decisions pass.

## Mapping other models

Add `capacity.geometry` to a source-bound `studio-one-hot/1` mapping. Use the exact resource and decision IDs. The optional geometry object contains:

- `unit`: one length unit for the entire scene (`mm`, `cm`, `m`, `in`, `ft`). This is separate from objective and capacity units.
- `bins`: resource ID to positive integer interior dimensions `[x,y,z]`. Each bin has its own origin at the lower corner. Initial anonymous loads must be zero.
- `boxes`: decision ID to one cuboid, up to 1,000 decisions. `origin` is the minimum corner in the assigned bin, `size` the three positive local dimensions, `orientation` the local axis used along each bin axis. For example `yxz` transforms `[40,60,30]` into `[60,40,30]`. Origins are signed 32-bit integers; sizes are unsigned 32-bit integers. Choose a smaller unit for fractional lengths.

Positions stay fixed relative to whichever bin the assignment selects. A demand's quantity contributes to the capacity rule; it does not duplicate its box. The check tests bounds and positive-volume intersection in the same bin. It does not search for alternative placements, evaluate support or certify stability. Without geometry, the display is schematic. The section and exploded views change only the display.

## Keeping items apart

Set `capacity.forbidden_pairs` to `[["A","B"]]` in a copy of the mapping and move B's x origin to 60. Solve the unchanged LP and check the result after reviewing the load rules. All three cartons fit in Rack X without overlap, but A and B cannot share a rack. Moving B to Rack Y satisfies the separation rule.

Each pair names two distinct decision IDs. Order does not matter. Unknown IDs, self-pairs and repeated pairs invalidate the declaration. Separation applies to the assigned resource even without geometry and regardless of demand quantity. It does not test distance between items.
