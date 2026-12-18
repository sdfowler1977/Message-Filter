//! Native Windows/Linux packaging for an isolated, installable test build.
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const OUT: &str = "out/test";
const APP: &str = "local.filter.test";
const CACHE: &str = "tools/test";

fn run(cmd: &mut Command) -> Result<()> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(format!(
            "{} exited with {status}",
            cmd.get_program().to_string_lossy()
        )
        .into());
    }
    Ok(())
}

fn manifest() -> Result<Vec<(&'static str, &'static str)>> {
    let mut pinned = BTreeMap::new();
    for line in include_str!("../../modules.sha256").lines() {
        let (digest, rel) = line.split_once(' ').ok_or("Malformed module digest")?;
        let (key, ext) = rel.rsplit_once('.').ok_or("Missing module extension")?;
        if !matches!(ext, "jar" | "aar") || pinned.insert(key, (digest, rel)).is_some() {
            return Err(format!("Ambiguous module {rel}").into());
        }
    }
    let mut inputs = Vec::new();
    for spec in ["com.android.tools:r8:9.6.3", "org.eclipse.jdt:ecj:3.38.0"]
        .into_iter()
        .chain(include_str!("../../modules").split_whitespace())
    {
        let parts = spec.split(':').collect::<Vec<_>>();
        let [group, name, version] = parts.as_slice() else {
            return Err(format!("Invalid module {spec}").into());
        };
        let key = format!(
            "{}/{name}/{version}/{name}-{version}",
            group.replace('.', "/")
        );
        inputs.push(
            pinned
                .remove(key.as_str())
                .ok_or_else(|| format!("Missing checksum for {spec}"))?,
        );
    }
    if !pinned.is_empty() {
        return Err("Unused entries in modules.sha256".into());
    }
    Ok(inputs)
}

fn download() -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for (digest, rel) in manifest()? {
        let path = Path::new(CACHE).join(rel);
        let google = [
            "com/android/",
            "com/google/android/",
            "com/google/firebase/",
            "com/google/mlkit/",
            "androidx/",
        ]
        .iter()
        .any(|p| rel.starts_with(p));
        let base = if google {
            "https://dl.google.com/dl/android/maven2"
        } else {
            "https://repo.maven.apache.org/maven2"
        };
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap())?;
            let tmp = path.with_extension("partial");
            run(Command::new("curl")
                .args(["-fsSL", "--retry", "2", &format!("{base}/{rel}"), "-o"])
                .arg(&tmp))?;
            fs::rename(tmp, &path)?;
        }
        if format!("{:x}", Sha256::digest(fs::read(&path)?)) != digest {
            return Err(format!("Checksum failed: {}", path.display()).into());
        }
        files.push(path);
    }
    Ok(files)
}

fn entry<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    zip.by_name(name)?.read_to_end(&mut data)?;
    Ok(data)
}

#[derive(Default)]
struct Dependencies {
    jars: Vec<PathBuf>,
    resources: BTreeMap<String, Vec<u8>>,
}

fn extract(inputs: &[PathBuf]) -> Result<Dependencies> {
    let mut libs = Dependencies::default();
    let mut services = BTreeMap::<String, BTreeSet<String>>::new();
    for file in inputs {
        let mut path = file.clone();
        if path.extension().unwrap() == "aar" {
            let mut aar = ZipArchive::new(File::open(file)?)?;
            let name = file.file_stem().unwrap().to_string_lossy();
            path = Path::new(OUT).join(format!("{name}.jar"));
            fs::write(&path, entry(&mut aar, "classes.jar")?)?;
            if aar.index_for_name("third_party_licenses.txt").is_some() {
                libs.resources.insert(
                    format!("assets/notices/{name}.txt"),
                    entry(&mut aar, "third_party_licenses.txt")?,
                );
            }
        }
        let mut jar = ZipArchive::new(File::open(&path)?)?;
        for i in 0..jar.len() {
            let mut item = jar.by_index(i)?;
            let key = item.name().to_string();
            if item.is_dir() {
                continue;
            }
            if key.starts_with("META-INF/services/") {
                let mut text = String::new();
                item.read_to_string(&mut text)?;
                services
                    .entry(key)
                    .or_default()
                    .extend(text.lines().map(str::to_owned));
            } else if !key.contains('/') && key.ends_with(".properties") {
                item.read_to_end(libs.resources.entry(key).or_default())?;
            } else if key.starts_with("META-INF/")
                && ["NOTICE", "LICENSE"].iter().any(|n| key.contains(n))
            {
                let filename = format!(
                    "assets/notices/{}/{}",
                    path.file_stem().unwrap().to_string_lossy(),
                    key
                );
                item.read_to_end(libs.resources.entry(filename).or_default())?;
            }
        }
        libs.jars.push(path);
    }
    for (name, lines) in services {
        let contents: String = lines.into_iter().map(|s| s + "\n").collect();
        libs.resources.insert(name, contents.into_bytes());
    }
    Ok(libs)
}

