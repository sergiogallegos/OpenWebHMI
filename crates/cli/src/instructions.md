# Simulation scaffold v1

Treat `machine.spec.json` as source. Preserve stable IDs and inspect the supported schema with `owhmi project catalog`.
Regenerate with `owhmi project init ../new --spec machine.spec.json` into a fresh sibling.
Review the diff and run `owhmi project validate ../new`. Save `owhmi project preview ../new` output outside the project.
Open the JSON in Designer under Preview project and exercise Start, cycle, fault, clear and Stop.
Report any unsupported requirements and untested steps.

Mapping and alarm files are review proposals. Never run scripts, contact controllers or deploy from this workflow.
