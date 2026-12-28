//! Repository check: clippy, unused function candidates, and repeated work.
//!
//! Run with `cargo mbs-check` from the repository root.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let root = repo_root();
    let mut failed = false;
    println!("== 1. build check (clippy, all targets) ==");
    if !clippy_clean(&root) {
        failed = true;
    }

    println!();
    println!("== 2. functions that nothing calls (candidates) ==");
    let files = rust_files(&root);
    unused_candidates(&files);
    println!("(a trait method and a function reached by name are used too)");

    println!();
    println!("== 3. repeated work (candidates) ==");
    repeated_work(&files);

    println!();
    println!("== done ==");
    if failed {
        std::process::exit(1);
    }
}

fn repo_root() -> PathBuf {
    let mut dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if dir.join("Cargo.toml").is_file() && dir.join("src").is_dir() {
            return dir;
        }
        if !dir.pop() {
            return std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        }
    }
}

fn clippy_clean(root: &Path) -> bool {
    let output = Command::new("cargo")
        .args(["clippy", "--all-targets", "--message-format", "short"])
        .current_dir(root)
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            println!("could not run cargo clippy: {error}");
            return false;
        }
    };
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    let mut found = Vec::new();
    for line in combined.lines() {
        if (line.starts_with("error") || line.starts_with("warning") || line.starts_with("src/"))
            && !line.contains("Git tree")
        {
            found.push(line.to_string());
        }
    }
    if !output.status.success() && found.is_empty() {
        println!("cargo clippy failed");
        return false;
    }
    if found.is_empty() {
        println!("clean");
        return true;
    }
    for line in found {
        println!("{line}");
    }
    false
}

struct RustFile {
    relative: String,
    lines: Vec<String>,
}

fn rust_files(root: &Path) -> Vec<RustFile> {
    let mut paths = Vec::new();
    collect_rust_paths(&root.join("src"), &mut paths);
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path.as_path())
            .to_string_lossy()
            .replace('\\', "/");
        files.push(RustFile {
            relative,
            lines: text.lines().map(str::to_string).collect(),
        });
    }
    files
}

fn collect_rust_paths(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rust_paths(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn count_tokens(line: &str, counts: &mut BTreeMap<String, usize>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            *counts.entry(line[start..i].to_string()).or_default() += 1;
        } else {
            i += 1;
        }
    }
}

fn definitions_in_line(line: &str) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut names = Vec::new();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if &bytes[i..i + 2] == b"fn"
            && (i == 0 || !is_ident_char(bytes[i - 1]))
            && bytes[i + 2] == b' '
        {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            let start = j;
            if start < bytes.len() && (bytes[start].is_ascii_alphabetic() || bytes[start] == b'_') {
                while j < bytes.len() && is_ident_char(bytes[j]) {
                    j += 1;
                }
                names.push(line[start..j].to_string());
                i = j;
                continue;
            }
        }
        i += 1;
    }
    names
}

fn unused_candidates(files: &[RustFile]) {
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    let mut defs: BTreeMap<String, usize> = BTreeMap::new();
    let mut locations: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut tests: BTreeSet<String> = BTreeSet::new();

    for file in files {
        for (index, line) in file.lines.iter().enumerate() {
            count_tokens(line, &mut uses);
            let names = definitions_in_line(line);
            if names.is_empty() {
                continue;
            }
            let previous = index
                .checked_sub(1)
                .and_then(|prev| file.lines.get(prev))
                .map(String::as_str)
                .unwrap_or("");
            let is_test = previous.contains("#[test]") || previous.contains("#[tokio::test]");
            for name in names {
                *defs.entry(name.clone()).or_default() += 1;
                let entry = locations.entry(name.clone()).or_default();
                if entry.len() < 3 {
                    entry.push(format!("{}:{}:{}", file.relative, index + 1, line));
                }
                if is_test {
                    tests.insert(name);
                }
            }
        }
    }

    let mut unused: Vec<String> = defs
        .iter()
        .filter(|(name, def_count)| {
            let used = uses.get(*name).copied().unwrap_or(0);
            used <= **def_count
                && name.as_str() != "main"
                && name.as_str() != "new"
                && name.as_str() != "default"
                && !tests.contains(name.as_str())
        })
        .map(|(name, _)| name.clone())
        .collect();
    unused.sort();

    if unused.is_empty() {
        println!("none");
        return;
    }
    for (printed, name) in unused.into_iter().enumerate() {
        if printed == 80 {
            println!("... and more");
            break;
        }
        if let Some(places) = locations.get(&name) {
            for place in places {
                println!("{place}");
            }
        }
    }
}

fn repeated_work(files: &[RustFile]) {
    let sort_patterns = ["sort_by_key(", "sort_by("];
    let case_hints = ["to_lowercase", "to_uppercase"];
    println!("-- sort with a key that allocates per comparison: use sort_by_cached_key --");
    let mut found = false;
    for file in files {
        for (index, line) in file.lines.iter().enumerate() {
            if sort_patterns.iter().any(|pattern| line.contains(pattern))
                && case_hints.iter().any(|hint| line.contains(hint))
            {
                println!("{}:{}:{}", file.relative, index + 1, line);
                found = true;
            }
        }
    }
    if !found {
        println!("none");
    }

    let call_prefixes = [".filter", ".any", ".find", ".position", ".retain"];
    let lower_call = concat!("to_lower", "case()");
    println!("-- a lowercase copy made for each item of a test --");
    found = false;
    for file in files {
        for (index, line) in file.lines.iter().enumerate() {
            if let Some(start) = call_prefixes
                .iter()
                .filter_map(|prefix| line.find(&format!("{prefix}(")))
                .min()
            {
                if line[start..].contains(lower_call) {
                    println!("{}:{}:{}", file.relative, index + 1, line);
                    found = true;
                }
            }
        }
    }
    if !found {
        println!("none");
    }

    println!("-- a map entry chosen by iteration order instead of age --");
    let order_key = concat!("keys().", "next()");
    found = false;
    for file in files {
        for (index, line) in file.lines.iter().enumerate() {
            if !line.contains(order_key) {
                continue;
            }
            let previous = index
                .checked_sub(1)
                .and_then(|prev| file.lines.get(prev))
                .map(String::as_str)
                .unwrap_or("");
            if !previous.contains("check-ok:") {
                println!("{}:{}:{}", file.relative, index + 1, line);
                found = true;
            }
        }
    }
    if !found {
        println!("none");
    }
}
