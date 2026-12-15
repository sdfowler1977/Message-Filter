# Spam Denied

[Install Spam Denied 1.4.0](distribution/Spam-Denied.apk) · [Device checks](TESTING.md)

Spam Denied is an Android SMS inbox with optional chat notification indexing. The filter runs in Rust on the phone. This build targets Android 10 and later on ARM64 and x86-64. It has no call-screening service.

**Try it without permissions.** Choose **Test → Health pitch**. Compare it with **Clinic**, then try **Tree service** and **Bank**. These are synthetic examples, separate from your inbox. Replace the sample sender and message with your own text and tap **Run filter**. No area codes or personal keywords are preselected.

**Try it on this phone.** Open **Test → Test recent SMS**. Choose the number of incoming SMS to check (1–200, initially 50). Enter optional keywords separated by commas, then tap **Run local test**. This reads the system SMS inbox and runs your current rules locally. The test leaves messages and read status untouched. No SMS is imported or sent to a model.

The report counts each message once. It also counts texts with recognized opt-out wording and shows how many of those were classified as notifications, transactions or junk. With keywords entered, compare the additional messages that would go to Junk using any of your keywords alone or requiring sales or opt-out wording too. Existing rules and protections apply. The totals describe the filter’s decisions. You decide which texts are unwanted. The test never saves a rule.

## Managing unwanted messages

- **Rules → Add keyword** matches whole words or phrases, ignoring case and punctuation. Pick a category. For a broad topic, enable **Require sales or opt-out wording**. Preview the change and save for future messages or reclassify the existing inbox. Tap an existing rule to edit it. Its switch pauses or resumes it.
- **Rules → Area codes** controls SMS only. Enter a North American area code. **Allow** keeps normal filtering. **Sales risk** moves unmatched ordinary texts to Promotion. **Block** routes texts to Junk and shows the content verdict. Exact trusted numbers are exceptions. Area rules do not cover chat names, short codes or numbers outside +1.
- **Rules → Filter settings** controls area rules, keywords, learned corrections, automatic checks and alert protection. Open a detection list to edit its terms or pause it. An empty list matches nothing. **Load original terms** loads the initial wording into the editor. Save to apply it.
- **Rules → Other rule** supports exact trusted senders, sender overrides, literal substring phrases and regular expressions. These advanced rules and exact learned corrections take precedence over contextual keyword protection. Use the keyword editor for broad business topics.
- **Settings → Message access** enables incoming SMS and alerts. History import and notification access are optional. Use your existing messaging app for MMS attachments and RCS. The test package `local.filter.test` updates the earlier test build in place and remains separate from the original `local.filter` package.

## Why STOP alone is insufficient

With initial settings a recognized opt-out line alone does not move a message into Promotion or Junk. Sales language with an opt-out goes to Promotion. An optional switch sends that combination to Junk. Recognized banking, code and service texts are protected by default from keyword and opt-out filtering. An explicit area block, a stronger scam signal or a higher-priority personal rule can still apply. Choosing an unrestricted keyword such as “stop” may catch ordinary conversations.

For example, create a **healthcare** keyword, require sales or opt-out wording and choose **Junk**. Test the synthetic pitch and appointment reminder. Add a separate **tree trimming** keyword if desired. Neither term is installed as a personal rule.

On upgrade, the untouched example pairs from the earlier test build are retired. Personal rules stay in the database. Area codes restored from old backups are imported paused for review, since those backups cannot distinguish old presets from saved choices. New encrypted backups include the rule switches and detection lists. CSV and configuration exports are readable private data. API keys stay on the phone.

## Model review

Choose **Settings → Models**. AICore availability and the reported model name depend on the phone. Use **Check device model** to see what is available. Download runs only on request. The **Guide** and Rust filter work without a model.

| Mode | What happens when you tap Ask |
| --- | --- |
| Device first (default) | AICore answers when available. On failure you get offline help and, if configured, a preview for the preferred provider. |
| Second opinion | AICore runs first. The provider preview includes the local answer for comparison. If AICore fails, only the current question and selected text are included with the instructions. |
| Local only | AICore or the offline guide handles the question. Provider preview and sending are disabled. |

