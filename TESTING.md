# Spam Denied 0.01.016 verification

[Spam-Denied-0.01.016.apk](distribution/Spam-Denied-0.01.016.apk) uses package local.filter, version 0.01.016, version code 26, signed with the same release certificate as earlier 0.01.x releases (SHA-256 b7ee4c88c7cbc552a0cf7337d6e82f80191438a11c6782af6342ec81710a8f68), so it installs directly over them. APK SHA-256 ac92a3c0f1308dd2431e4df7d84f50a2e94b3f59ad9ab6eabd92b04820db587c. It is the only package in `distribution/`. [Install and migration](README.md).

## 0.01.014 to 0.01.016

0.01.015 added per-number AI exclusions: a global AI replies switch, a Reply to unknown numbers switch, the AI replies by contact list, the Excluded numbers list, and a per-conversation AI replies toggle. 0.01.016 fixes the upgrade migration so that upgrading never turns on AI replies that were off before.

- **Automated tests:** 176 Rust lib tests pass (`cargo test --locked`), including upgrade tests: an upgrade with 0 AI-on threads leaves 0 numbers receiving AI; an upgrade with some Auto-reply threads leaves exactly those receiving AI; and 0.01.015 to 0.01.016 repairs a phone that already ran the 0.01.015 migration.
- **Release APK:** signed with the release key; signature verified (v3) and certificate SHA-256 matches b7ee4c88c7cbc552a0cf7337d6e82f80191438a11c6782af6342ec81710a8f68. versionCode 26, versionName 0.01.016.
- **Device R5CY93KHVMV:** 0.01.016 was installed as an update (`adb install -r`) over 0.01.015. The app was left stopped afterwards and was not opened, so the migration result and the new screens were not checked on that device.
- **Pending:** the live test on Bob's phone (R5CY70DXDZZ), including confirming that 7024085188 and (727) 308-8360 are excluded, and screenshots of the AI settings, excluded list and per-contact toggle.

## Earlier verification (historical)

## 0.01.004 emulator verification

Android 15 (API 35) x86-64 emulator with synthetic contacts and SMS. Rust: 142 lib tests pass (`cargo test --locked`) plus 2 packaging tests (`cd pack && cargo test`), including real-SQLite behavior tests in `src/engine/store_tests.rs` and `src/ui/threads_tests.rs`. Zero-stub audit confirmed zero TODO/FIXME/unimplemented stubs across `src/` and `android/`.

- **Upgrade in place (`0.01.003` → `0.01.004`):** Installed signed `0.01.004` directly over signed `0.01.003` (`adb install -r`). Existing conversations, messages, rules and automations survived SQLite v8 additive migration.
- **Smart bubble entity detection & tap actions:** Street addresses, dates/times, URLs, emails and phone numbers are detected in pure Rust (`src/entities.rs`) and rendered as clickable spans plus one-tap `Open in Maps` (`geo:0,0?q=...`) and `Add to Calendar` (`Intent.ACTION_INSERT` on `CalendarContract.Events.CONTENT_URI`) chips inside bubbles without breaking tap-to-select.
- **Full MMS, any-file attachments, pure-Rust PDF/DOCX extraction & AI reading attachments:** Pure-Rust RFC 1951 Inflate/zlib + ZIP/DOCX + PDF text extractor (`src/docs.rs`) extracts text from PDF, DOCX, TXT, MD and CSV attachments into SQLite `attachments` and includes extracted attachment text and voice transcripts in AI conversation context (`delivery.rs`). Outgoing MMS writes to Android's `content://mms` when default SMS app. C5 Knowledge Base imports PDF and DOCX directly. Inline voice-note recording, playback and transcript rendering live inside conversation bubbles.
- **Calendar integration (C12):** `READ_CALENDAR` / `WRITE_CALENDAR` runtime permission flow with `CalendarBridge` (`CalendarContract`) for availability listing and event creation, with graceful fallback to the Calendar app when denied.
- **Everyday Google / Samsung / Apple Messages parity:** Pin to top (`📌` + pinned sort order), Archive tab & auto-unarchive on new text, Mute notifications per thread (`🔇`), Mark read/unread, Delete thread (with confirmation), configurable Swipe left/right actions, Group rename & member list, Star/bookmark messages (`★` + Starred filter), Forward message, Delete single message (with confirmation), View details (delivery status, SIM, attachments), SMS delivery reports toggle, Scheduled send (durable via `DispatchJob` timer, visible & cancelable in thread), persistent per-thread Drafts (`Draft: ...` preview surviving restart), `+` attach menu (File/Doc, Voice note, Contact, Location pin, Schedule send, Calendar), and Search filter chips (`All`, `Unread`, `Starred`, `Attachments`, `Links`, `Known`, `Unknown`) preserving scoped search.
- **Device-only items not provable on the emulator:** real carrier MMSC delivery and carrier delivery-report PDUs; real third-party chat-app `RemoteInput` replies; physical microphone voice recording quality; user-granted `SCHEDULE_EXACT_ALARM`; multi-SIM subscription selection; screened-call transcription.

