use crate::catalog;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_SKILL_REPO_URL: &str = "https://github.com/Kabil777/kite";
pub const DEFAULT_BUNDLED_SKILL: &str = "kite-plugin";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    pub scope: String,
    pub path: PathBuf,
}

pub fn validate_skill_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("Skill name must be 1 to 64 characters".to_string());
    }
    if trimmed.starts_with('-') || trimmed.ends_with('-') {
        return Err(format!("Skill name '{}' cannot start or end with '-'", trimmed));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(format!(
            "Skill name '{}' may only contain lowercase letters, digits, and '-'",
            trimmed
        ));
    }
    Ok(trimmed.to_string())
}

pub fn default_global_skills_dir() -> PathBuf {
    if let Ok(override_dir) = env::var("KITE_SKILLS_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("~"))
        .join(".agents")
        .join("skills")
}

pub fn resolve_skills_root(local: bool, custom_dir: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(dir) = custom_dir {
        return Ok(dir.to_path_buf());
    }
    if local {
        return env::current_dir()
            .map(|d| d.join(".agents").join("skills"))
            .map_err(|e| format!("Failed to resolve current directory: {}", e));
    }
    Ok(default_global_skills_dir())
}

pub fn parse_skill_frontmatter(skill_md: &Path) -> Result<(String, String), String> {
    let raw = fs::read_to_string(skill_md)
        .map_err(|e| format!("Failed to read {}: {}", skill_md.display(), e))?;
    let rest = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))
        .ok_or_else(|| format!("{} is missing leading YAML frontmatter (`---`)", skill_md.display()))?;
    let end = rest
        .find("\n---")
        .or_else(|| rest.find("\r\n---"))
        .ok_or_else(|| format!("{} is missing closing YAML frontmatter (`---`)", skill_md.display()))?;
    let yaml_block = &rest[..end];
    let val: serde_yaml::Value = serde_yaml::from_str(yaml_block)
        .map_err(|e| format!("Invalid YAML frontmatter in {}: {}", skill_md.display(), e))?;
    let map = val
        .as_mapping()
        .ok_or_else(|| format!("Frontmatter in {} must be a YAML mapping", skill_md.display()))?;

    let raw_name = map
        .get(serde_yaml::Value::String("name".to_string()))
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{} frontmatter missing string field 'name'", skill_md.display()))?;
    let name = validate_skill_name(raw_name)?;

    let desc = map
        .get(serde_yaml::Value::String("description".to_string()))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{} frontmatter missing non-empty 'description'", skill_md.display()))?
        .to_string();

    Ok((name, desc))
}

fn find_local_bundled_skill_dir(name: &str) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join("skills").join(name));
    }
    if let Some(data_dir) = dirs::data_dir() {
        candidates.push(data_dir.join("kite-shell").join("skills").join(name));
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(prefix) = exe.parent().and_then(|p| p.parent()) {
            candidates.push(prefix.join("share").join("kite-shell").join("skills").join(name));
        }
    }
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("skills")
            .join(name),
    );
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Projects").join("kite").join("skills").join(name));
    }
    candidates
        .into_iter()
        .find(|p| p.join("SKILL.md").is_file())
}

fn locate_skill_in_clone(clone_dir: &Path, subpath: Option<&str>) -> Result<PathBuf, String> {
    if let Some(sub) = subpath {
        let cand = clone_dir.join(sub);
        if cand.join("SKILL.md").is_file() {
            return Ok(cand);
        }
        return Err(format!("No SKILL.md found under '{}'", sub));
    }

    if clone_dir.join("SKILL.md").is_file() {
        return Ok(clone_dir.to_path_buf());
    }

    let skills_sub = clone_dir.join("skills");
    if skills_sub.is_dir() {
        let mut found = Vec::new();
        if let Ok(entries) = fs::read_dir(&skills_sub) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.is_dir() && p.join("SKILL.md").is_file() {
                    found.push(p);
                }
            }
        }
        found.sort();
        if found.len() == 1 {
            return Ok(found.remove(0));
        }
        if found.len() > 1 {
            let names: Vec<String> = found
                .iter()
                .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(|s| format!("skills/{}", s)))
                .collect();
            return Err(format!(
                "Repository contains multiple skills; append #<subpath> (available: {})",
                names.join(", ")
            ));
        }
    }

    Err("Repository does not contain SKILL.md (or skills/<name>/SKILL.md)".to_string())
}

fn collect_skills_in_dir(dir: &Path, scope: &str, out: &mut Vec<SkillInfo>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') || !path.is_dir() {
            continue;
        }
        let skill_md = path.join("SKILL.md");
        if !skill_md.is_file() {
            continue;
        }
        let (name, description) = match parse_skill_frontmatter(&skill_md) {
            Ok(parsed) => parsed,
            Err(_) => (
                entry.file_name().to_string_lossy().to_string(),
                "(invalid SKILL.md)".to_string(),
            ),
        };
        out.push(SkillInfo {
            name,
            description,
            scope: scope.to_string(),
            path,
        });
    }
}

