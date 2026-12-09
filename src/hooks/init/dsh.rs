//! Materialize the DSH Cordis bundle; installation and activation belong to DSH.

use super::{InitContext, integrity, user_dirs};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const MANIFEST: &str = ".rtk-dsh.json";
const FILES: [(&str, &str); 6] = [
    (
        "package.json",
        include_str!("../../../hooks/dsh/package.json"),
    ),
    (
        "cordis.patch.yml",
        include_str!("../../../hooks/dsh/cordis.patch.yml"),
    ),
    ("index.js", include_str!("../../../hooks/dsh/index.js")),
    ("icon.svg", include_str!("../../../hooks/dsh/icon.svg")),
    (
        "locale/en.json",
        include_str!("../../../hooks/dsh/locale/en.json"),
    ),
    (
        "locale/zh.json",
        include_str!("../../../hooks/dsh/locale/zh.json"),
    ),
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BundleManifest {
    schema_version: u32,
    rtk_version: String,
    files: BTreeMap<String, String>,
}

impl BundleManifest {
    fn embedded() -> Self {
        Self {
            schema_version: 1,
            rtk_version: env!("CARGO_PKG_VERSION").to_string(),
            files: FILES
                .iter()
                .map(|(name, content)| {
                    (
                        name.to_string(),
                        integrity::compute_hash_bytes(content.as_bytes()),
                    )
                })
                .collect(),
        }
    }
}

fn bundle_dir(global: bool) -> Result<PathBuf> {
    let base = if global {
        user_dirs::config().context("Cannot determine RTK configuration directory")?
    } else {
        user_dirs::current_dir()
            .context("Failed to read current directory")?
            .join(".rtk")
    };
    std::path::absolute(base.join("dsh")).context("Failed to resolve absolute DSH bundle directory")
}

// Never follow a user-provided symlink when writing or deleting bundle content.
fn check_directories(dir: &Path) -> Result<()> {
    for ancestor in dir.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) if !meta.file_type().is_dir() => {
                bail!("Refusing non-directory or symlink: {}", ancestor.display());
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("Failed to inspect {}", ancestor.display()));
            }
        }
    }
    Ok(())
}

fn read_regular(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => fs::read(path)
            .map(Some)
            .with_context(|| format!("Failed to read {}", path.display())),
        Ok(_) => bail!("Refusing non-file or symlink: {}", path.display()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("Failed to inspect {}", path.display())),
    }
}