## 0.01.003 emulator verification

Android 15 (API 35) x86-64 emulator with synthetic contacts and SMS. Rust: 133 lib tests pass (`cargo test --locked`) plus 2 packaging tests (`cd pack && cargo test`), including real-SQLite behavior tests in `src/engine/store_tests.rs` and `src/ui/threads_tests.rs`. Tested both as the default SMS app and with Google Messages holding `ROLE_SMS`.

- **Upgrade in place:** Installed signed `0.01.003` directly over signed `0.01.002` (`adb install -r`). Existing messages, rules and settings survived SQLite v7 additive migration.
- **Automations engine & UI:** Gallery templates, layered step editor, switch/header persistence, Try preview, Simulator, Journal and Replay ("would act differently today"), Local Stats, Knowledge files, Reply library, Owner commands, optional Guardrails (off by default), Backup/Export without credentials, and Setup Assistant flow authoring with preview/diff/Undo.
- **Live keyword auto-reply (default and non-default SMS):** Incoming SMS matched keyword rules and sent the rendered template reply both when Spam Denied held `ROLE_SMS` and when Google Messages held `ROLE_SMS`. Cooldown holds were journaled with truthful reasons; conversations with per-thread AI auto-reply enabled were skipped by default.
- **Scheduled follow-ups & cancel-on-reply:** Dry-run follow-ups journaled the segment count and scheduled the timer without sending; live follow-ups sent the initial reply, scheduled the `WaitReply` timer via `DispatchJob`, fired the follow-up nudge when the timeout elapsed, and canceled the pending follow-up immediately when the contact replied first.
- **Per-thread automations, opt-outs & chat error reporting:** Per-thread Automations screen showed scheduled follow-ups with Cancel, conversation summary, intent tag (`#pricing`) and mood, plus Take over and Forget. Incoming `STOP` recorded an opt-out in the Opt-outs ledger. Chat notifications without a live `RemoteInput` action reported the real failure reason (`chat notification expired`) in the journal.
- **Slider & Live Config diagnostics:** Native `SeekBar` slider for AI reply limit persisted across restarts; Live Config reported field count, default SMS role, exact alarm status, Automations count and Export.
- **Threads, chat apps, MMS out, 7726, blocked numbers, notification replacement & voice messages:** Conversations follow Android's `thread_id`; MessagingStyle chat notifications join contact SMS threads; group and picture MMS build `M-Send.req` in Rust; 7726 reporting moves spam to Junk, blocks the sender and replies once when 7726 asks for the number; blocked numbers sync with Android when default; opt-in notification replacement suppresses duplicate alerts when not default; on-device speech recognition transcribes audio MMS parts.
- **Device-only items not provable on the emulator:** real carrier MMSC delivery and carrier 7726 replies; real third-party chat-app `RemoteInput` replies (synthetic shell notifications lack a reply action); user-granted `SCHEDULE_EXACT_ALARM`; multi-SIM subscription selection; contact-name rendering for non-AI contacts; screened-call transcription (Android withholds call audio from call-screening apps).

## 0.01.002 emulator verification

Android 15 (API 35) x86-64 emulator with synthetic contacts and SMS. Only `local.filter` was installed. The tests were run both with Spam Denied as the default SMS app and with the role removed (`cmd role remove-role-holder`). Rust: 86 tests pass, including real-SQLite behavior tests in `src/ui/threads_tests.rs`.

- **Reading:** One row per contact, labeled with the contact name and showing the latest preview and time, newest first. A thread opens as chat bubbles at the newest message. Scrolling up loads older messages continuously (73 messages, more than one batch of 60). The list keeps its scroll position after a thread is closed, and a thread always reopens at its newest message. Search finds names, numbers and text, one row per contact.
- **Default detection:** `RoleManager.isRoleHeld(ROLE_SMS)` is the single source of truth. Before the fix, the emulator reported the role holder as local.filter while `sms_default_application` was null, so the app said it was not the default. Every check now goes through `Delivery.primary` (a guard test enforces this). Texts that were left out of the system inbox while detection was wrong are published on the next sync.
- **Sending:** Works from the thread composer and from New message (contact search by name, or a typed number), both as default and not default. The bubble shows Sending…, Sent, or Not sent (proven with airplane mode). As default, the system provider records type 2.
- **AI:** Queen on Strata, through the existing endpoint at 10.0.2.2:8095 with no Strata change. Auto-reply stays on after a restart and after a manual send, and replies end to end both with and without the default role. The status line shows Generating reply…, Reply sent, Skipped: reason, Paused: reason, and Failed: reason.
- **Area codes:** A 702 Block rule sends a stranger's text to Junk while a 702 contact reaches the Inbox. Through call screening, a 702 stranger's call is blocked (call log type 6) and a 702 contact's call rings.
- **Notifications:** The Junk alert switch works (it posts on channel sms4). In forced deep Doze with the screen off, an incoming SMS was stored and its high-importance notification posted with category msg and lock-screen visibility PRIVATE.
- **Screenshots:** FLAG_SECURE is off by default. **Settings → Privacy** turns it on.
- **Not provable on the emulator:** real carrier delivery, the Z Flip7 cover screen, and Samsung battery management.

