# Message Filter Test 1.2.0

The installable test package is [Message-Filter-Test.apk](distribution/Message-Filter-Test.apk). Android shows **Message Filter Test**. Its ID is `local.filter.test` and version code is 4. The original APK and app data are separate. The test APK SHA-256 is `be98fa4d9d611da45f3fc6e474346a4a32ead7842bfb52de352204a31a7d4bcf`.

## Try the filter without permissions

Open **Test** or choose **Try sample messages** on the first screen. Tapping a sample runs the installed Rust engine with your current rules. Editing the sample clears the result. Tap **Run filter** to run the edited sample. These are the expected results with the initial settings.

| Sample | Text result | Simulated call | What to check |
| --- | --- | --- | --- |
| 702 · Code | Junk | Reject | The explanation retains Notification and Access code. |
| 813 · Hello | Promotion | Silence | The sales rule changes an otherwise ordinary message. |
| 813 · Bank | Transaction | Silence | The payment keeps its content category. |
| Scam | Junk | Ring | The suspicious reward triggers a content rule. |
| Personal | General | Ring | The word “Coffee” does not trigger the fee check. |
| Short code | Notification | Ring | No area rule applies. |

**Test → Scam → Ask about this sample → Ask** runs a real local review if the phone supports it. Look for the model answer and the separate filter result. **Review Junk rule → Preview matches** opens the change count without saving a rule. A model may word answers differently. If its category disagrees with the content verdict, or the phrase cannot be verified, the app offers local or manual rule creation.

## What runs where

| Component | Responsibility |
| --- | --- |
| Rust engine | Classification, learned examples, area policies, call decisions, previews, sample results, review routing, prompts, request and response formats, proposed phrase validation and the headless API. |
| Android framework | Activity, native controls, permissions and roles, SMS and call services, notification listener, private SQLite database, Android Keystore, HTTPS and ML Kit futures. |
| Phone model | Optional local answers and message analysis on an explicit request or, if enabled, when opening a message. The phone chooses the model. |
| Optional provider | Answers a reviewed question or compares the previous answer only after the user taps Send. No provider installs a rule or sends an SMS. |

The behavior reference is [Junkboy's public feature description](https://github.com/ovehbe/junkboy#readme). This iteration used its description only. The Android controls reuse four vector resources from the owner's [RLLM project](https://github.com/sdfowler1977/RLLM/tree/main/res/drawable). The device availability flow follows the approach used by [RLLM](https://github.com/sdfowler1977/RLLM/blob/main/platform/com/local/client/AiCore.java) and [Strata-Sphere](https://github.com/sdfowler1977/Strata-Sphere#readme). Android platform callbacks, widget lifecycle, ML Kit futures and keystore handles stay in the existing Java bindings. Rust owns portable decisions and provider payloads. Migrating the remaining bindings would require equivalent lifecycle, UI, storage, system service and model tests through JNI.

## Verification on 15 December 2026

- Windows ARM64 built and signed the APK. The build checked the locked Maven artifacts, APK signature and alignment. Both bundled Rust libraries export the JNI entry point and have 16 KiB load alignment. ARM64 was exercised on a Samsung SM-F766W running API 37. The x86-64 build was inspected only.
- Fifteen engine tests and one packaging test passed. Formatting and Clippy checks passed for both crates. Tests cover local-first and offline review, second opinions, provider payloads and response parsing, area overrides, rule priority, invalid patterns, history trends, batch ordering and the model's observed answer formats.
- The phone reported an unavailable AndroidX future adapter before the dependency fix. After the fix AICore reported `nano-v4-fast`. The six samples ran on the phone during development. The final signed build classified the synthetic prize message as Junk locally and through AICore. The editor and history preview both showed the literal phrase “Claim your prize”. No rule was saved.

- With a temporary nonworking Anthropic credential, **Second opinion** displayed the selected model, prompt, sample body and real local answer. **Keep on this phone** dismissed the preview. **Local only** removed the provider controls. No remote answer was requested.

## Limits of this test

No real SMS was read or sent, no call was placed, and no default SMS, call-screening or notification-listener role was changed. The sample call results verify the decision logic, not carrier delivery. Neither paid provider was queried. Live provider compatibility depends on account access and model ID. The no-AICore path was tested at the Rust policy level. Backup and restore, notification interception and live telephony were not exercised on the phone in this pass.

This build supports SMS text. It does not retrieve MMS attachments or handle RCS. It retains the existing recoverable hold for new junk when acting as the default SMS app. It does not automatically erase system SMS history. It uses the Rust classifier and learned corrections on receipt, with optional AICore review in the foreground. Full behavioral equivalence with the reference has not been established.
