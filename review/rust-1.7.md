# Rust implementation review for 1.7.0

The previous activity combined Android controls with application behavior. [The complete 1.6.0 tree](https://github.com/sdfowler1977/Message-Filter/tree/99a5c7f3f1c36d540b6dd8d912f853ae71032be2) retains the former implementation, installer and build inputs. The [original activity](https://github.com/sdfowler1977/Message-Filter/blob/99a5c7f3f1c36d540b6dd8d912f853ae71032be2/android/Panel.java) remains available there for comparisons and recovery.

## Ownership

Rust defines the screens, navigation, field validation, queries, previews, assistant conversations, provider preferences, classification and review outcomes. The same dispatch function accepts events from Android through JNI and from a headless test with supplied platform results. The headless path records requests without granting access to Android services. Storage migrations, import compatibility, format versions, portable backup settings and CSV serialization are in `src/records.rs`.

## Remaining Android boundaries

| Managed bridge | Platform contract and behavior retained | Rust alternative and migration condition |
| --- | --- | --- |
| Panel, Notice | Activity lifecycle, accessibility, native text input, secure dialogs, permission and document results. The renderer binds Rust view descriptions to Android widgets. | A NativeActivity surface alone does not supply the existing accessible widgets and keyboard behavior. Individual bindings can move to generated JNI bindings when the same interactions and state restoration are verified. |
| Platform, Core, Files | Android SQLite handles and transactions, SharedPreferences, content URIs, Android cryptographic providers and notification channels. | Opening the same live database through a second embedded SQLite implementation would add a second connection owner. Retain the Android connection and move further operations behind typed JNI bindings with transaction and backup compatibility tests. |
| Incoming, Delivery, Action, Chats, MmsText | Android creates the receivers and services. They access Telephony, the notification listener, content observers, SMS permissions and delivery PendingIntents. | Native code cannot register a Rust struct as a managed service or receiver class. Keep the entry classes while moving portable decisions into Rust when the callback has sufficient data. |
| Models, Smart, ReviewRun, ReviewJob | ML Kit futures, Android Keystore, network transport, scheduled jobs, service lifetimes, content queries and cancellation. Rust supplies model requests, label parsing, routing, authorization, outcomes and retry policy. | Keep the system model and credentials behind the OS APIs. Move callback adaptation as equivalent native interfaces become available. Preserve concurrent model calls, cancellation and failure reporting. |

The APK still contains managed Android code and SDK bytecode. No language overrides were added. The release tests inspect both native libraries and the DEX files for representative screen controls and both JNI entry points. Review behavior and run the app separately from this regression check.

[Verification notes](../TESTING.md) distinguish the device tests of earlier releases from the current build.