## Build checks

- 66 Rust tests passed, plus two Rust packager tests. The packager reads the distribution APK and checks both native libraries for expected exports and UI strings.
- APK signature verified with v3. ZIP integrity and 16 KB alignment passed.
- Certificate SHA-256 is `96d1d9a891ed12d9bf2e95ecf30b90b532785b93c5b66ac063dcc8d4421267b8`.
- APK SHA-256 is `6b447d27502e6d4bc83aee5d369d510f7e418a18f7618364b27e3982bf03f9be`.

## Android runtime checks during development

Android 10 x86-64 emulator with synthetic contacts, calls and SMS. These observations span successive 2.0 builds. No live telephone number or user conversation was used.

| Test | Observation |
| --- | --- |
| Default roles | Android assigned both SMS and call screening to local.filter. The regular Android dialer stayed active. |
| Incoming SMS | “See you tomorrow” reached the system provider. “Claim your prize now” stayed outside the system inbox. |
| Local test | Step two counted one incoming message when one was available. |
| Direct send | Entered text and confirmed from the native compose UI. Android reported type 2 (sent) in its SMS provider. |
| Import | After clearing the test app’s private data, the inbox rebuilt from received and sent system records. |
| Addresses | A 10-digit destination and its +1 reply appeared in the same thread. |
| Contacts | Selected a synthetic contact from Android Contacts. The correct number populated the compose field. |
| Call screening | Telecom bound local.filter.Screen. An unmatched call rang under normal settings. Under strict screening, Telecom attributed a rejected unknown 702 call to Spam Denied. |
| Strict SMS | A normal-sounding 702 text appeared in private Junk and stayed out of the provider. A previously contacted number reached the inbox. |
| Subscriptions | The Rust CLI processed downloaded FTC, Castle and FCC samples and returned 296,559, 1,000 and 22,273 distinct keys respectively. These are snapshot counts. Automated daily updates and device networking were not observed over a full day. |
| Headless adapters | Both MCP tools/call and A2A message/send returned draft prompts using caller-supplied synthetic transcripts. |

## Live model checks

A separate loopback test server ran real Qwen2.5 Instruct models at 0.5B and 1.5B with synthetic conversations. No model or test endpoint is embedded in the app. The emulator used the model server connection under Background & models.

- Suggestions returned three model-generated answers. Selecting one populated the editable SMS field. A system provider query showed no extra outgoing message.
- An initial automatic attempt produced no observed send. A later 0.5B run produced a sent provider row, but the model repeated the incoming coffee question. The release checks recent text before automated dispatch and skips exact repeats even if case and punctuation differ. Models can still paraphrase a message, give a poor answer or invent a detail. Try Draft only first.
- Switching that thread to Draft only with 1.5B produced an Android notification tagged draft and a Review draft button. The system provider contained the incoming question without an outgoing response.
- On the final APK the 1.5B model received “What do you like to do for fun” and Android recorded “What kind of fun activities do you enjoy?” as sent about 20 seconds after receipt. That demonstrates the send path and the risk of a model paraphrasing a question instead of answering. An unrelated strict-area SMS stayed out of the provider and Telecom attributed the rejected call to Spam Denied.
- On the same build, sending manually from the composer produced a type 2 provider row. Reopening the agent in that conversation showed Off.
- Rust tests cover changed generation, manual cancellation, alert and short-code exclusions, backoff timing, three-response cap, privacy filtering and stale responses. The randomized delay starts after inference. A busy phone can take longer than 15 seconds overall.

## Remaining external checks

Real carrier delivery, carrier-specific MMS downloads, real caller-ID verification, physical ARM64 behavior, dual-SIM routing, paid number lookups, live OpenAI and Anthropic accounts, device AICore, reboot timing and a full day of list refresh remain unverified. Rust MMS tests cover multipart text and image offsets and malformed/truncated payloads. The release supports viewing and manual download. It does not send MMS or read Google RCS.

## Historical checks for earlier packages

# Spam Denied 1.7.0