pub fn list_skills(local: bool, custom_dir: Option<&Path>) -> Result<Vec<SkillInfo>, String> {
    let mut out = Vec::new();
    if local || custom_dir.is_some() {
        let root = resolve_skills_root(local, custom_dir)?;
        let scope = if custom_dir.is_some() { "custom" } else { "local" };
        collect_skills_in_dir(&root, scope, &mut out);
    } else {
        let global = default_global_skills_dir();
        collect_skills_in_dir(&global, "global", &mut out);
        if let Ok(cwd) = env::current_dir() {
            let local_dir = cwd.join(".agents").join("skills");
            if local_dir != global && local_dir.is_dir() {
                collect_skills_in_dir(&local_dir, "local", &mut out);
            }
        }
    }
    out.sort_by(|a, b| a.scope.cmp(&b.scope).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

pub fn install_skill(
    target: &str,
    local: bool,
    custom_dir: Option<&Path>,
    remote_only: bool,
) -> Result<SkillInfo, String> {
    let root = resolve_skills_root(local, custom_dir)?;
    install_skill_in(&root, target, remote_only, if local { "local" } else if custom_dir.is_some() { "custom" } else { "global" })
}

pub fn install_skill_in(
    root: &Path,
    target: &str,
    remote_only: bool,
    scope: &str,
) -> Result<SkillInfo, String> {
    let clean = target.trim();
    if clean.is_empty() {
        return Err("Missing skill name, path, or repository target".to_string());
    }

    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let staging = root
        .join(".staging")
        .join(format!("skill-{}-{}", std::process::id(), elapsed.as_nanos()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    let res = (|| -> Result<SkillInfo, String> {
        let local_cand = Path::new(clean);
        let src_dir = if !remote_only && local_cand.join("SKILL.md").is_file() {
            local_cand.to_path_buf()
        } else if let Some(spec) = catalog::parse_direct_git_spec(clean, true) {
            let clone_dir = staging.join("repo");
            catalog::clone_git_repo(&spec.repo_url, spec.subpath.as_deref(), &clone_dir)?;
            locate_skill_in_clone(&clone_dir, spec.subpath.as_deref())?
        } else {
            let slug = validate_skill_name(clean)?;
            if !remote_only {
                if let Some(bundled) = find_local_bundled_skill_dir(&slug) {
                    bundled
                } else {
                    let sub = format!("skills/{}", slug);
                    let clone_dir = staging.join("repo");
                    catalog::clone_git_repo(DEFAULT_SKILL_REPO_URL, Some(&sub), &clone_dir)?;
                    locate_skill_in_clone(&clone_dir, Some(&sub))?
                }
            } else {
                let sub = format!("skills/{}", slug);
                let clone_dir = staging.join("repo");
                catalog::clone_git_repo(DEFAULT_SKILL_REPO_URL, Some(&sub), &clone_dir)?;
                locate_skill_in_clone(&clone_dir, Some(&sub))?
            }
        };

        let (skill_name, description) = parse_skill_frontmatter(&src_dir.join("SKILL.md"))?;
        let pkg_stage = staging.join("pkg");
        catalog::copy_dir_recursive_excluding(&src_dir, &pkg_stage, &[".kite-sdk"])?;

        let dest_dir = root.join(&skill_name);
        let backup_dir = staging.join("backup");
        if dest_dir.exists() {
            fs::rename(&dest_dir, &backup_dir).map_err(|e| e.to_string())?;
        }
        if let Err(err) = fs::rename(&pkg_stage, &dest_dir) {
            if backup_dir.exists() {
                let _ = fs::rename(&backup_dir, &dest_dir);
            }
            return Err(format!("Failed to install skill '{}': {}", skill_name, err));
        }

        Ok(SkillInfo {
            name: skill_name,
            description,
            scope: scope.to_string(),
            path: dest_dir,
        })
    })();

    let _ = fs::remove_dir_all(&staging);
    res
}

pub fn uninstall_skill(name: &str, local: bool, custom_dir: Option<&Path>) -> Result<PathBuf, String> {
    let root = resolve_skills_root(local, custom_dir)?;
    uninstall_skill_in(&root, name)
}

pub fn uninstall_skill_in(root: &Path, name: &str) -> Result<PathBuf, String> {
    let slug = validate_skill_name(name)?;
    let target = root.join(&slug);
    if !target.exists() {
        return Err(format!("Skill '{}' is not installed in {}", slug, root.display()));
    }
    fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_tmp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = env::temp_dir().join(format!("kite-skill-test-{}-{}-{}", tag, std::process::id(), nanos));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_validate_skill_name() {
        assert_eq!(validate_skill_name("kite-plugin").unwrap(), "kite-plugin");
        assert!(validate_skill_name("-bad").is_err());
        assert!(validate_skill_name("bad-").is_err());
        assert!(validate_skill_name("BadName").is_err());
        assert!(validate_skill_name("../escape").is_err());
    }

    #[test]
    fn test_install_list_and_uninstall_bundled_skill() {
        let root = unique_tmp_dir("install");
        let installed = install_skill_in(&root, "kite-plugin", false, "test").unwrap();
        assert_eq!(installed.name, "kite-plugin");
        assert!(installed.path.join("SKILL.md").is_file());
        assert!(installed.path.join("references/protocol-v2.md").is_file());
        assert!(installed.path.join("scripts/verify_plugin.py").is_file());
        assert!(!installed.description.is_empty());

        let mut found = Vec::new();
        collect_skills_in_dir(&root, "test", &mut found);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "kite-plugin");

        let removed = uninstall_skill_in(&root, "kite-plugin").unwrap();
        assert_eq!(removed, installed.path);
        assert!(!removed.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
