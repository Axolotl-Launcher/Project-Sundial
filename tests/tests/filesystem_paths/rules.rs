use std::path::Path;
use syn::UseTree;

#[test]
fn partial_download_suffixes_are_owned_by_storage_layout() {
    use std::process::Command;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let output = Command::new("git")
        .current_dir(root)
        .args(["grep", "-l"])
        .arg([".axl", "-part"].concat())
        .args(["--", "*.rs"])
        .output()
        .expect("search tracked Rust sources");
    assert!(output.status.success());
    let files = String::from_utf8_lossy(&output.stdout);
    assert!(
        files
            .lines()
            .all(|path| path.starts_with("backend/owners/storage/layout/src/")),
        "partial-download suffix escaped storage layout: {files}"
    );
}

pub(super) const SOURCE_ROOTS: [&str; 7] = [
    "backend",
    "frontend",
    "host/linux",
    "host/macos",
    "host/windows",
    "shared",
    "tools",
];

/// Crates that define managed or contract-fixed locations rather than consume them.
const PATH_OWNERS: [&str; 3] = [
    "backend/contracts/install_marker/src/",
    "backend/owners/storage/src/",
    "backend/owners/storage/layout/src/",
];

pub(super) fn path_owner(path: &str) -> bool {
    PATH_OWNERS.iter().any(|prefix| path.starts_with(prefix))
}

const EXCEPTIONS: &[(&str, &str, &[&str])] = &[
    (
        "backend/owners/installation/install_runtime/src/runtime.rs",
        "executable_in",
        &["bin", "JAVA_BIN"],
    ),
    (
        "backend/owners/installation/install_runtime/src/runtime.rs",
        "home_of",
        &["jre.bundle/Contents/Home"],
    ),
    (
        "backend/owners/launch/src/java/runtime.rs",
        "read_release",
        &["release"],
    ),
    (
        "backend/owners/launch/src/java/application.rs",
        "matches_runtime",
        &["product-info.json", "Resources/product-info.json"],
    ),
    (
        "backend/owners/launch/src/platform.rs",
        "java_bin",
        &["bin"],
    ),
    (
        "backend/owners/launch/src/platform.rs",
        "managed_home",
        &["jre.bundle"],
    ),
    (
        "backend/owners/launch/src/platform.rs",
        "bundle_home",
        &["Contents", "Home"],
    ),
    (
        "backend/owners/state/src/profile/resources.rs",
        "collect_entry",
        &["{folder}/{name}"],
    ),
    ("backend/core/src/secrets.rs", "load_curseforge", &["."]),
    ("tools/mmc-convert/src/jars.rs", "add", &["layer-{}.jar"]),
    (
        "tools/mmc-convert/src/jars.rs",
        "install",
        &["replacement.jar"],
    ),
    // The Lab Minecraft bundle has a fixed archive layout; callers pass its
    // extracted root and never construct launcher-managed directories.
    (
        "shared/lab-minecraft/src/resources.rs",
        "items",
        &["items/{}.json"],
    ),
    (
        "shared/lab-minecraft/src/resources.rs",
        "vanilla_tags",
        &["tags/{}.json"],
    ),
];

pub(super) fn allowed(path: &str, function: Option<&str>, literal: &str) -> bool {
    EXCEPTIONS.iter().any(|(file, name, values)| {
        *file == path && Some(*name) == function && values.contains(&literal)
    })
}

pub(super) fn imports_directory_api_glob(tree: &UseTree, directory_api: bool) -> bool {
    match tree {
        UseTree::Path(path) => {
            let directory_api = directory_api
                || matches!(
                    path.ident.to_string().as_str(),
                    "env" | "dirs" | "dirs_next" | "directories" | "directories_next" | "tempfile"
                );
            imports_directory_api_glob(&path.tree, directory_api)
        }
        UseTree::Group(group) => group
            .items
            .iter()
            .any(|tree| imports_directory_api_glob(tree, directory_api)),
        UseTree::Glob(_) => directory_api,
        _ => false,
    }
}

pub(super) fn chooses_system_directory(path: &[&str]) -> bool {
    matches!(
        path,
        [
            "dirs" | "dirs_next" | "directories" | "directories_next",
            ..
        ] | [
            ..,
            "env",
            "temp_dir" | "home_dir" | "current_dir" | "set_current_dir" | "vars" | "vars_os"
        ] | [
            "tempfile",
            "tempdir" | "tempfile" | "tempfile_in_current_dir"
        ] | [.., "NamedTempFile", "new"]
    )
}

pub(super) fn reads_environment(path: &[&str]) -> bool {
    matches!(
        path,
        [.., "env", "var" | "var_os" | "set_var" | "remove_var"]
    )
}

pub(super) fn directory_key(key: &str) -> bool {
    let key = key.to_ascii_uppercase();
    (key.starts_with("AXLAUNCHER_") && key.ends_with("_DIR"))
        || matches!(
            key.as_str(),
            "HOME"
                | "USERPROFILE"
                | "HOMEDRIVE"
                | "HOMEPATH"
                | "APPDATA"
                | "LOCALAPPDATA"
                | "XDG_DATA_HOME"
                | "XDG_CONFIG_HOME"
                | "XDG_CACHE_HOME"
                | "XDG_RUNTIME_DIR"
                | "TEMP"
                | "TMP"
                | "TMPDIR"
        )
}

pub(super) fn filesystem_arguments(path: &[&str]) -> &'static [usize] {
    match path {
        [.., "fs", "rename" | "copy" | "hard_link"] => &[0, 1],
        [
            ..,
            "Path" | "PathBuf",
            "join" | "push" | "with_file_name" | "with_extension" | "set_file_name"
            | "set_extension",
        ] => &[0, 1],
        [
            ..,
            "Path" | "PathBuf",
            "new" | "from" | "exists" | "is_file" | "is_dir",
        ]
        | [.., "File", "open" | "create" | "create_new"]
        | [.., "path", "absolute"]
        | [
            ..,
            "fs",
            "canonicalize" | "create_dir" | "create_dir_all" | "read" | "read_dir"
            | "read_to_string" | "write" | "open" | "remove_dir" | "remove_dir_all" | "remove_file"
            | "metadata" | "symlink_metadata" | "read_link" | "set_permissions",
        ] => &[0],
        _ => &[],
    }
}
