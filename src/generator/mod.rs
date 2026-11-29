//! Devcontainer file generation.

pub mod config;
pub mod templates;

use crate::app::GitignoreMode;
use config::Config;
use std::fs;
use std::path::Path;

/// Generate all devcontainer files for a new project.
pub fn generate(path: &Path, answers: &crate::app::Answers) -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from(answers.clone());

    let dc = path.join(".devcontainer");
    fs::create_dir_all(&dc)?;

    fs::write(dc.join("devcontainer.json"), templates::devcontainer_json(&config))?;
    fs::write(dc.join("Dockerfile"), templates::dockerfile(&config))?;
    fs::write(
        dc.join("install-ai-tools.sh"),
        templates::install_ai_tools(&config),
    )?;
    fs::write(dc.join("init-firewall.sh"), templates::init_firewall(&config))?;
    fs::write(dc.join("bashrc.sh"), templates::bashrc(&config))?;
    write_gitignore(path, answers.gitignore_mode, &config)?;

    make_executable(&dc.join("install-ai-tools.sh"))?;
    make_executable(&dc.join("init-firewall.sh"))?;

    Ok(())
}

/// Write, append to, or leave `.gitignore` according to `mode`.
fn write_gitignore(path: &Path, mode: GitignoreMode, config: &Config) -> std::io::Result<()> {
    let gi = path.join(".gitignore");
    match mode {
        GitignoreMode::Create | GitignoreMode::Overwrite => fs::write(&gi, templates::gitignore(config)),
        GitignoreMode::Append => {
            let existing = match fs::read_to_string(&gi) {
                Ok(s) => s,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(e),
            };
            match templates::gitignore_append(config, &existing) {
                Some(addition) => fs::write(&gi, existing + &addition),
                None => Ok(()),
            }
        }
        GitignoreMode::Skip => Ok(()),
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::config::{AiToolSet, Config, DatabaseSet, ExtraToolSet, GitignoreSet, LanguageSet};
    use super::templates;
    use crate::app::{Answers, GitignoreMode};
    use std::fs;
    use std::path::PathBuf;

    /// Fresh, empty temp dir unique to this test.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("newt-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn answers(mode: GitignoreMode) -> Answers {
        Answers {
            project_name: "test-project".into(),
            languages: vec!["Rust"],
            gitignore: vec![".env", "*.log", "target/"],
            gitignore_mode: mode,
            ..Default::default()
        }
    }

    fn generate_with(name: &str, existing: Option<&str>, mode: GitignoreMode) -> String {
        let dir = temp_dir(name);
        if let Some(text) = existing {
            fs::write(dir.join(".gitignore"), text).unwrap();
        }
        super::generate(&dir, &answers(mode)).unwrap();
        assert!(dir.join(".devcontainer/Dockerfile").exists());
        let out = fs::read_to_string(dir.join(".gitignore")).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        out
    }

    fn test_config() -> Config {
        Config {
            project_name: "test-project".into(),
            languages: LanguageSet {
                rust: true,
                python: true,
                node_bun: false,
                go: false,
                ruby: false,
                java_jvm: false,
                swift: false,
                nim: false,
                ubuntu_version: None,
            },
            databases: DatabaseSet {
                postgresql: true,
                ..Default::default()
            },
            ai_tools: AiToolSet {
                claude_code: true,
                ..Default::default()
            },
            extra_tools: ExtraToolSet {
                ripgrep: true,
                ..Default::default()
            },
            gitignore: GitignoreSet {
                env: true,
                target: true,
                ..Default::default()
            },
        }
    }

    #[test]
    fn test_devcontainer_json_has_name() {
        let config = test_config();
        let json = templates::devcontainer_json(&config);
        assert!(json.contains(r#""name": "test-project""#));
    }

    #[test]
    fn test_dockerfile_has_apt_packages() {
        let config = test_config();
        let dockerfile = templates::dockerfile(&config);
        assert!(dockerfile.contains("ripgrep"));
        assert!(dockerfile.contains("libpq-dev"));
    }

    #[test]
    fn test_install_ai_tools_has_claude() {
        let config = test_config();
        let script = templates::install_ai_tools(&config);
        assert!(script.contains("claude"));
        assert!(script.contains("claude.ai/install.sh"));
    }

    #[test]
    fn test_gitignore_has_rust_target() {
        let config = test_config();
        let gitignore = templates::gitignore(&config);
        assert!(gitignore.contains("target/"));
    }

    #[test]
    fn test_generate_create_writes_gitignore() {
        let out = generate_with("create", None, GitignoreMode::Create);
        assert!(out.contains("target/"));
        assert!(out.contains(".env"));
    }

    #[test]
    fn test_generate_overwrite_replaces_gitignore() {
        let out = generate_with("overwrite", Some("custom-thing/\n"), GitignoreMode::Overwrite);
        assert!(!out.contains("custom-thing/"));
        assert!(out.contains("target/"));
    }

    #[test]
    fn test_generate_append_adds_only_missing() {
        let existing = "# mine\ncustom-thing/\n.env\n";
        let out = generate_with("append", Some(existing), GitignoreMode::Append);
        assert!(out.starts_with(existing));
        let added = &out[existing.len()..];
        assert!(added.starts_with("\n# Added by newt\n"));
        assert!(added.contains("target/"));
        assert!(added.contains("*.log"));
        assert!(!added.contains(".env\n"), "already-present entry duplicated: {added:?}");
    }

    #[test]
    fn test_generate_append_handles_missing_trailing_newline() {
        let out = generate_with("append-nonl", Some("custom-thing/"), GitignoreMode::Append);
        assert!(out.starts_with("custom-thing/\n\n# Added by newt\n"));
    }

    #[test]
    fn test_generate_append_noop_when_all_present() {
        let config = super::Config::from(answers(GitignoreMode::Append));
        let full = templates::gitignore(&config);
        let out = generate_with("append-noop", Some(&full), GitignoreMode::Append);
        assert_eq!(out, full);
    }

    #[test]
    fn test_generate_skip_leaves_gitignore_untouched() {
        let existing = "custom-thing/";
        let out = generate_with("skip", Some(existing), GitignoreMode::Skip);
        assert_eq!(out, existing);
    }

    #[test]
    fn test_generate_append_treats_slash_variants_as_present() {
        // `cargo new` writes `/target`; don't append a redundant `target/`.
        let existing = "/target\n.env/\n";
        let out = generate_with("append-slash", Some(existing), GitignoreMode::Append);
        let added = &out[existing.len()..];
        assert!(!added.contains("target"), "redundant target appended: {added:?}");
        assert!(!added.contains(".env\n"), "redundant .env appended: {added:?}");
        assert!(added.contains("*.log"));
    }

    fn config_with(f: impl FnOnce(&mut Config)) -> Config {
        let mut config = test_config();
        f(&mut config);
        config
    }

    #[test]
    fn test_devcontainer_json_escapes_project_name() {
        let config = config_with(|c| c.project_name = r#"we"ird\name"#.into());
        let json = templates::devcontainer_json(&config);
        assert!(json.contains(r#""name": "we\"ird\\name""#), "{json}");
    }

    #[test]
    fn test_bat_gets_symlink() {
        let config = config_with(|c| c.extra_tools.bat = true);
        assert!(templates::dockerfile(&config).contains("ln -s $(which batcat) /usr/local/bin/bat"));
    }

    #[test]
    fn test_watchexec_does_not_need_cargo() {
        let config = config_with(|c| {
            c.languages.rust = false;
            c.extra_tools.watchexec = true;
        });
        let dockerfile = templates::dockerfile(&config);
        assert!(dockerfile.contains("watchexec-cli"));
        assert!(!dockerfile.contains("cargo binstall"), "needs cargo: {dockerfile}");
    }

    #[test]
    fn test_go_install_uses_first_version_line_and_arch() {
        let config = config_with(|c| c.languages.go = true);
        let dockerfile = templates::dockerfile(&config);
        assert!(dockerfile.contains("| head -n1"));
        assert!(dockerfile.contains("dpkg --print-architecture"));
        assert!(!dockerfile.contains("linux-amd64"));
    }

    #[test]
    fn test_ruby_puts_rbenv_on_path() {
        let config = config_with(|c| c.languages.ruby = true);
        let dockerfile = templates::dockerfile(&config);
        assert!(dockerfile.contains(r#"export PATH="$HOME/.rbenv/bin:$PATH""#));
        assert!(dockerfile.contains("libyaml-dev"));
        assert!(templates::bashrc(&config).contains(r#"export PATH="$HOME/.rbenv/bin:$PATH""#));
    }

    #[test]
    fn test_evanflow_only_with_claude_code() {
        let with = templates::install_ai_tools(&test_config());
        assert!(with.contains("evanflow"));
        let without = templates::install_ai_tools(&config_with(|c| c.ai_tools.claude_code = false));
        assert!(!without.contains("evanflow"));
        assert!(!without.contains("claude "));
    }

    #[test]
    fn test_copilot_check_is_a_real_command() {
        let config = config_with(|c| c.ai_tools.copilot = true);
        let script = templates::install_ai_tools(&config);
        assert!(script.contains("gh extension list | grep -q gh-copilot"));
        assert!(script.contains(r#"if eval "$check_cmd""#));
    }

    #[test]
    fn test_firewall_allows_go_ruby_java_registries() {
        let config = config_with(|c| {
            c.languages.go = true;
            c.languages.ruby = true;
            c.languages.java_jvm = true;
        });
        let fw = templates::init_firewall(&config);
        for host in ["proxy.golang.org", "sum.golang.org", "rubygems.org", "repo1.maven.org"] {
            assert!(fw.contains(host), "missing {host}");
        }
    }

    #[test]
    fn test_mongodb_installs_mongosh() {
        let config = config_with(|c| c.databases.mongodb = true);
        let dockerfile = templates::dockerfile(&config);
        assert!(dockerfile.contains("repo.mongodb.org/apt/ubuntu"));
        assert!(dockerfile.contains("mongodb-mongosh mongodb-database-tools"));
        assert!(dockerfile.contains("    gnupg"));
        // The repo step must come after the base apt install that provides gpg.
        assert!(dockerfile.find("    gnupg").unwrap() < dockerfile.find("gpg --dearmor").unwrap());
        assert!(!templates::dockerfile(&test_config()).contains("mongodb"));
    }
}
