# Message Filter Test 1.3.0

[Message-Filter-Test.apk](distribution/Message-Filter-Test.apk) updates the 1.2.0 test package in place. Android shows **Message Filter Test**. Its ID is `local.filter.test` and version code is 5. The original `local.filter` application and its data remain separate. SHA-256 is `995d37540869f11bf8e77acf776634878fae516cefed9684ebe836cdbd3aca0f`.

## Check the behavior without permissions

1. In **Rules → Area codes** check that a fresh installation starts empty. Add a code of your choice, select Block, and save. Open **Test a message**, enter a full matching number and “Hello”. Expect Junk with the underlying General verdict. Pause the code and repeat. Expect General. Remove the temporary code.
2. In **Rules → Add keyword** enter “healthcare”, enable **Require sales or opt-out wording**, and choose Junk. Preview and save for future messages.
3. Open **Test**. Select each synthetic example. Check the category and explanation. No sample becomes an inbox message.
4. Remove the temporary keyword. In **Rules → Filter settings** inspect **Opt-out wording** and **Sales wording**. Individual lists can be edited or paused. The switch to route combined sales and opt-out wording to Junk is initially off.

| Sample | Initial result | With the temporary healthcare sales keyword |
| --- | --- | --- |
| Health pitch | Promotion | Junk |
| Clinic | Notification | Notification |
| Tree service | Promotion | Promotion |
| Bank | Transaction | Transaction |
| Personal | General | General |
| Scam | Junk | Junk |

A separate keyword for “tree trimming” can move the tree service example to Junk. Adding a rule does not reclassify history unless you choose that option. Notification protection applies to the new keyword and opt-out checks. It does not override explicit area blocks, exact sender or phrase rules, regular expressions, learned corrections or strong scam matches.

## Verification on 15 December 2026

- The Windows ARM64 build produced a signed APK with both ARM64 and x86-64 Rust libraries. APK signing, ZIP integrity, alignment and packaged library comparisons passed. The APK manifest and DEX contain no Android call-screening service. Prior platform code is retained under `review/` outside the build. The existing desktop-only use of the call simulator does not grant phone access.
- On a Samsung SM-F766W, upgrading 1.2.0 to 1.3.0 removed the original untouched presets from the area list. Adding a temporary code produced Junk with the original General classification. Pausing it returned General, and removing it left the list empty.
- On the same phone a temporary healthcare sales keyword produced Junk for the pitch and Notification for the appointment. The tree offer stayed in Promotion, the payment in Transaction and the personal text in General. These are synthetic messages. The examples do not install rules.
- Twenty-one Rust engine tests and one packager test passed. Coverage includes custom terms, paused lists, false positives around STOP, context-sensitive leads, protected reminders, area controls, batch and history consistency, learned rules, AICore routing and provider formats.
- The earlier 1.2.0 device test confirmed AICore inference using `nano-v4-fast` and a local preview of a second opinion. The 1.3.0 device pass focused on filtering and settings.

## Scope

Rust owns filtering, editable signal defaults, priority, local learning, message tests, review routing, prompt generation and provider formats. Android supplies the native controls, receivers, SQLite, notifications, keystore, network transport and ML Kit interface. The [reference product's public description](https://github.com/ovehbe/junkboy#readme) provided the behavioral reference. Four controls use vector resources from the owner's [RLLM project](https://github.com/sdfowler1977/RLLM/tree/main/res/drawable).

This pass did not test live SMS delivery, real inbox data, backup restoration on a phone, cloud inference or x86-64 execution. Support for MMS retrieval and RCS remains outside this build.
