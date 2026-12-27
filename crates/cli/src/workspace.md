# Offline simulation work

Read README.md and project/AGENTS.md. Start with `owhmi project inspect project`.
Keep IDs and the original source intact. Never guess device addresses.

Use fresh directories for candidates. If two people edited the same starting
revision, use `owhmi project merge ANCESTOR CURRENT PROPOSED --out NEW`.
On a conflict preserve both copies and report the conflicting fields.
Validate the candidate and compare its preview with the current revision.
Report changed files, revision IDs, mapping gaps and checks actually performed.

Keep private data and credentials outside this checkout. Do not run project
scripts, install packages, contact controllers, publish or push as part of
offline review.
