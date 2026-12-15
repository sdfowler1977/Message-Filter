# Spam Denied 1.5.0

[Spam-Denied.apk](distribution/Spam-Denied.apk) updates the 1.4.0 test installation in place. Look for **Spam Denied** in the launcher. The package ID is `local.filter.test` and the version code is 7. The original `local.filter` installation and its data remain separate. SHA-256 is `70580252e06fea16893e0bca28e602515c4929ec22b1d0b0d69b19c5e9012d16`.

## Compare rules with the full decision

Open **Test**. Tap **No keyword**. The built-in rules alone should return General before personalization. Tap **Check with local AI** to compare the delivery estimate and the decision after AICore review. Repeat with **Follow-up**, **Interview** and **Recruiting**. AICore answers can vary by model and availability. A follow-up should stay visible even if you have no previous conversation.

**Check latest MMS** and **Check latest SMS** use the newest inbox entry of the selected type. The preview checks for earlier replies and uses only on-device processing. It leaves message contents, read state and conversation history unchanged. The MMS check does not fetch media or older messages if the newest one lacks readable inline text.

To check live monitoring, enable **Settings → Smart filtering → Monitor new MMS text** on a test phone. The current inbox ID sets the starting point. After a new incoming MMS with text downloads, check for a single local entry and verify that reopening the app does not duplicate it. Stop monitoring and verify further incoming MMS are excluded. Test with the normal messaging app as default.

## Preview recent incoming SMS

1. Choose **Test → Test recent SMS**. This option is also available in **Settings → Data & history**. It only needs read access. **Import SMS inbox** is a separate action that copies messages into app history.
2. Choose how many messages to evaluate and tap **Run local test**. The five category counts should add up to the total. If there are fewer incoming SMS than requested, the total reflects the messages available.
3. Enter optional terms separated by commas and repeat. Check the number already in Junk and how many more would move under each rule. Repeated matches in the same text count once. The sales or opt-out condition can reduce or equal the additional count from a plain keyword.
4. Close the dialog. The preview does not save keywords, import messages, change their read status or invoke AI. A new test starts with an empty keyword field.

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
- The signed 1.4.0 APK updated 1.3.0 in place on the same device. The installed APK’s SHA-256 matched the distribution file. Read and receive permissions remained enabled. The recent SMS test returned aggregate counts for a limited sample of incoming SMS and compared temporary keyword rules. Private message data and counts are excluded from this repository.
- Thirty Rust engine tests and one packager test passed. Coverage includes preview parity, aggregate-only output, custom terms, paused lists, false positives around STOP, context-sensitive leads, protected reminders, area controls, batch and history consistency, learned rules, AICore routing and provider formats.
- The earlier 1.2.0 device test confirmed AICore inference using `nano-v4-fast` and a local preview of a second opinion. The 1.3.0 device pass focused on filtering and settings.

- The 1.5.0 test build ran local AICore inference on the SM-F766W. Read-only checks included a downloaded MMS and synthetic examples of a pitch, interview and application follow-up. The tests demonstrate routing on those examples. They do not establish a general accuracy rate.
- Additional Rust tests exercise semantic review without explicit keyword matches, fixed label parsing, user overrides, previous replies, alert protection and history reclassification with stored context.

## Scope

Rust owns filtering, editable signal defaults, priority, local learning, message tests, review routing, prompt generation and provider formats. Android supplies the native controls, receivers, SQLite, notifications, keystore, network transport and ML Kit interface. The [reference product's public description](https://github.com/ovehbe/junkboy#readme) provided the behavioral reference. Four controls use vector resources from the owner's [RLLM project](https://github.com/sdfowler1977/RLLM/tree/main/res/drawable).

This pass did not test live SMS or MMS arrival, background job scheduling across a reboot, backup restoration on a phone, cloud inference or x86-64 execution. The app reads downloaded MMS text only. It does not download MMS from a carrier, process media attachments or retrieve RCS.
