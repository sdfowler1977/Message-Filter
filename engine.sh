set -eu
ndk="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
for pair in aarch64-linux-android:arm64-v8a x86_64-linux-android:x86_64; do
 target=${pair%:*}
 abi=${pair#*:}
 mkdir -p "out/lib/$abi"
 RUSTFLAGS="-C linker=$ndk/${target}29-clang -C link-arg=-Wl,-z,max-page-size=16384" cargo build --release --lib --target "$target" --offline
 cp "target/$target/release/libfilter.so" "out/lib/$abi/"
done