fn native() -> Result<Vec<(String, PathBuf)>> {
    let ndk = PathBuf::from(env::var_os("ANDROID_NDK_HOME").ok_or("Set ANDROID_NDK_HOME")?);
    let host = if cfg!(windows) {
        "windows-x86_64"
    } else {
        "linux-x86_64"
    };
    let clang = ndk.join(format!(
        "toolchains/llvm/prebuilt/{host}/bin/clang{}",
        env::consts::EXE_SUFFIX
    ));
    if !clang.is_file() {
        return Err(format!("Missing {}", clang.display()).into());
    }
    let mut files = Vec::new();
    for (target, abi) in [
        ("aarch64-linux-android", "arm64-v8a"),
        ("x86_64-linux-android", "x86_64"),
    ] {
        let flags = format!("-C\x1flinker={}\x1f-C\x1flink-arg=--target={target}29\x1f-C\x1flink-arg=-Wl,-z,max-page-size=16384", clang.display());
        run(Command::new("cargo")
            .args([
                "build",
                "--locked",
                "--release",
                "--lib",
                "--target",
                target,
            ])
            .env("CARGO_ENCODED_RUSTFLAGS", flags)
            .env("CARGO_TARGET_DIR", env::current_dir()?.join("target")))?;
        files.push((
            format!("lib/{abi}/libfilter.so"),
            PathBuf::from(format!("target/{target}/release/libfilter.so")),
        ));
    }
    Ok(files)
}

fn files(dir: &Path, ext: &str) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for file in dir.read_dir()? {
        let path = file?.path();
        if path.is_dir() {
            found.extend(files(&path, ext)?);
        } else if path.extension().is_some_and(|x| x == ext) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

#[test]
fn both_build_paths_include_aicore_future_adapter() {
    let inputs = manifest().unwrap();
    assert!(inputs
        .iter()
        .any(|(_, path)| path.starts_with("androidx/concurrent/concurrent-futures/")));
    assert!(inputs
        .iter()
        .all(|(hash, _)| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())));
}

#[test]
fn published_screens_are_in_both_rust_libraries() {
    let apk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../distribution/Spam-Denied-0.01.011.apk");
    let mut archive = ZipArchive::new(File::open(apk).unwrap()).unwrap();
    let contains = |data: &[u8], key: &str| data.windows(key.len()).any(|w| w == key.as_bytes());
    let labels = [
        "Preview matches",
        "Use application reply",
        "Test both in background",
        "Test recent SMS",
        "Ask about filtering",
        "Conversation agent",
        "Number prefixes",
        "Hold junk outside system inbox",
    ];
    for abi in ["arm64-v8a", "x86_64"] {
        let name = format!("lib/{abi}/libfilter.so");
        let binary = entry(&mut archive, &name).unwrap();
        assert!(binary.starts_with(b"\x7fELF"));
        for symbol in [
            "Java_local_filter_Panel_dispatch",
            "Java_local_filter_Core_call",
        ] {
            assert!(contains(&binary, symbol), "{abi} lacks {symbol}");
        }
        for label in labels {
            assert!(contains(&binary, label), "{abi} is missing a Rust screen");
        }
    }
    let names = archive
        .file_names()
        .filter(|name| name.ends_with(".dex"))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert!(!names.is_empty());
    for name in names {
        let dex = entry(&mut archive, &name).unwrap();
        for label in labels {
            assert!(
                !contains(&dex, label),
                "Review the Android boundary for {label}"
            );
        }
    }
}