fn read_manifest(dir: &Path) -> Result<Option<BundleManifest>> {
    let Some(bytes) = read_regular(&dir.join(MANIFEST))? else {
        return Ok(None);
    };
    let manifest: BundleManifest = serde_json::from_slice(&bytes).with_context(|| {
        format!(
            "Invalid DSH ownership manifest: {}",
            dir.join(MANIFEST).display()
        )
    })?;
    if manifest.schema_version != 1
        || manifest.files.len() != FILES.len()
        || FILES.iter().any(|(name, _)| {
            !manifest.files.get(*name).is_some_and(|hash| {
                hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
        })
    {
        bail!(
            "Unrecognized DSH ownership manifest: {}",
            dir.join(MANIFEST).display()
        );
    }
    Ok(Some(manifest))
}

fn write_file(path: &Path, content: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("Bundle file has no parent directory")?;
    fs::create_dir_all(parent).with_context(|| format!("Failed to create {}", parent.display()))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("Failed to stage {}", path.display()))?;
    temp.write_all(content)
        .with_context(|| format!("Failed to stage {}", path.display()))?;
    temp.persist(path)
        .with_context(|| format!("Failed to write {}", path.display()))?;
    Ok(())
}

pub fn run_dsh_mode(global: bool, ctx: InitContext) -> Result<()> {
    materialize_at(&bundle_dir(global)?, ctx)
}

fn materialize_at(dir: &Path, ctx: InitContext) -> Result<()> {
    check_directories(&dir.join("locale"))?;
    let previous = read_manifest(dir)?;
    if previous.is_none()
        && dir.exists()
        && fs::read_dir(dir)
            .with_context(|| format!("Failed to inspect {}", dir.display()))?
            .next()
            .transpose()
            .context("Failed to inspect DSH bundle contents")?
            .is_some()
    {
        bail!(
            "Refusing unowned DSH bundle directory: {}. Move it aside before initializing.",
            dir.display()
        );
    }
    // Preflight every managed file before making any changes.
    for (name, _) in FILES {
        if let Some(bytes) = read_regular(&dir.join(name))? {
            let hash = integrity::compute_hash_bytes(&bytes);
            if previous.as_ref().and_then(|m| m.files.get(name)) != Some(&hash) {
                bail!(
                    "Preserving modified DSH bundle file: {}. Move the bundle aside before initializing.",
                    dir.join(name).display()
                );
            }
        }
    }
    let manifest = serde_json::to_vec_pretty(&BundleManifest::embedded())
        .context("Failed to serialize DSH ownership manifest")?;
    for (name, content) in FILES {
        let path = dir.join(name);
        if read_regular(&path)?.as_deref() != Some(content.as_bytes()) {
            if ctx.dry_run {
                println!("[dry-run] Would write {}", path.display());
                if ctx.verbose > 0 {
                    println!("{content}");
                }
            } else {
                write_file(&path, content.as_bytes())?;
            }
        }
    }
    if read_regular(&dir.join(MANIFEST))?.as_deref() != Some(manifest.as_slice()) {
        if ctx.dry_run {
            println!("[dry-run] Would write {}", dir.join(MANIFEST).display());
        } else {
            write_file(&dir.join(MANIFEST), &manifest)?;
        }
    }
    println!(
        "DSH bundle {}: {}",
        if ctx.dry_run { "preview" } else { "ready" },
        dir.display()
    );
    println!(
        "Install this absolute package directory via DSH Plugin Manager: {}",
        dir.display()
    );
    println!(
        "Installation and activation are separate: enable the installed RTK bundle in DSH Plugin Manager."
    );
    println!(
        "DSH filters completed foreground stdout through rtk pipe; original commands, permissions and exit status are preserved."
    );
    Ok(())
}

pub fn show_dsh_config(global: bool) -> Result<()> {
    let dir = bundle_dir(global)?;
    check_directories(&dir.join("locale"))?;
    println!("DSH bundle directory: {}", dir.display());
    if let Some(manifest) = read_manifest(&dir)? {
        for (name, _) in FILES {
            let status = match read_regular(&dir.join(name))? {
                Some(bytes)
                    if manifest.files.get(name) == Some(&integrity::compute_hash_bytes(&bytes)) =>
                {
                    "unchanged"
                }
                Some(_) => "modified",
                None => "missing",
            };
            println!("  {name}: {status}");
        }
    } else {
        println!("No RTK-managed DSH bundle materialized.");
    }
    println!("Installation and activation must be checked separately in DSH Plugin Manager.");
    Ok(())
}

pub fn uninstall_dsh(global: bool, ctx: InitContext) -> Result<()> {
    uninstall_at(&bundle_dir(global)?, ctx)
}

fn uninstall_at(dir: &Path, ctx: InitContext) -> Result<()> {
    check_directories(&dir.join("locale"))?;
    let Some(manifest) = read_manifest(dir)? else {
        println!("No RTK-managed DSH bundle to remove at {}", dir.display());
        return Ok(());
    };
    let mut preserved = false;
    for (name, _) in FILES {
        let path = dir.join(name);
        match read_regular(&path) {
            Ok(None) => {}
            Ok(Some(bytes))
                if manifest.files.get(name) == Some(&integrity::compute_hash_bytes(&bytes)) =>
            {
                if ctx.dry_run {
                    println!("[dry-run] Would remove {}", path.display());
                } else {
                    fs::remove_file(&path)
                        .with_context(|| format!("Failed to remove {}", path.display()))?;
                }
            }
            Ok(Some(_)) => {
                preserved = true;
                println!("Preserving modified DSH bundle file: {}", path.display());
            }
            Err(err) => {
                preserved = true;
                println!("Preserving DSH bundle file: {err:#}");
            }
        }
    }
    if !preserved {
        if ctx.dry_run {
            println!("[dry-run] Would remove {}", dir.join(MANIFEST).display());
        } else {
            fs::remove_file(dir.join(MANIFEST))
                .context("Failed to remove DSH ownership manifest")?;
        }
    }
    if !ctx.dry_run {
        // Only remove empty directories; custom content always survives.
        for path in [dir.join("locale"), dir.to_path_buf()] {
            match fs::remove_dir(&path) {
                Ok(()) => {}
                Err(err)
                    if matches!(
                        err.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
                    ) => {}
                Err(err) => {
                    return Err(err).with_context(|| {
                        format!("Failed to remove empty directory {}", path.display())
                    });
                }
            }
        }
    }
    println!(
        "DSH bundle removal {}: {}",
        if ctx.dry_run { "preview" } else { "complete" },
        dir.display()
    );
    println!("Disable or remove the installed bundle separately in DSH Plugin Manager.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().expect("scratch directory");
        let dir = temp.path().join(".rtk/dsh");
        (temp, dir)
    }

    #[test]
    fn dsh_materializes_exact_embedded_bundle_and_manifest() {
        let (_temp, dir) = setup();
        materialize_at(&dir, InitContext::default()).expect("materialize");
        let manifest = read_manifest(&dir)
            .expect("read manifest")
            .expect("owned bundle");
        assert_eq!(manifest.rtk_version, env!("CARGO_PKG_VERSION"));
        for (name, content) in FILES {
            assert_eq!(
                fs::read(dir.join(name)).expect("bundle file"),
                content.as_bytes()
            );
            assert_eq!(
                manifest.files.get(name),
                Some(&integrity::compute_hash_bytes(content.as_bytes()))
            );
        }
        let package: serde_json::Value =
            serde_json::from_str(FILES[0].1).expect("package metadata");
        assert!(package["name"].is_string());
        assert!(package["version"].is_string());
        assert_eq!(package["exports"]["."], "./index.js");
        assert_eq!(package["dsh"]["bundle"]["patch"], "./cordis.patch.yml");
    }

    #[test]
    fn dsh_dry_run_never_creates_bundle() {
        let (temp, dir) = setup();
        materialize_at(
            &dir,
            InitContext {
                dry_run: true,
                ..InitContext::default()
            },
        )
        .expect("preview");
        assert!(!temp.path().join(".rtk").exists());
        uninstall_at(
            &dir,
            InitContext {
                dry_run: true,
                ..InitContext::default()
            },
        )
        .expect("uninstall preview");
        assert!(!dir.exists());
    }

    #[test]
    fn dsh_reinit_is_idempotent_and_keeps_custom_content() {
        let (_temp, dir) = setup();
        materialize_at(&dir, InitContext::default()).expect("materialize");
        let before = fs::metadata(dir.join("index.js"))
            .expect("metadata")
            .modified()
            .expect("mtime");
        fs::write(dir.join("notes.txt"), "mine").expect("custom file");
        materialize_at(&dir, InitContext::default()).expect("reinitialize");
        assert_eq!(
            before,
            fs::metadata(dir.join("index.js"))
                .expect("metadata")
                .modified()
                .expect("mtime")
        );
        assert_eq!(
            fs::read_to_string(dir.join("notes.txt")).expect("notes"),
            "mine"
        );
    }

    #[test]
    fn dsh_reinit_refuses_edits_before_writing_anything() {
        let (_temp, dir) = setup();
        materialize_at(&dir, InitContext::default()).expect("materialize");
        fs::write(dir.join("index.js"), "user code").expect("edit");
        fs::remove_file(dir.join("package.json")).expect("remove metadata");
        assert!(materialize_at(&dir, InitContext::default()).is_err());
        assert!(!dir.join("package.json").exists());
        assert_eq!(
            fs::read_to_string(dir.join("index.js")).expect("edited file"),
            "user code"
        );
    }

    #[test]
    fn dsh_refuses_unknown_collision() {
        let (_temp, dir) = setup();
        fs::create_dir_all(&dir).expect("directory");
        fs::write(dir.join("index.js"), "unowned").expect("unowned file");
        assert!(materialize_at(&dir, InitContext::default()).is_err());
        uninstall_at(&dir, InitContext::default()).expect("unowned uninstall");
        assert_eq!(
            fs::read_to_string(dir.join("index.js")).expect("unowned file"),
            "unowned"
        );
        assert!(!dir.join(MANIFEST).exists());
    }

    #[test]
    fn dsh_uninstall_removes_owned_bundle_only() {
        let (temp, dir) = setup();
        materialize_at(&dir, InitContext::default()).expect("materialize");
        fs::write(temp.path().join(".rtk/filters.toml"), "custom").expect("sibling");
        uninstall_at(&dir, InitContext::default()).expect("uninstall");
        assert!(!dir.exists());
        assert!(temp.path().join(".rtk/filters.toml").exists());
        uninstall_at(&dir, InitContext::default()).expect("repeat uninstall");
    }

    #[test]
    fn dsh_uninstall_preserves_changed_bundle_and_custom_files() {
        let (_temp, dir) = setup();
        materialize_at(&dir, InitContext::default()).expect("materialize");
        fs::write(dir.join("index.js"), "custom plugin").expect("edit");
        fs::write(dir.join("notes.txt"), "custom notes").expect("notes");
        uninstall_at(&dir, InitContext::default()).expect("uninstall");
        assert_eq!(
            fs::read_to_string(dir.join("index.js")).expect("plugin"),
            "custom plugin"
        );
        assert!(dir.join("notes.txt").exists());
        assert!(dir.join(MANIFEST).exists());
        assert!(!dir.join("package.json").exists());
    }

    #[test]
    fn dsh_uninstall_dry_run_preserves_all_files() {
        let (_temp, dir) = setup();
        materialize_at(&dir, InitContext::default()).expect("materialize");
        uninstall_at(
            &dir,
            InitContext {
                dry_run: true,
                ..InitContext::default()
            },
        )
        .expect("preview");
        for (name, content) in FILES {
            assert_eq!(
                fs::read(dir.join(name)).expect("file preserved"),
                content.as_bytes()
            );
        }
        assert!(dir.join(MANIFEST).exists());
    }

    #[test]
    fn dsh_rejects_manifest_with_unrecognized_paths() {
        let (_temp, dir) = setup();
        materialize_at(&dir, InitContext::default()).expect("materialize");
        let mut manifest = BundleManifest::embedded();
        manifest.files.remove("index.js");
        manifest.files.insert("../victim".into(), "0".repeat(64));
        fs::write(
            dir.join(MANIFEST),
            serde_json::to_vec(&manifest).expect("serialize"),
        )
        .expect("manifest");
        assert!(uninstall_at(&dir, InitContext::default()).is_err());
        assert!(dir.join("index.js").exists());
    }

    #[cfg(unix)]
    #[test]
    fn dsh_refuses_symlinked_bundle_directory() {
        let (temp, dir) = setup();
        let outside = temp.path().join("outside");
        fs::create_dir_all(&outside).expect("outside directory");
        fs::create_dir_all(dir.parent().expect("parent")).expect("parent directory");
        std::os::unix::fs::symlink(&outside, &dir).expect("symlink");
        assert!(materialize_at(&dir, InitContext::default()).is_err());
        assert!(uninstall_at(&dir, InitContext::default()).is_err());
        assert_eq!(fs::read_dir(outside).expect("outside").count(), 0);
    }
}