Save the exact model ID and your own API key to select the preferred provider. OpenAI supports Responses and Chat Completions. Anthropic uses Messages. Each preview shows the destination, model and exact prompt. Close the preview to stay local. **Send to** is the only provider submission path. Message text can contain sensitive data even when the sender field is omitted.

Incoming SMS and selected chat notifications use the Rust filter and locally learned corrections. Automatic review on opening a message uses only AICore. Model replies are advisory. The app checks the proposed phrase against the message and compares the category with the content decision before area rules. You can review or edit a proposed rule and preview the effect on history. A disagreement leaves the decision to you.

## Build a test APK on Windows

The Rust packager uses Android platform 35, build-tools 35.0.0, NDK r27c, JDK 21, Rust with both Android targets, and curl. Set `JAVA_HOME`, `ANDROID_HOME` and `ANDROID_NDK_HOME` to the installed directories. Set `KEYSTORE` outside the repository to a single-key **test** PKCS12 file, with `KEYPASS` supplied by the environment. Use the same test key for later test updates.

    rustup target add aarch64-linux-android x86_64-linux-android
    cargo test --locked
    cargo test --locked --manifest-path pack/Cargo.toml
    cargo run --locked --manifest-path pack/Cargo.toml

The packager validates the Maven inputs against `modules.sha256`, cross-compiles both native libraries, packages classes and notices, aligns the APK and verifies the signature. Output is `out/test/Spam-Denied.apk`. Keep signing keys and passwords out of source control.

## Build the original package ID on Linux

Use Linux x86-64 with Java 21, Rust 1.90, the Android NDK r27c, Bash, zip, unzip and curl. Supply a single-key PKCS12 keystore with matching key and store passwords. Keep it outside the project. Reuse the same key for updates. A new key cannot update an existing install.

    rustup target add aarch64-linux-android x86_64-linux-android
    export ANDROID_NDK_HOME=/absolute/path/to/android-ndk-r27c
    export KEYSTORE=/absolute/private/path/filter.p12
    read -rs KEYPASS
    export KEYPASS
    bash build.sh

The first build fetches the pinned SDK components and libraries. Output is `out/Spam-Denied.apk`. SDK bindings for the optional on-device prompt feature are packaged in the APK. No browser or scripting runtime is required. The shell files are build tools only.

The Rust command-line program accepts one JSON request per line through `cargo run --locked`. It has no implicit access to the phone. Rules have the form [kind, value, category]. Categories 0–4 are General, Promotion, Notification, Transaction and Junk. Keyword matches whole words. Lead additionally requires sales or opt-out wording.

    {"op":"classify","message":["Marketplace","Healthcare. Reply STOP"],"rules":[["Lead","healthcare",4]]}
    {"op":"batch","rows":[["Store","Flash sale. Reply STOP"],["Bank","Payment received. Reply STOP"]],"filters":{"junkOffers":true}}
    {"op":"filter_lists"}
    {"op":"audit","rows":[["Clinic","Healthcare appointment. Reply STOP"],["Agency","Healthcare. Text STOP"]],"keywords":"healthcare"}

## Area history and recovery

Area history ranks up to 1,500 recent SMS by the number classified as promotions or junk before the area policy. Review the count of other texts and distinct senders before changing a rule. This helps prevent a block from manufacturing its own evidence. Nothing is sent to a provider by this view.

When the app holds the SMS role, the optional local-only setting stores new junk in the private inbox instead of inserting it in the system provider. Open a held message and choose Copy to system SMS inbox to release it. Back up before uninstalling. Automatic system deletion is deliberately replaced with this reversible action. A separate auto-archive option controls visibility inside Spam Denied.

## Local integrations

The headless executable also handles newline-separated JSON-RPC 2.0 requests over standard input and output. The MCP subset supports initialize, ping, tools/list and tools/call with the filter tool. The ACP subset supports protocol 1 initialize, session/new and text session/prompt with a session/update response. A2A message/send accepts a first data part with the same input fields as the CLI, or text for guide questions. These local adapters have no sockets, phone permissions, access to credentials or implicit access to the Android archive. They do not provide an HTTP server or remote administration.
