# Transfer simulation

Edit a copy of pump.spec.json. Use the pump_schema in owhmi project catalog.
Keep labels distinct and preserve the pressure binding. Array positions define
signal IDs. Regenerate into a fresh directory with owhmi project init NEW --pump FILE.
Run owhmi project validate NEW and owhmi project diff OLD NEW. Inspect the generated
signals and verify the candidate using scripts/pump_station.py in the matching
OpenWebHMI checkout. Report the revision and observed results. Keep this simulation
offline. These files contain no gateway configuration or authorized device writes.
