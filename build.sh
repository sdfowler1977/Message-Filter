#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export TOOLS=${TOOLS:-"$PWD/tools"}
: "${ANDROID_NDK_HOME:?Set the r27c NDK directory}"
: "${KEYSTORE:?Set the absolute signing keystore path}"
: "${KEYPASS:?Set the keystore password}"
mkdir -p "$TOOLS/dex"
if [[ ! -f "$TOOLS/android-35/android.jar" ]]; then
 curl -fsSL https://dl.google.com/android/repository/platform-35_r02.zip -o "$TOOLS/platform.zip"
 unzip -qo "$TOOLS/platform.zip" -d "$TOOLS"
fi
if [[ ! -f "$TOOLS/android-15/aapt" ]]; then
 curl -fsSL https://dl.google.com/android/repository/build-tools_r35_linux.zip -o "$TOOLS/build.zip"
 unzip -qo "$TOOLS/build.zip" -d "$TOOLS"
fi
if [[ ! -s "$TOOLS/ecj-3.38.0.jar" ]];then curl -fsSL https://repo.maven.apache.org/maven2/org/eclipse/jdt/ecj/3.38.0/ecj-3.38.0.jar -o "$TOOLS/ecj-3.38.0.jar";fi
if [[ ! -s "$TOOLS/r8.jar" ]];then curl -fsSL https://dl.google.com/dl/android/maven2/com/android/tools/r8/9.6.3/r8-9.6.3.jar -o "$TOOLS/r8.jar";fi
if [[ ! -f "$TOOLS/dex/classes.dex" || modules -nt "$TOOLS/dex/classes.dex" ]];then
 bash modules.sh "$TOOLS/libs"
 java -Xmx1600m -cp "$TOOLS/r8.jar" com.android.tools.r8.D8 --min-api 29 --lib "$TOOLS/android-35/android.jar" --output "$TOOLS/dex" "$TOOLS"/libs/*.jar
fi
cargo fetch --locked
bash engine.sh
bash package.sh
