# Inspecting a practitioner-run export

Run the exporter yourself in a project folder. For example, copy `load.lp` there and run `highs --write_model_file converted.mps load.lp`. Put `converted.mps.export.json` next to the result. Open the folder in Studio and select **Formulation → converted.mps → Provenance**.

This example records an actual Linux HiGHS export. Compute both hashes over the bytes you used (`sha256sum converted.mps load.lp`); output formatting and line endings can change the hashes.

```json
{
  "schema": "studio-export/1",
  "source_sha256": "a4329369b827fd23bb0583e64d54dbc568cfa9d7f5d54b2e79dc50c0bf07866b",
  "generator": "HiGHS 1.12.0",
  "working_directory": ".",
  "environment": "Linux x86_64",
  "arguments": ["--write_model_file", "converted.mps", "load.lp"],
  "units": "minutes",
  "inputs": [{"name": "load.lp", "sha256": "ebf794d680b41c84fd089e83a94b9b8c884e2b762a7232b02e7e9e98766146f5"}]
}
```

The declaration is a regular UTF-8 JSON file up to 1 MiB. `units` and `assumptions` (an array of strings) are optional. Use a short description of the runtime, never an environment dump. Exclude credentials and sensitive arguments: Studio retains the declaration in the revision. Arguments are separate strings and exclude the executable.

Studio checks the source digest before displaying the declaration. It compares each named input with the same name in the captured revision. A file outside the snapshot is marked **Not captured**, even if present on disk. A changed input is flagged separately from the result of replaying an assignment against the exported model. Studio never follows input paths or runs the declared command. Matching bytes do not establish that the declared command produced the model.
