# Spam Denied 2.0 engineering review

The [previous tree](https://github.com/sdfowler1977/Spam-Denied/tree/26f7f7e61cb5c956013fdd729a4b10b08ca5b089) preserves the 1.7 release, old package variants and their signed files. The new release has its own filename. The owner accepted a clean installation with a new key. Signing material is outside this repository.

## Rust contracts

The native controller owns setup, rules, screens, SMS selection, thread navigation and settings. The CLI invokes the same classifier, number normalization, delivery and response policies, request construction, prompt masking and validation. The Android background controller in src/ui/delivery.rs reads platform facts through the same JNI callback shape as the UI. It owns recipient keys, SQL for agent state and eligibility, queued review resolution, conversation context, checks before and after inference, and the decision to publish, alert, draft or send. A manual send invalidates queued generation before handing text to the modem. No report or test controls execution.

## Remaining platform boundaries

| Managed boundary | Inputs, outputs and reason for retaining it | Rust replacement condition |
| --- | --- | --- |
| Panel, Platform and Notice | Android Activity lifecycle, native widget events, permission results, role requests, document and contact picker results. Rust supplies screen nodes and commands. | Replace remaining rendering glue when a native Android surface supports the same accessible input and system picker contracts. |
| Incoming, Delivery and Screen | Android instantiates receivers and the screening service. These adapters translate telephony callbacks to Rust, invoke SmsManager, update Telephony provider records and return CallResponse under the platform deadline. | NDK-only activities cannot receive these framework components. Keep component declarations and migrate direct service calls if equivalent native bindings become available. |
| Core, Files and DispatchJob | Android SQLite transactions, SMS provider cursors, JobScheduler deadlines, encrypted streams, PendingIntent and notifications. No separate application database runtime. | Replace Android API plumbing where a Rust binding preserves concurrent access to the existing database, key protection and job lifetime. |
| Lists and Models | The platform supplies contact queries, HTTPS, decompression, Android Keystore and ML Kit AICore. Rust selects number policies, parses subscriptions and builds provider requests. | Switch transports when equivalent native access preserves Android certificate trust, key isolation, provider compatibility and the installed AICore model. |
| MediaFiles, MmsText and Delivery.Media | A ContentProvider handles Android URI grants and the carrier download callback. Rust parses WSP lengths, supported content types and part offsets. Android viewers receive individual parts. | Retain until native component registration, telephony downloads and per-URI grants have equivalent platform APIs. |

Direct JNI still requires managed Android component classes. Rust libraries and managed adapters are packaged together. This is a Rust-first implementation with managed framework code. It is not a certification of every R rule. The original background processing, Android UI rendering, SQLite coordination and network transport retain managed code. Optional models, online lists and number checks depend on their selected services. The baseline SMS and call rules work offline.

## Review findings

Independent review found that a SCAM verdict could leave an ordinary display category, a pending review could race delivery, and address formatting could split a conversation. The controller checks risk labels independently of category, invalidates pending classification before publication and normalizes incoming, outgoing and imported numbers. Schema version 5 also migrates older sender values without deleting colliding records. Historical exact duplicates that collide can retain their original formatting.

No test conversations, model weights, provider keys or private endpoints are packaged. See [verification and limitations](../TESTING.md).
