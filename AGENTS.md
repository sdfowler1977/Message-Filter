# Spam Denied engineering rules

Follow the maintainer’s [R1–R22 review instructions](https://github.com/sdfowler1977/RLLM/blob/main/AGENTS.md) for this project. Keep decisions and product behavior in Rust, including native screen definitions, events, validation, classification, review and data formats. Use the same product code for command-line and mobile workflows.

Android framework components and managed SDK calls belong in the platform adapters. Document the exact contract for changes to the adapters, the Rust alternative evaluated, the behavior preserved and how to remove the dependency when the platform permits. See [the boundary review](review/rust-1.7.md).

Preserve current behavior, personal data and signing compatibility. Keep superseded work recoverable in Git and reference it from review notes. Keep provider secrets, personal endpoints, signing material and inbox content outside the repository. The user requested optional call screening via ROLE_CALL_SCREENING, while retaining the existing dialer.

Exercise the real app paths. Run the Rust and packager tests in the README and inspect the actual distribution file. Report any device checks that could not run. Tests and review evidence stay outside the mobile runtime. Never change language statistics to conceal implementation choices.
