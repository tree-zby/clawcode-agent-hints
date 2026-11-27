# Patches

`archived/0001-api-extra-headers.patch` is the outbound-header hook proposed as
[ultraworkers/claw-code#3407](https://github.com/ultraworkers/claw-code/pull/3407)
and merged on 2026-11-27. It ships in Claw Code **v0.1.15**.

Do not apply it to v0.1.15 or later: the same changes are already in the release,
so `git apply` fails. Depend on the released tag instead; see the repository
README.
