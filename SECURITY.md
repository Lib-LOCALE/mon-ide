# Security policy

Mon IDE is preview software. Security fixes target the latest preview and the `main` branch.

Report suspected vulnerabilities privately through GitHub’s **Security → Report a vulnerability** for this repository. Include a minimal reproduction, affected versions and the expected impact. Do not post credentials or private files in a public issue.

When packaged as a Flatpak, Mon IDE runs in an isolated sandbox by default. Enabling **Host mode** (`flatpak-spawn --host`) in the integrated command panel explicitly delegates command execution (`cargo`, `git`, `rust-analyzer`) to the host system; enable it only for trusted projects.