fn main() -> Result<()> {
    env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
    let sdk = PathBuf::from(env::var_os("ANDROID_HOME").ok_or("Set ANDROID_HOME")?);
    let java = PathBuf::from(env::var_os("JAVA_HOME").ok_or("Set JAVA_HOME")?).join("bin/java");
    let key = env::var_os("KEYSTORE").ok_or("Set KEYSTORE to a test key")?;
    env::var_os("KEYPASS").ok_or("Set KEYPASS")?;
    let bt = if sdk.join("android-15").exists() {
        sdk.join("android-15")
    } else {
        sdk.join("build-tools/35.0.0")
    };
    let api = if sdk.join("android-35").exists() {
        sdk.join("android-35/android.jar")
    } else {
        sdk.join("platforms/android-35/android.jar")
    };
    let output = Path::new(OUT);
    fs::create_dir_all(output)?;
    let deps = download()?;
    let libs = extract(&deps[2..])?;
    let native = native()?;
    let classes = output.join("classes");
    let dex = output.join("dex");
    for dir in [&classes, &dex] {
        if dir.exists() {
            fs::remove_dir_all(dir)?;
        }
        fs::create_dir_all(dir)?;
    }
    let boot = env::join_paths([&api, &bt.join("core-lambda-stubs.jar")])?;
    run(Command::new(&java)
        .arg("-jar")
        .arg(&deps[1])
        .args([
            "-encoding",
            "UTF-8",
            "-proc:none",
            "-nowarn",
            "-1.8",
            "-bootclasspath",
        ])
        .arg(boot)
        .arg("-classpath")
        .arg(env::join_paths(&libs.jars)?)
        .arg("-d")
        .arg(&classes)
        .args(files(Path::new("android"), "java")?))?;
    run(Command::new(&java)
        .args(["-Xmx1600m", "-cp"])
        .arg(&deps[0])
        .args(["com.android.tools.r8.D8", "--min-api", "29", "--lib"])
        .arg(&api)
        .arg("--output")
        .arg(&dex)
        .args(files(&classes, "class")?)
        .args(&libs.jars))?;
    let manifest = fs::read_to_string("AndroidManifest.xml")?
        .replace("local.filter.media", &format!("{APP}.media"))
        .replace("package=\"local.filter\"", &format!("package=\"{APP}\""))
        .replace("android:name=\".", "android:name=\"local.filter.")
        // A test build must never look like the real app on the same phone.
        .replace("android:label=\"Spam Denied\"", "android:label=\"Spam Denied Test\"");
    let xml = output.join("AndroidManifest.xml");
    fs::write(&xml, manifest)?;
    let base = output.join("base.apk");
    run(Command::new(bt.join("aapt"))
        .args(["package", "-f", "-M"])
        .arg(xml)
        .args(["-S", "res", "-I"])
        .arg(&api)
        .arg("-F")
        .arg(&base))?;
    let mut assets = ZipArchive::new(File::open(&base)?)?;
    let base = output.join("unsigned.apk");
    let mut apk = ZipWriter::new(File::create(&base)?);
    for i in 0..assets.len() {
        let asset = assets.by_index(i)?;
        apk.raw_copy_file(asset)?;
    }
    let compressed =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for file in files(&dex, "dex")? {
        apk.start_file(file.file_name().unwrap().to_string_lossy(), compressed)?;
        apk.write_all(&fs::read(file)?)?;
    }
    for (name, path) in native {
        apk.start_file(name, compressed)?;
        apk.write_all(&fs::read(path)?)?;
    }
    for (name, data) in libs.resources {
        apk.start_file(name, compressed)?;
        apk.write_all(&data)?;
    }
    drop(apk.finish()?);
    let aligned = output.join("aligned.apk");
    let signed = output.join("Spam-Denied.apk");
    run(Command::new(bt.join("zipalign"))
        .args(["-f", "-P", "16", "4"])
        .arg(&base)
        .arg(&aligned))?;
    let signer = bt.join("lib/apksigner.jar");
    run(Command::new(&java)
        .arg("-jar")
        .arg(&signer)
        .args(["sign", "--ks"])
        .arg(key)
        .args(["--ks-pass", "env:KEYPASS", "--out"])
        .arg(&signed)
        .arg(aligned))?;
    run(Command::new(&java)
        .arg("-jar")
        .arg(&signer)
        .args(["verify", "--verbose"])
        .arg(&signed))?;
    run(Command::new(bt.join("zipalign"))
        .args(["-c", "-P", "16", "4"])
        .arg(&signed))?;
    println!(
        "{}  {:x}",
        signed.display(),
        Sha256::digest(fs::read(&signed)?)
    );
    Ok(())
}
