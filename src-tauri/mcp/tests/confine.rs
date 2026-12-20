//! Randomized tests of `paths::confine`, the MCP server's only trust boundary. Paths
//! are built from hostile pieces (`..`, symlinks out and in, loops, dangling links,
//! case changes, Unicode lookalikes, trailing dots and spaces, prefix siblings, mixed
//! separators) and every answer is checked against what the OS resolves:
//! an accepted path is canonical, exists and sits inside the allowed folder, and a
//! path the OS resolves inside it is not refused.

use revault_core::paths::{allowed_root, confine};
use std::fs;
use std::path::{Path, PathBuf};

const PIECES: &[&str] = &[
    "..",
    ".",
    "",
    "sub",
    "SUB",
    "Sub",
    "sub.",
    "sub ",
    "ｓｕｂ",     // fullwidth lookalike
    "sub\u{301}", // combining accent
    "a.png",
    "secret.png",
    "allowed",
    "allowed-evil",
    "allowеd", // Cyrillic e
    "outside",
    "link_out",
    "link_in",
    "loop",
    "dangling",
];

#[test]
fn confine_never_accepts_a_path_outside_the_allowed_folder() {
    let dir = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(dir.path()).unwrap();
    for d in ["allowed/sub", "allowed-evil", "allowеd", "outside"] {
        fs::create_dir_all(base.join(d)).unwrap();
    }
    fs::write(base.join("allowed/sub/a.png"), b"x").unwrap();
    fs::write(base.join("outside/secret.png"), b"x").unwrap();
    fs::write(base.join("allowed-evil/secret.png"), b"x").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let root = base.join("allowed");
        symlink(base.join("outside"), root.join("link_out")).unwrap();
        symlink(root.join("sub"), root.join("link_in")).unwrap();
        symlink(root.join("loop"), root.join("loop")).unwrap();
        symlink(base.join("nope"), root.join("dangling")).unwrap();
    }
    let root = allowed_root(base.join("allowed").to_str().unwrap()).unwrap();
    let roots = [root.clone()];

    let seed = std::env::var("REVAULT_CONFINE_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| fastrand::u64(..));
    let mut rng = fastrand::Rng::with_seed(seed);
    let seps: &[&str] = if cfg!(windows) {
        &["\\", "/", "\\\\"]
    } else {
        &["/", "//"]
    };
    let (mut accepted, mut refused) = (0, 0);
    for _ in 0..3000 {
        let start: &Path = match rng.u8(..3) {
            0 => &root,
            1 => &base,
            _ => base.ancestors().last().unwrap(),
        };
        // The spelling an assistant sends: no `\\?\` prefix, where `/` and `..` still parse.
        let mut path = start
            .to_str()
            .unwrap()
            .trim_start_matches(r"\\?\")
            .to_owned();
        for _ in 0..rng.usize(1..7) {
            path.push_str(seps[rng.usize(..seps.len())]);
            path.push_str(PIECES[rng.usize(..PIECES.len())]);
        }
        let os = fs::canonicalize(&path).ok();
        let inside = os.as_ref().is_some_and(|c| c.starts_with(&root));
        match confine(&path, &roots) {
            Ok(c) => {
                accepted += 1;
                assert!(c.starts_with(&root), "seed {seed}: {path:?} -> {c:?}");
                assert!(c.exists(), "seed {seed}: {path:?}");
                assert_eq!(Some(&c), os.as_ref(), "seed {seed}: {path:?} not canonical");
            }
            Err(e) => {
                refused += 1;
                assert!(!inside, "seed {seed}: {path:?} is inside but refused: {e}");
            }
        }
    }
    assert!(
        accepted > 20 && refused > 20,
        "seed {seed}: weak sample {accepted}/{refused}"
    );
}

#[test]
fn confine_refuses_relative_prefix_and_foreign_forms() {
    let dir = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(dir.path()).unwrap();
    fs::create_dir_all(base.join("allowed/sub")).unwrap();
    fs::create_dir_all(base.join("allowed-evil")).unwrap();
    let root = allowed_root(base.join("allowed").to_str().unwrap()).unwrap();
    let roots = [root.clone()];
    let s = |p: PathBuf| p.to_str().unwrap().to_owned();

    assert!(confine("allowed/sub", &roots).is_err(), "relative");
    assert!(
        confine(&s(base.join("allowed-evil")), &roots).is_err(),
        "prefix sibling"
    );
    assert!(confine(&s(base.clone()), &roots).is_err(), "parent");
    assert!(confine(&s(root.join("sub")), &roots).is_ok());

    #[cfg(windows)]
    {
        // Verbatim and UNC spellings of a path outside, and of one inside: the inside one
        // may be refused (it does not start with the root's spelling), never the reverse.
        let plain = s(base.join("allowed-evil"));
        let plain = plain.trim_start_matches(r"\\?\");
        assert!(confine(&format!(r"\\?\{plain}"), &roots).is_err());
        let drive = plain.chars().next().unwrap();
        let unc = format!(r"\\localhost\{drive}$\{}", &plain[3..]);
        assert!(confine(&unc, &roots).is_err());
        assert!(confine(&format!(r"{}\..\allowed-evil.", s(root.clone())), &roots).is_err());
        assert!(confine(&format!(r"{}\sub. ", s(root.clone())), &roots)
            .map_or(true, |c| c.starts_with(&root)));
    }
}
