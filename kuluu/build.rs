fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/branding/kuluu.rc");
    println!("cargo:rerun-if-changed=assets/branding/kuluu.ico");
    embed_resource::compile_for("assets/branding/kuluu.rc", ["kuluu"], embed_resource::NONE)
        .manifest_required()
        .expect("compile the Kuluu Windows icon resource");

    // The launcher footer stamps the build so a bug report identifies its
    // artifact. Cargo exposes the resolved target triple to build scripts only;
    // there is no `env!` for it in the crate. It has to be the *compile* target,
    // not `std::env::consts::ARCH`/`OS`, because the Steam Deck path
    // cross-builds x86_64-unknown-linux-gnu from an Apple Silicon host.
    let target = std::env::var("TARGET").expect("cargo sets TARGET for build scripts");
    println!("cargo:rustc-env=KULUU_TARGET_TRIPLE={target}");
    println!("cargo:rustc-env=KULUU_BUILD_SOURCE={}", build_source());
}

/// The source of this build for the launcher footer: `release` for the published version, else a
/// short commit, with `-dirty` when tracked files have changes. Empty when unknown.
///
/// `KULUU_BUILD_SOURCE` overrides it where Git is absent, as in the Linux container. An
/// unoptimized build does not ask Git: a new value for each commit would compile this crate again
/// in every worktree and miss the shared build cache.
fn build_source() -> String {
    println!("cargo:rerun-if-env-changed=KULUU_BUILD_SOURCE");
    if let Some(given) = std::env::var("KULUU_BUILD_SOURCE")
        .ok()
        .filter(|given| !given.is_empty())
    {
        return given;
    }
    if std::env::var("PROFILE").as_deref() != Ok("release") {
        return String::new();
    }
    for path in ["HEAD", "index"] {
        if let Some(path) = git(&["rev-parse", "--path-format=absolute", "--git-path", path]) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    for member in std::fs::read_dir("..").into_iter().flatten().flatten() {
        let source = member.path().join("src");
        if member.path().join("Cargo.toml").is_file() && source.is_dir() {
            println!("cargo:rerun-if-changed={}", source.display());
        }
    }
    let Some(commit) = git(&["rev-parse", "--short=9", "HEAD"]) else {
        return String::new();
    };
    let clean = git(&["status", "--porcelain", "--untracked-files=no"])
        .is_some_and(|changes| changes.is_empty());
    let tag = concat!("refs/tags/v", env!("CARGO_PKG_VERSION"), "^{commit}");
    let tagged = git(&["rev-parse", "--verify", "--quiet", "--short=9", tag])
        .is_some_and(|tagged| tagged == commit);
    match (clean, tagged) {
        (true, true) => "release".to_string(),
        (true, false) => commit,
        (false, _) => format!("{commit}-dirty"),
    }
}

/// Takes no optional lock, so a status query leaves the index, and with it this script's inputs,
/// unchanged.
fn git(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_string())
}