The 1.7.0 test APK (Spam-Denied.apk, removed from distribution in 0.01.002 so only one package ships; still in git history) updated the 1.6.0 test installation in place. Look for **Spam Denied** in the launcher. The package ID is `local.filter.test` and the version code is 9. The original `local.filter` installation and its data remain separate. SHA-256 is `245a6886da6f4e63df05780a150244b192e6f0b6637e1f9e5356f62ba2d6587f`.

## Rust migration verification for 1.7.0

- 49 Rust tests and two packager tests passed. The native controller tests exercise screen events, query binding, empty area defaults, sales keywords, synthetic examples, history rollback, SMS confirmation and changed model destinations.
- SQLite checks used isolated databases. They verified fresh setup, old preset handling, repeat upgrades, preservation of messages and review labels, grouped conversations and search.
- Eight host JVM checks exercised the native JNI entry points with synthetic platform replies. The checks included Unicode text. No real inbox or model connection was used.
- The APK signature matches the 1.6.0 test certificate. Both Rust libraries match the cross-compiled binaries. ZIP checks, alignment, the manifest, native exports and the distribution test for Rust screen ownership passed.
- The 1.7.0 APK has not yet been run on a phone. Earlier device results below apply to the versions identified.

## Check background AI and the configured server

1. Open **Settings → Background & models**. Check the current mode, pending count and battery exemption. **Test AICore in background** minimizes the app. Wait for Android to run the job before reopening it. The status should show the phase at the start and end and an answer or error code.
2. In **Model server**, save a compatible endpoint, its exact model ID or alias, and a key if required. Use **Test both here** to compare independent answers while the app is open. The test uses a synthetic recruiting pitch and never adds an inbox entry.
3. Turn on **Use application reply** and repeat. A plausible application follow-up should remain visible. Try **Test fallback in background** and **Test both in background**. The tests can contact the preferred model using the selected sample without enabling automatic server review.
4. For future eligible messages choose **Fallback** to use the second model after a device failure or uncertain answer. Choose **Parallel** to request both. An unresolved failure appears in the status and can trigger an alert. **Phone only** disables automatic server requests. Previously queued messages cannot acquire a new destination.
5. To verify an alias across model changes, run one built-in test, change the model behind the same alias on the server, then repeat without editing the phone settings. Check the server's model selection separately. Do this only when interrupting other clients is acceptable.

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
- All 36 Rust engine tests and the packager test passed for 1.6.0. Coverage includes preview parity, aggregate-only output, custom terms, paused lists, false positives around STOP, context-sensitive leads, protected reminders, area controls, batch and history consistency, learned rules, AICore routing and provider formats.
- The earlier 1.2.0 device test confirmed AICore inference using `nano-v4-fast` and a local preview of a second opinion. The 1.3.0 device pass focused on filtering and settings.

- The 1.5.0 test build ran local AICore inference on the SM-F766W. Read-only checks included a downloaded MMS and synthetic examples of a pitch, interview and application follow-up. The tests demonstrate routing on those examples. They do not establish a general accuracy rate.
- Additional Rust tests exercise semantic review without explicit keyword matches, fixed label parsing, user overrides, previous replies, alert protection and history reclassification with stored context.

### Background tests on 1.6.0

The signed package updated in place on the same device with the battery exemption enabled. The saved connection and fallback preference survived a package replacement. APK hashes matched. A standard background test took about a minute to start in one run. Android accepted expedited execution on the final build. Only the synthetic tests include the ten-second minimum delay.

| Built-in input | AICore while minimized | Configured server on fallback | Result |
| --- | --- | --- | --- |
| Recruiting ad without an explicit job keyword | Background use blocked (30) | PITCH | Junk |
| Response to a submitted résumé | Background use blocked (30) | REPLY | Notification |

With the app open, the two models ran together and both returned PITCH for the ad and REPLY for the follow-up. The final background fallback checks took about 2.1 and 2.9 seconds respectively after the test delay. Timing depends on the phone and model server. No private message was used for these connection tests. Rust tests cover masking, route authorization, disagreement, retry timing and two different simulated backends behind an unchanged alias. Live testing left the server's active model unchanged.

## Scope

Rust owns screen definitions, event handling, migrations, backup formats, filtering, editable signal defaults, priority, local learning, message tests, review routing, prompt generation and provider formats. Android supplies the native controls, receivers, SQLite, notifications, keystore, network transport and ML Kit interface. The [reference product's public description](https://github.com/ovehbe/junkboy#readme) provided the behavioral reference. Four controls use vector resources from the owner's [RLLM project](https://github.com/sdfowler1977/RLLM/tree/main/res/drawable).

This pass did not test live SMS or MMS arrival, background job scheduling across a reboot, backup restoration on a phone, cloud inference or x86-64 execution. The app reads downloaded MMS text only. It does not download MMS from a carrier, process media attachments or retrieve RCS.
