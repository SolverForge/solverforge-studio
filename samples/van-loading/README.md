# The extra crate

Van 2 carries 98 crates and Van 3 carries 99, with room for 100 each.
Putting C-100 and C-101 on Van 2 costs 9 and 6 extra minutes respectively.
Pin C-101 to Van 2 and both the original and faulty optimizers find the same six-minute optimum.
Release the pin and the faulty optimizer claims zero minutes by putting 101 crates on Van 3.
Moving C-101 back to Van 2 fixes this plan, but the optimizer still needs its capacity rule corrected.

## See the fault

In Studio, press **Ctrl+P** or **Ctrl+K**, search for **Van loading sample**,
open it and choose **Check**.
Select the overload, select **C-101**, choose **Van 2**, then **Preview move**.
Compare the changed assignments with `load.lp` and the four cases in `observed.txt`.
Choose **Apply** to keep the repaired plan alongside its parent.

In the working copy, run `cargo test -p dispatch --test benchmark` with and without
`--features seed-capacity-fault` to see why the pinned benchmark alone misses the fault.
