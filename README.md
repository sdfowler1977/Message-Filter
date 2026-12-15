# Message Filter

[Install Message Filter Test 1.2.0](distribution/Message-Filter-Test.apk) · [Device checks](TESTING.md) · [Original 1.1.1 installer](distribution/Message-Filter.apk)

**Try it without permissions.** Choose **Test → Scam → Ask about this sample → Ask**. The test package `local.filter.test` has its own signing key and data. It can run beside `local.filter`. Keeping both installed does not copy settings, keys or messages between them.

A local SMS inbox and incoming call screener for Android 10 and later, ARM64 and x86-64. The Rust engine is shared by the phone and the line-oriented command-line program. Android framework bindings implement the activity, telephony services, notification listener, private SQLite storage, keystore and optional device model.

## First use

1. In Settings → Message access enable incoming SMS and alerts. History import is separate. Test accepts a number alone or a number and message.
2. Open Rules → Area codes. The initial 702 rule sends texts to Junk and rejects calls. The 813 rule sends otherwise unclassified texts to Promotion and silences calls. Both can be edited or removed. Enable screening to handle incoming calls that Android forwards. Contacts generally bypass the screening service. The app does not request your address book.
3. Allow keeps the regular content decision. Block records that decision and moves the text to Junk. Exact trusted numbers are exceptions. A displayed area code is not proof of origin. A failed carrier verification can silence otherwise ringing calls. Short codes, international numbers outside +1 and non-phone chat names do not match area rules.
4. Open a message to correct a category, inspect a proposed rule, trust a number or request model review. Preview shows category changes before reclassification. Reclassifying history also applies the other current rules. Archive is reversible and separate from the system SMS database.
5. Settings → Models checks the system model or downloads it when offered. Optional device review runs when you open a message. Supply your own provider key and exact model ID to request a second opinion. Review the text shown before sending. No cloud calls happen on receipt. Guide works offline. Provider answers cannot send messages or install rules.
6. For chats turn on Hub, enable notification access and choose apps. Only message notifications with visible text can be indexed. Dismissal cannot guarantee silence. Switch the SMS role only for text-only use. MMS retrieval, attachments and RCS are unsupported. Use your usual SMS app for multimedia.
7. CSV and configuration files contain readable private data. Backups use password-derived AES-GCM with authenticated blocks. Restore merges messages and rules and applies included preferences. Credentials, chat source permissions, call metadata and ideas stay local.

## Model review

Choose **Settings → Models**. AICore availability and the reported model name depend on the phone. Use **Check device model** to see what is available. Download runs only on request. The **Guide** and Rust filter work without a model.

| Mode | What happens when you tap Ask |
| --- | --- |
| Device first (default) | AICore answers when available. On failure you get offline help and, if configured, a preview for the preferred provider. |
| Second opinion | AICore runs first. The provider preview includes the local answer for comparison. If AICore fails, only the current question and selected text are included with the instructions. |
| Local only | AICore or the offline guide handles the question. Provider preview and sending are disabled. |

Save the exact model ID and your own API key to select the preferred provider. OpenAI supports Responses and Chat Completions. Anthropic uses Messages. Each preview shows the destination, model and exact prompt. Close the preview to stay local. **Send to** is the only provider submission path. Message text can contain sensitive data even when the sender field is omitted.

Incoming SMS and selected chat notifications use the Rust filter and locally learned corrections. Call screening never waits for a model. Automatic review on opening a message uses only AICore. Model replies are advisory. The app checks the proposed phrase against the message and compares the category with the content decision before area rules. You can review or edit a proposed rule and preview the effect on history. A disagreement leaves the decision to you.

## Build a test APK on Windows

The Rust packager uses Android platform 35, build-tools 35.0.0, NDK r27c, JDK 21, Rust with both Android targets, and curl. Set `JAVA_HOME`, `ANDROID_HOME` and `ANDROID_NDK_HOME` to the installed directories. Set `KEYSTORE` outside the repository to a single-key **test** PKCS12 file, with `KEYPASS` supplied by the environment. Use the same test key for later test updates.

    rustup target add aarch64-linux-android x86_64-linux-android
    cargo test --locked
    cargo test --locked --manifest-path pack/Cargo.toml
    cargo run --locked --manifest-path pack/Cargo.toml

The packager validates the Maven inputs against `modules.sha256`, cross-compiles both native libraries, packages classes and notices, aligns the APK and verifies the signature. Output is `out/test/Message-Filter-Test.apk`. Keep signing keys and passwords out of source control.

## Build the original package ID on Linux

Use Linux x86-64 with Java 21, Rust 1.90, the Android NDK r27c, Bash, zip, unzip and curl. Supply a single-key PKCS12 keystore with matching key and store passwords. Keep it outside the project. Reuse the same key for updates. A new key cannot update an existing install.

    rustup target add aarch64-linux-android x86_64-linux-android
    export ANDROID_NDK_HOME=/absolute/path/to/android-ndk-r27c
    export KEYSTORE=/absolute/private/path/filter.p12
    read -rs KEYPASS
    export KEYPASS
    bash build.sh

The first build fetches the pinned SDK components and libraries. Output is out/Filter.apk. SDK bindings for the optional on-device prompt feature are packaged in the APK. No browser or scripting runtime is required. The shell files are build tools only.

For the headless engine, run cargo run --locked and submit one JSON object per line. Rules have the form [kind, value, category]. Categories 0–4 are General, Promotion, Notification, Transaction and Junk. Area uses 0, 1 and 4. Calls uses 0, 1 and 2 for ring, silence and reject. The headless program has no device database, so pass rules explicitly.

    {"op":"classify","message":["+17025550123","Your code is 391024"],"rules":[["Area","702",4]]}
    {"op":"call","number":"8135550102","rules":[["Calls","813",1]]}
    {"op":"batch","rows":[["Store","Flash sale"],["Bank","Payment received"]]}

## Area history and recovery

Area history ranks up to 1,500 recent SMS by the number classified as promotions or junk before the area policy. Review the count of other texts and distinct senders before changing a rule. This helps prevent a block from manufacturing its own evidence. Nothing is sent to a provider by this view.

When the app holds the SMS role, the optional local-only setting stores new junk in the private inbox instead of inserting it in the system provider. Open a held message and choose Copy to system SMS inbox to release it. Back up before uninstalling. Automatic system deletion is deliberately replaced with this reversible action. A separate auto-archive option controls visibility inside Message Filter.

## Local integrations

The headless executable also handles newline-separated JSON-RPC 2.0 requests over standard input and output. The MCP subset supports initialize, ping, tools/list and tools/call with the filter tool. The ACP subset supports protocol 1 initialize, session/new and text session/prompt with a session/update response. A2A message/send accepts a first data part with the same input fields as the CLI, or text for guide questions. These local adapters have no sockets, phone permissions, access to credentials or implicit access to the Android archive. They do not provide an HTTP server or remote administration.
