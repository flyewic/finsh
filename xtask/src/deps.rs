//! Enforces unidirectional crate layering defined in `docs/specs/architecture.md`.
#![expect(clippy::print_stdout, reason = "CLI output")]

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, bail};
use cargo_metadata::{DependencyKind, MetadataCommand};

pub(crate) fn run() -> Result<()> {
    let metadata = MetadataCommand::new().no_deps().exec()?;

    let workspace_names: BTreeSet<&str> = metadata
        .workspace_packages()
        .into_iter()
        .map(|pkg| pkg.name.as_str())
        .collect();
    let crates_dir = metadata.workspace_root.join("crates");

    let allowed = allowed_edges();
    let mut violations = Vec::new();

    for pkg in metadata.workspace_packages() {
        let name = pkg.name.as_str();
        let is_library_crate = pkg.manifest_path.starts_with(&crates_dir);
        let Some(allowed_deps) = allowed.get(name) else {
            violations.push(format!(
                "crate `{name}` is not registered in xtask/src/deps.rs"
            ));
            continue;
        };

        for dep in &pkg.dependencies {
            if dep.kind == DependencyKind::Development {
                continue;
            }
            let dep_name = dep.name.as_str();
            if is_library_crate && dep_name == "anyhow" {
                violations.push(format!(
                    "disallowed dependency: library crate `{name}` must use `thiserror`, not `anyhow`"
                ));
            }
            if workspace_names.contains(dep_name) && !allowed_deps.contains(&dep_name) {
                violations.push(format!(
                    "disallowed workspace dependency: `{name}` -> `{dep_name}`"
                ));
            }
        }
    }

    if !violations.is_empty() {
        bail!(
            "crate layering violations:\n  - {}",
            violations.join("\n  - ")
        );
    }

    println!("xtask deps: crate layering verified");
    Ok(())
}

fn allowed_edges() -> BTreeMap<&'static str, Vec<&'static str>> {
    BTreeMap::from([
        ("finsh-core", vec![]),
        ("finsh-vault", vec![]),
        ("finsh-api", vec!["finsh-core"]),
        ("finsh-store", vec!["finsh-core"]),
        ("finsh-player", vec!["finsh-core"]),
        ("finsh-seerr", vec!["finsh-core"]),
        ("finsh-ratings", vec!["finsh-core"]),
        (
            "finsh-engine",
            vec![
                "finsh-api",
                "finsh-core",
                "finsh-player",
                "finsh-ratings",
                "finsh-seerr",
                "finsh-store",
                "finsh-vault",
            ],
        ),
        (
            "finsh-native",
            vec!["finsh-core", "finsh-engine", "finsh-player"],
        ),
        ("finsh-mock", vec!["finsh-core"]),
        ("finsh-mock-cli", vec!["finsh-mock"]),
        ("xtask", vec!["finsh-core"]),
    ])
}
