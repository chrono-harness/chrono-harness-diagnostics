//! The host adapters cover the registered tool setup, native check handoff and release program.
//! The shell reader checks the observed commands, platform cases and selected control dependencies.
//! The release YAML reader supplies typed fields; Actions executes job dependencies.
#![allow(unexpected_cfgs)]
#[cfg(not(verus_keep_ghost))]
use chrono_diagnostics::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

mod roadmap_lock {
    use super::*;

    verus! {
    #[derive(Clone, Copy)]
    pub enum RoadmapAction { Checkout, GithubScript, HostRelease }

    pub fn roadmap_action(action: RoadmapAction, owner_id: u64, repo_id: u64) -> (accepted: bool)
        ensures accepted == match action {
            RoadmapAction::Checkout => owner_id == 44036562 && repo_id == 197814629,
            RoadmapAction::GithubScript => owner_id == 44036562 && repo_id == 205262760,
            RoadmapAction::HostRelease => owner_id == 359866493 && repo_id == 1467658410,
        },
    {
        match action {
            RoadmapAction::Checkout => owner_id == 44036562 && repo_id == 197814629,
            RoadmapAction::GithubScript => owner_id == 44036562 && repo_id == 205262760,
            RoadmapAction::HostRelease => owner_id == 359866493 && repo_id == 1467658410,
        }
    }
    }
}
use roadmap_lock::{RoadmapAction, roadmap_action};

verus! {
pub enum Manager { Existing, Platform, Unavailable }
pub fn manager(available: bool, hosted: bool) -> (action: Manager)
    ensures available ==> action == Manager::Existing,
        !available && hosted ==> action == Manager::Platform,
        !available && !hosted ==> action == Manager::Unavailable,
{
    if available { Manager::Existing } else if hosted { Manager::Platform } else { Manager::Unavailable }
}

/// These are the consecutive commands rendered into source.steps[2].run.
/// The shell is required to start with errexit; a failed command ends the job.
#[derive(Clone, Copy)]
pub enum Stage { Prepare, CheckTag }
pub fn source_steps() -> (steps: Vec<Stage>)
    ensures steps@ == seq![Stage::Prepare, Stage::CheckTag],
{
    let mut steps = Vec::new();
    steps.push(Stage::Prepare);
    steps.push(Stage::CheckTag);
    steps
}

/// GitHub applies its default success condition to a required predecessor.
pub fn requires_success(needs_id: &String, predecessor: &String, explicit_if: bool, allow_failure: bool) -> (accepted: bool)
    ensures accepted == (needs_id@ == predecessor@ && !explicit_if && !allow_failure),
{ *needs_id == *predecessor && !explicit_if && !allow_failure }

/// A mise setup installs tools first and refreshes the rules only when selected.
pub fn setup_sequence(commands: &[String], instructions: bool) -> (accepted: bool)
    ensures accepted == (commands.len() == (if instructions { 2usize } else { 1usize })
        && commands@[0]@ == "sh .chrono-harness/install-tools.sh"@
        && (!instructions || commands@[1]@ == "mise exec -- chrono-instructions sync-rules --host-root ."@)),
{
    if commands.len() != (if instructions { 2usize } else { 1usize }) { return false; }
    commands[0] == "sh .chrono-harness/install-tools.sh".to_string() && (!instructions
        || commands[1] == "mise exec -- chrono-instructions sync-rules --host-root .".to_string())
}

/// The public command gives the native driver the script name, Bash version,
/// host recipe and the caller's argument vector.
pub fn component_check_command(argv: &[String]) -> (accepted: bool)
    ensures accepted == (argv.len() == 7
        && argv@[0]@ == "exec"@ && argv@[1]@ == "\".chrono-harness/ci/seeds/$asset\""@
        && argv@[2]@ == "component-check-v1"@ && argv@[3]@ == "\"$0\""@
        && argv@[4]@ == "\"${BASH_VERSINFO[0]}\""@
        && argv@[5]@ == ".chrono-harness/ci/native-check.json"@ && argv@[6]@ == "\"$@\""@),
{
    argv.len() == 7 && argv[0] == "exec".to_string()
        && argv[1] == "\".chrono-harness/ci/seeds/$asset\"".to_string()
        && argv[2] == "component-check-v1".to_string() && argv[3] == "\"$0\"".to_string()
        && argv[4] == "\"${BASH_VERSINFO[0]}\"".to_string()
        && argv[5] == ".chrono-harness/ci/native-check.json".to_string()
        && argv[6] == "\"$@\"".to_string()
}

pub fn check_entrypoint() -> (s: &'static str) { include_str!("../../check.sh") }
pub fn component_recipe() -> (s: &'static str) { include_str!("native-check.json") }

pub fn mise_manifest() -> (s: &'static str) {
    include_str!("../../.config/mise/conf.d/chrono-harness.toml")
}

/// The template renders these same rows into both mise platform tables.
pub fn installed_asset(linux: bool) -> (fields: (&'static str, usize))
    ensures linux ==> fields.0@ == "linux-x86_64"@ && fields.1 == 1,
        !linux ==> fields.0@ == "macos-aarch64"@ && fields.1 == 2,
{
    if linux {
        ("linux-x86_64", 1)
    } else {
        ("macos-aarch64", 2)
    }
}

/// mise reports file/key presence and applies the selected Rust-regex expression.
#[derive(Clone, Copy)]
pub enum InstalledValue { Pin, Use, Reject }

pub fn installed_value(present: bool, matches: bool) -> (action: InstalledValue)
    ensures !present ==> action == InstalledValue::Pin,
        present && matches ==> action == InstalledValue::Use,
        present && !matches ==> action == InstalledValue::Reject,
{
    if !present { InstalledValue::Pin } else if matches { InstalledValue::Use }
    else { InstalledValue::Reject }
}

pub fn installed_pattern(is_version: bool) -> (pattern: &'static str)
    ensures is_version ==> pattern@ == "^[0-9]+[.][0-9]+[.][0-9]+(-[A-Za-z0-9-]+([.][A-Za-z0-9-]+)*)?$"@,
        !is_version ==> pattern@ == "^sha256:[a-f0-9]{64}$"@,
{
    if is_version { "^[0-9]+[.][0-9]+[.][0-9]+(-[A-Za-z0-9-]+([.][A-Za-z0-9-]+)*)?$" } else { "^sha256:[a-f0-9]{64}$" }
}

pub fn selected_mise_manifest() -> (s: &'static str) {
    include_str!("../../.config/mise/conf.d/selected-chrono-harness.toml")
}

pub fn tool_installer() -> (s: &'static str) { concat!(include_str!("../install-tools.sh"), "\0", include_str!("../installer/request.json")) }

pub fn installer_digest_matches(digest: &String) -> (accepted: bool)
    ensures accepted == (digest@ == "d45701f59b99929d78a9fd1d3a3d2c0b5a6bcb8814ad64a5344e81b63ce9d561"@),
{
    *digest == "d45701f59b99929d78a9fd1d3a3d2c0b5a6bcb8814ad64a5344e81b63ce9d561".to_string()
}

pub fn installer() -> (s: &'static str) { include_str!("install.sh") }
pub fn workflow() -> (s: &'static str) { include_str!("../../.github/workflows/release.yml") }

pub fn deployed_roadmap() -> (&'static str, &'static str) {
    (include_str!("../../.github/roadmap.cjs"), include_str!("../../.github/workflows/issue-roadmap.yml"))
}

pub fn deployed_roadmap_lock() -> &'static str {
    include_str!("../../.github/workflows/actions.lock")
}

/// The native caller hashes the actual UTF-8 bytes embedded above.
pub fn roadmap_matches(script: &String, workflow: &String) -> (accepted: bool)
    ensures accepted == (script@ == "42758eb3b762093ec764d7c1b83e5c3d67122eee1379e4d9838839557ac6345b"@ && workflow@ == "e7f323fad88a107482a042b70cc26ac3f18a1472cd0f086b0b8277b5067f412e"@),
{
    *script == "42758eb3b762093ec764d7c1b83e5c3d67122eee1379e4d9838839557ac6345b".to_string() && *workflow == "e7f323fad88a107482a042b70cc26ac3f18a1472cd0f086b0b8277b5067f412e".to_string()
}
}

#[cfg(not(verus_keep_ghost))]
mod native {
    use super::*;
    use serde_yaml::Value;

    #[test]
    fn deployed_tool_installer_matches_the_selected_template() {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(tool_installer().as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert!(
            installer_digest_matches(&digest),
            "the launcher or its request differs from the selected host installation"
        );
    }

    fn when_selected(condition: &str, installed: &str, pinned: &str) -> String {
        format!("{{% if {condition} %}}{installed}{{% else %}}{pinned}{{% endif %}}")
    }

    // Reconstruct the actions of the host's actual mise expressions for every
    // outcome of its built-in file, TOML lookup and regex operations.
    fn installed_field_expression(is_version: bool, command: &str, index: usize) -> String {
        let (value, lookup, field) = if is_version {
            ("version", format!(r#"data["{command}"][0]"#), "version")
        } else {
            (
                "hash",
                format!(r#"read_toml(path=vars.chrono_selection)["{command}"][{index}]"#),
                "checksum",
            )
        };
        let action = |present, matches| match installed_value(present, matches) {
            InstalledValue::Pin if is_version => String::new(),
            InstalledValue::Pin => r#"{{ PLATFORM["checksum"] }}"#.to_owned(),
            InstalledValue::Use => format!("{{{{ {value} }}}}"),
            InstalledValue::Reject => {
                format!(r#"{{{{ throw(message="Invalid installed release {field}") }}}}"#)
            }
        };
        let assign = format!("{{% set {value} = {lookup} %}}");
        let pattern = installed_pattern(is_version);
        let check = format!(r#"{{% if {value} is matching(pat="{pattern}") %}}"#);
        let yes = action(true, true);
        let no = action(true, false);
        let fallback = action(false, false);
        let end = "{% endif %}";
        let otherwise = "{% else %}";
        let inner = format!("{assign}{check}{yes}{otherwise}{no}{end}");
        if is_version {
            let file = "{% if vars.chrono_selection is exists %}{% set data = read_toml(path=vars.chrono_selection) %}{% endif %}";
            let has = format!(r#"{{% if data is defined and "{command}" in data %}}"#);
            format!("{file}{has}{inner}{end}{fallback}")
        } else {
            when_selected("SELECTED", &inner, &fallback)
        }
    }

    #[test]
    fn installed_assets_use_the_verified_platforms() {
        let document: toml::Value = toml::from_str(selected_mise_manifest()).unwrap();
        assert_eq!(
            document["vars"]["chrono_selection"].as_str(),
            Some("{{ config_root }}/.chrono-harness/state/tool-selection/versions.toml")
        );
        assert_eq!(
            document["vars"]["chrono_pins"].as_str(),
            Some("{{ config_root }}/.config/mise/conf.d/chrono-harness.toml")
        );
        let entries = document["tools"].as_table().unwrap();
        assert_eq!(entries.len(), 21);
        for (key, tool) in entries {
            let command = key.strip_prefix("http:").unwrap();
            let repository = match command {
                "chrono-cache" => "chrono-harness/chrono-harness-cache",
                "chrono-ci" => "chrono-harness/chrono-harness-ci",
                "chrono-diagnostics" => "chrono-harness/chrono-harness-diagnostics",
                "chrono-distribution" => "chrono-harness/chrono-harness-distribution",
                "chrono-harness" => "chrono-harness/chrono-harness-runner",
                "chrono-host-bootstrap" => "chrono-harness/chrono-harness-host-bootstrap",
                "chrono-host-release" => "chrono-harness/chrono-harness-host-release",
                "chrono-inputs" => "chrono-harness/chrono-harness-inputs",
                "chrono-instructions" => "chrono-harness/chrono-harness-instructions",
                "chrono-judge-ci" => "chrono-harness/chrono-harness-judge-ci",
                "chrono-judge-cost" => "chrono-harness/chrono-harness-judge-cost",
                "chrono-judge-filemap" => "chrono-harness/chrono-harness-judge-filemap",
                "chrono-judge-mixed" => "chrono-harness/chrono-harness-judge-mixed",
                "chrono-judge-projects" => "chrono-harness/chrono-harness-judge-projects",
                "chrono-judge-registration" => "chrono-harness/chrono-harness-judge-registration",
                "chrono-judge-routes" => "chrono-harness/chrono-harness-judge-routes",
                "chrono-judge-workflow" => "chrono-harness/chrono-harness-judge-workflow",
                "chrono-pr" => "chrono-harness/chrono-harness-pr",
                "chrono-test-git" => "chrono-harness/chrono-harness-test-git",
                "chrono-test-git-profile" => "chrono-harness/chrono-harness-test-git",
                "chrono-worktree" => "chrono-harness/chrono-harness-worktree",
                _ => panic!("unexpected selected tool {command}"),
            };
            let variable = format!("selected_{}", command.replace('-', "_"));
            assert_eq!(
                document["vars"][&variable].as_str(),
                Some(installed_field_expression(true, command, 0).as_str())
            );
            let selected = format!("vars.{variable}");
            let value = format!("{{{{ {selected} }}}}");
            let pin_tool =
                format!(r#"read_toml(path=vars.chrono_pins)["tools"]["http:{command}"]"#);
            let pinned_version = format!(r#"{{{{ {pin_tool}["version"] }}}}"#);
            let version = when_selected(&selected, &value, &pinned_version);
            assert_eq!(tool["version"].as_str(), Some(version.as_str()));
            let platforms = tool["platforms"].as_table().unwrap();
            assert_eq!(platforms.len(), 2);
            for (name, linux) in [("linux-x64", true), ("macos-arm64", false)] {
                let (suffix, index) = installed_asset(linux);
                let pin = format!(r#"{pin_tool}["platforms"]["{name}"]"#);
                let asset = format!(
                    "https://github.com/{repository}/releases/download/v{value}/{command}-{suffix}"
                );
                let pinned_url = format!(r#"{{{{ {pin}["url"] }}}}"#);
                let url = when_selected(&selected, &asset, &pinned_url);
                let checksum = installed_field_expression(false, command, index)
                    .replace("SELECTED", &selected)
                    .replace("PLATFORM", &pin);
                assert_eq!(platforms[name]["url"].as_str(), Some(url.as_str()));
                assert_eq!(
                    platforms[name]["checksum"].as_str(),
                    Some(checksum.as_str())
                );
            }
        }
    }

    fn roadmap_digest(source: &str) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(source.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn commit_oid(sha: &str) -> bool {
        sha.len() == 40
            && sha
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && !sha.bytes().all(|b| b == b'0')
    }

    fn pinned_release_verifier(workflow: &str) -> Option<String> {
        let prefix = "        uses: chrono-harness/chrono-harness-host-release@";
        let mut used = None;
        let mut projected = String::with_capacity(workflow.len());
        for line in workflow.split_inclusive('\n') {
            let Some(reference) = line.strip_prefix(prefix) else {
                projected.push_str(line);
                continue;
            };
            let sha = reference.strip_suffix('\n')?;
            if !commit_oid(sha) || used.is_some_and(|other| other != sha) {
                return None;
            }
            used = Some(sha);
            projected.push_str(prefix);
            projected.push_str("PINNED\n");
        }
        used.map(|_| projected)
    }

    #[test]
    fn release_verifier_requires_one_pinned_revision() {
        let (_, workflow) = deployed_roadmap();
        let prefix = "        uses: chrono-harness/chrono-harness-host-release@";
        let original = workflow
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap();
        let alternative = if original.starts_with('a') {
            "b".repeat(40)
        } else {
            "a".repeat(40)
        };
        let fixed = workflow.replace(original, &"c".repeat(40));
        let all = workflow.replace(original, &alternative);
        assert_eq!(
            pinned_release_verifier(&fixed),
            pinned_release_verifier(&all)
        );
        let one = fixed.replacen(&"c".repeat(40), &alternative, 1);
        assert!(pinned_release_verifier(&one).is_none());
        assert!(pinned_release_verifier(&workflow.replace(original, "stable")).is_none());
    }

    fn locked_roadmap_reference<'a>(
        lock: &'a Value,
        workflow: &'a [Value],
        action: RoadmapAction,
    ) -> Option<(&'a str, &'a str)> {
        let repository = match action {
            RoadmapAction::Checkout => "actions/checkout",
            RoadmapAction::GithubScript => "actions/github-script",
            RoadmapAction::HostRelease => "chrono-harness/chrono-harness-host-release",
        };
        let mut matched = None;
        for item in workflow {
            let name = item.as_str()?;
            let (source, reference) = name.split_once('@')?;
            if !source.eq_ignore_ascii_case(repository) {
                continue;
            }
            if source != repository || matched.is_some() {
                return None;
            }
            let entry = lock["dependencies"].get(name)?;
            let sha = entry["commit"].as_str()?.strip_prefix("sha1-")?;
            if reference.is_empty()
                || !reference
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
                || (if commit_oid(reference) {
                    reference != sha
                } else {
                    entry["ref"].as_str() != Some(reference)
                })
                || entry
                    .get("hostname")
                    .is_some_and(|v| v.as_str() != Some("github.com"))
                || !commit_oid(sha)
                || !roadmap_action(
                    action,
                    entry["owner_id"].as_u64()?,
                    entry["repo_id"].as_u64()?,
                )
            {
                return None;
            }
            matched = Some((name, sha));
        }
        matched
    }

    fn roadmap_structure(workflow: &str, lock: &str) -> Option<String> {
        let lock: Value = serde_yaml::from_str(lock).ok()?;
        if lock["version"].as_str()? != "v0.0.3" {
            return None;
        }
        let mapping = lock["workflows"][".github/workflows/issue-roadmap.yml"].as_sequence()?;
        let (checkout, _) = locked_roadmap_reference(&lock, mapping, RoadmapAction::Checkout)?;
        let (github_script, _) =
            locked_roadmap_reference(&lock, mapping, RoadmapAction::GithubScript)?;
        let (release, sha) = locked_roadmap_reference(&lock, mapping, RoadmapAction::HostRelease)?;
        let mut projected = String::with_capacity(workflow.len());
        for line in workflow.split_inclusive('\n') {
            if let Some(value) = line.strip_prefix("      - uses: ") {
                let repository = match value.strip_suffix('\n')? {
                    v if v == checkout => "actions/checkout",
                    v if v == github_script => "actions/github-script",
                    _ => return None,
                };
                projected.push_str("      - uses: ");
                projected.push_str(repository);
                projected.push_str("@LOCKED\n");
            } else if let Some(value) = line.strip_prefix("        uses: ") {
                if value.strip_suffix('\n')? != release {
                    return None;
                }
                projected.push_str("        uses: chrono-harness/chrono-harness-host-release@");
                projected.push_str(sha);
                projected.push('\n');
            } else {
                projected.push_str(line);
            }
        }
        pinned_release_verifier(&projected)
    }

    #[test]
    fn locked_roadmap_rejects_changes_to_its_deployment_contract() {
        let (script, workflow) = deployed_roadmap();
        let script_hash = roadmap_digest(script);
        let lock = deployed_roadmap_lock();
        let accepted = |candidate: &str, lock: &str| {
            roadmap_structure(candidate, lock)
                .is_some_and(|structure| roadmap_matches(&script_hash, &roadmap_digest(&structure)))
        };
        for (expected, changed) in [
            ("actions/checkout@", "other/checkout@"),
            ("contents: read", "contents: write"),
            ("    steps:\n", "    steps:\n      - run: echo extra\n"),
            ("releaseIssue(github, context)", "other(github, context)"),
        ] {
            let edit = workflow.replacen(expected, changed, 1);
            assert_ne!(edit, workflow);
            assert!(!accepted(&edit, lock));
        }
        for expected in [
            ".github/workflows/issue-roadmap.yml",
            "197814629",
            "205262760",
            "1467658410",
        ] {
            let edit = lock.replace(expected, "absent");
            assert_ne!(edit, lock);
            assert!(!accepted(workflow, &edit));
        }
        assert!(!accepted(workflow, ""));
    }

    #[test]
    fn deployed_roadmap_matches_the_selected_template() {
        let (script, workflow) = deployed_roadmap();
        let script_hash = roadmap_digest(script);
        let structure = roadmap_structure(workflow, deployed_roadmap_lock())
            .expect("the roadmap action references must belong to their GitHub workflow lock");
        let workflow_hash = roadmap_digest(&structure);
        assert!(
            roadmap_matches(&script_hash, &workflow_hash),
            "roadmap.cjs or issue-roadmap.yml differs from the selected template"
        );
        assert!(!roadmap_matches(&String::new(), &workflow_hash));
        assert!(!roadmap_matches(&script_hash, &String::new()));
    }

    fn text<'a>(node: tree_sitter::Node<'_>, source: &'a str) -> &'a str {
        node.utf8_text(source.as_bytes()).unwrap()
    }

    #[derive(Default)]
    struct InstallEvidence {
        calls: Vec<(String, String)>,
        decisions: Vec<(String, String)>,
        guards: Vec<String>,
        branches: Vec<(String, String)>,
        assignments: Vec<String>,
        redirects: Vec<String>,
        logic: Vec<String>,
        scopes: Vec<String>,
    }

    fn shell_tree(source: &str) -> Option<tree_sitter::Tree> {
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_bash::LANGUAGE.into())
            .unwrap();
        parser
            .parse(source, None)
            .filter(|tree| !tree.root_node().has_error())
    }

    fn observe(node: tree_sitter::Node<'_>, src: &str, arm: &str, e: &mut InstallEvidence) {
        if matches!(
            node.kind(),
            "if_statement" | "else_clause" | "for_statement" | "do_group"
        ) {
            let mut cursor = node.walk();
            e.scopes.push(
                node.named_children(&mut cursor)
                    .filter(|child| child.kind() != "comment")
                    .map(|child| child.kind())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        let mut context = arm;
        let child = |i| text(node.named_child(i).unwrap(), src);
        match node.kind() {
            "case_item" => {
                context = child(0);
                if context.starts_with("manager-")
                    || context.starts_with("platform-")
                    || context.starts_with("chrono-")
                    || context == "*"
                {
                    let mut cursor = node.walk();
                    let values: Vec<_> = node
                        .named_children(&mut cursor)
                        .filter(|c| c.kind() == "variable_assignment")
                        .map(|c| text(c, src))
                        .collect();
                    e.decisions.push((context.to_owned(), values.join(" ")));
                }
            }
            "command" => e.calls.push((arm.to_owned(), text(node, src).to_owned())),
            "test_command" => e.guards.push(text(node, src).to_owned()),
            "variable_assignment"
                if !arm.starts_with("manager-") && !arm.starts_with("platform-") && arm != "*" =>
            {
                e.assignments.push(text(node, src).to_owned())
            }
            "file_redirect" => e.redirects.push(text(node, src).to_owned()),
            "if_statement" | "case_statement" | "for_statement" | "function_definition" => e
                .branches
                .push((node.kind().to_owned(), child(0).to_owned())),
            "list" | "pipeline" | "negated_command" | "subshell" | "declaration_command" => {
                e.logic.push(text(node, src).to_owned())
            }
            // Backgrounding or falling through to another case arm changes dispatch.
            "&" | ";&" | ";;&" | "while_statement" | "elif_clause" => {
                e.logic.push(node.kind().to_owned())
            }
            _ => {}
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            observe(child, src, context, e);
        }
    }

    #[test]
    fn public_check_forwards_to_the_driver_with_the_diagnostics_recipe() {
        let source = check_entrypoint();
        let tree = shell_tree(source).unwrap();
        let root = tree.root_node();
        let mut cursor = root.walk();
        let handoff = root.named_children(&mut cursor).last().unwrap();
        assert_eq!(handoff.kind(), "command");
        let mut cursor = handoff.walk();
        let argv: Vec<_> = handoff
            .named_children(&mut cursor)
            .map(|node| source[node.byte_range()].to_owned())
            .collect();
        assert!(component_check_command(&argv));
        assert!(!component_check_command(&argv[..argv.len() - 1]));

        let recipe: serde_json::Value = serde_json::from_str(component_recipe()).unwrap();
        assert_eq!(recipe["product"], "crates/diagnostics/Cargo.toml");
        assert_eq!(recipe["tests"], "crates/diagnostics-tests/Cargo.toml");
        assert_eq!(
            recipe["sources"],
            serde_json::json!([
                "src/verified_error.rs",
                "src/error.rs",
                "src/verified_rolling.rs",
                "src/rolling.rs",
                "src/verified_runtime.rs",
                "src/runtime.rs",
                "src/trace_events.rs"
            ])
        );
    }

    fn setup_matches(source: &str, instructions: bool) -> bool {
        let Ok(doc) = source.parse::<toml::Table>() else {
            return false;
        };
        let instruction_tool = doc
            .get("tools")
            .and_then(toml::Value::as_table)
            .is_some_and(|tools| tools.contains_key("http:chrono-instructions"));
        let Some(setup) = doc
            .get("tasks")
            .and_then(|tasks| tasks.get("harness-setup"))
            .and_then(toml::Value::as_table)
        else {
            return false;
        };
        if instruction_tool != instructions
            || setup.keys().any(|key| key != "run" && key != "description")
        {
            return false;
        }
        let commands: Vec<String> = match setup.get("run") {
            Some(toml::Value::String(one)) => vec![one.clone()],
            Some(toml::Value::Array(steps)) => {
                let Some(all) = steps
                    .iter()
                    .map(|value| value.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
                else {
                    return false;
                };
                all
            }
            _ => return false,
        };
        setup_sequence(&commands, instructions)
    }

    #[test]
    fn every_installed_organization_tool_can_follow_the_selected_channel() {
        use std::collections::BTreeSet;

        let manifest = mise_manifest().parse::<toml::Table>().unwrap();
        let expected: BTreeSet<_> = manifest["tools"]
            .as_table()
            .unwrap()
            .keys()
            .filter_map(|name| name.strip_prefix("http:chrono-"))
            .collect();
        let request: serde_json::Value =
            serde_json::from_str(include_str!("../installer/request.json")).unwrap();
        let tools = request["tools"].as_array().unwrap();
        let mut selected = BTreeSet::new();
        for tool in tools {
            let command = tool["command"].as_str().unwrap();
            assert!(
                selected.insert(command.strip_prefix("chrono-").unwrap()),
                "{command}"
            );
        }
        assert_eq!(selected, expected);

        let projection = selected_mise_manifest().parse::<toml::Table>().unwrap();
        let projected: BTreeSet<_> = projection["tools"]
            .as_table()
            .unwrap()
            .iter()
            .map(|(key, tool)| {
                let command = tool["bin"].as_str().unwrap();
                assert_eq!(key.strip_prefix("http:"), Some(command));
                command.strip_prefix("chrono-").unwrap()
            })
            .collect();
        assert_eq!(projected, expected);
    }

    #[test]
    fn mise_installs_the_selected_tools_before_refreshing_instructions() {
        let original = mise_manifest();
        let selected = true;
        assert!(setup_matches(original, selected));
        assert!(!setup_matches(
            &original.replace(
                "sh .chrono-harness/install-tools.sh",
                "sh .chrono-harness/install-tools.sh --dry-run"
            ),
            selected
        ));
        assert!(!setup_matches(
            &original.replace(
                "[tasks.harness-setup]",
                "[tasks.harness-setup]\ndepends = ['other']"
            ),
            selected
        ));
        let install_only =
            "[tools]\n[tasks.harness-setup]\nrun = 'sh .chrono-harness/install-tools.sh'";
        assert!(setup_matches(install_only, false));
        assert!(!setup_matches(install_only, true));
        let reverse = "[tools.'http:chrono-instructions']\n[tasks.harness-setup]\nrun=['mise exec -- chrono-instructions sync-rules --host-root .','sh .chrono-harness/install-tools.sh']";
        assert!(!setup_matches(reverse, true));
        let extra = "[tools]\n[tasks.harness-setup]\nrun = ['sh .chrono-harness/install-tools.sh', 'another-command']";
        assert!(!setup_matches(extra, false));
    }

    fn bootstrap_matches(src: &str) -> bool {
        let Some(tree) = shell_tree(src) else {
            return false;
        };
        let mut e = InstallEvidence::default();
        observe(tree.root_node(), src, "main", &mut e);
        let mut expected = Vec::new();
        for available in [false, true] {
            for hosted in [false, true] {
                let action = match manager(available, hosted) {
                    Manager::Existing => "existing",
                    Manager::Platform => "platform",
                    Manager::Unavailable => "unavailable",
                };
                expected.push((
                    format!("manager-{}{}", u8::from(available), u8::from(hosted)),
                    format!("choice={action}"),
                ));
            }
        }
        expected.extend([
            ("platform-Darwin/arm64".into(),"choice=macos-arm64 digest=87b2bd5a1b88a612ee8856df23499404b115870b5a8a8e008763c7cd51c8d412".into()),
            ("platform-Linux/x86_64".into(),"choice=linux-x64 digest=9c12c24f5eac6b6357e5265e2629166cc3005459037f5d747680a99e375ff2ab".into()),
            ("*".into(),"choice=unsupported".into()),
        ]);
        let fixed_components = [
            ("chrono-harness", "CHRONO_CI_HARNESS_EXECUTABLE"),
            ("chrono-worktree", "CHRONO_CI_WORKTREE_EXECUTABLE"),
            ("chrono-diagnostics", "CHRONO_CI_DIAGNOSTICS_EXECUTABLE"),
            ("chrono-judge-ci", "CHRONO_CI_JUDGE_CI_EXECUTABLE"),
            ("chrono-judge-routes", "CHRONO_CI_JUDGE_ROUTES_EXECUTABLE"),
            (
                "chrono-judge-registration",
                "CHRONO_CI_JUDGE_REGISTRATION_EXECUTABLE",
            ),
            (
                "chrono-judge-projects",
                "CHRONO_CI_JUDGE_PROJECTS_EXECUTABLE",
            ),
            ("chrono-judge-filemap", "CHRONO_CI_JUDGE_FILEMAP_EXECUTABLE"),
            (
                "chrono-host-bootstrap",
                "CHRONO_CI_HOST_BOOTSTRAP_EXECUTABLE",
            ),
        ];
        let fixed_assignments: Vec<_> = fixed_components
            .iter()
            .map(|(tool, variable)| {
                format!(
                    "executable=${{{variable}:?missing fixed {tool} from the installation Action}}"
                )
            })
            .collect();
        expected.extend(
            fixed_components
                .iter()
                .zip(&fixed_assignments)
                .map(|((tool, _), executable)| ((*tool).to_owned(), executable.clone())),
        );
        expected.push(("*".into(), String::new()));
        let required: &[(&str, &str)] = &[
            ("main", "set -eu"),
            ("main", "command -v mise"),
            (
                "main",
                r#"ci_install_choice "manager-$manager_available$hosted""#,
            ),
            (
                "main",
                r#"mktemp -d "$RUNNER_TEMP/diagnostics-mise.XXXXXXXX""#,
            ),
            ("main", r#"trap 'rm -rf -- "$stage"' EXIT"#),
            (
                "main",
                r#"sed "s|url = \"\(https://github\.com/[^?\" ]*\)\(\?[^\"]*\)\{0,1\}\"|url = \"\1?request=$request\"|" \
        .config/mise/conf.d/chrono-harness.toml"#,
            ),
            (
                "platform",
                r#"ci_install_choice "platform-$(uname -s)/$(uname -m)""#,
            ),
            ("platform", "uname -s"),
            ("platform", "uname -m"),
            ("unsupported", "echo 'Unsupported runner platform'"),
            ("unsupported", "exit 1"),
            (
                "platform",
                r#"curl --fail --silent --show-error --location "https://github.com/jdx/mise/releases/download/v2026.11.12/mise-v2026.11.12-$asset" --output "$manager""#,
            ),
            ("platform", r#"cd "$stage""#),
            ("platform", r#"echo "$digest  mise""#),
            ("platform", "shasum -a 256 -c -"),
            ("platform", r#"chmod 700 "$manager""#),
            (
                "unavailable",
                "echo 'Install mise and run mise trust in the checkout'",
            ),
            ("unavailable", "exit 1"),
            (
                "main",
                "set -- chrono-harness chrono-worktree chrono-diagnostics chrono-ci chrono-judge-ci chrono-judge-routes chrono-judge-registration chrono-judge-projects chrono-judge-filemap chrono-host-bootstrap verus chrono-inputs chrono-judge-cost chrono-judge-mixed chrono-judge-workflow",
            ),
            ("main", "mkdir -p .chrono-harness/bin"),
            (
                r#""$RUNNER_TEMP"/chrono-component.*/"$tool""#,
                r#"test -x "$executable""#,
            ),
            ("*", r#"echo "Invalid verified executable path for $tool""#),
            ("*", "exit 1"),
            ("main", r#""$manager" -C "$mise_dir" which "$tool""#),
            ("main", r#""$manager" -C "$mise_dir" install "http:$tool""#),
            ("main", r#""$manager" -C "$mise_dir" which "$tool""#),
            (
                "main",
                r#"ln -sfn "$executable" ".chrono-harness/bin/$tool""#,
            ),
            ("main", r#"dirname "$executable""#),
        ];
        let calls: Vec<_> = e
            .calls
            .iter()
            .map(|(arm, cmd)| (arm.as_str(), cmd.as_str()))
            .collect();
        let hosted_guard = r#"[ "${GITHUB_ACTIONS:-}" = true ]"#;
        let on_github = r#"[ "$hosted" = 1 ]"#;
        let fixed_executable = r#"[ -n "$executable" ]"#;
        let path_guard = r#"[ -n "${GITHUB_PATH:-}" ]"#;
        let lookup = r#"executable=$("$manager" -C "$mise_dir" which "$tool" 2>/dev/null)"#;
        let checksum = r#"(cd "$stage" && echo "$digest  mise" | shasum -a 256 -c -)"#;
        let branches: Vec<_> = e
            .branches
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let scopes = [
            "redirected_statement variable_assignment else_clause",
            "variable_assignment",
            "test_command variable_assignment else_clause",
            "variable_assignment",
            "test_command variable_assignment command variable_assignment variable_assignment redirected_statement declaration_command",
            "variable_name do_group",
            "variable_assignment if_statement if_statement command if_statement",
            "test_command case_statement",
            "test_command case_statement elif_clause",
            "test_command redirected_statement",
        ];
        let mut expected_assignments = vec![
            "manager_available=1",
            "manager_available=0",
            "hosted=1",
            "hosted=0",
            "mise_dir=$PWD",
            r#"stage=$(mktemp -d "$RUNNER_TEMP/diagnostics-mise.XXXXXXXX")"#,
            "mise_dir=$stage",
            r#"request=${stage##*/}"#,
            r#"MISE_TRUSTED_CONFIG_PATHS="$mise_dir""#,
            "manager=mise",
            "asset=$choice",
            "manager=$stage/mise",
            "executable=",
        ];
        expected_assignments.extend(fixed_assignments.iter().map(String::as_str));
        expected_assignments.extend([
            lookup,
            r#"executable=$("$manager" -C "$mise_dir" which "$tool")"#,
        ]);
        src.starts_with("#!/bin/sh\n")
            && e.scopes == scopes
            && e.decisions == expected
            && calls == required
            && e.guards
                == [
                    hosted_guard,
                    on_github,
                    on_github,
                    fixed_executable,
                    path_guard,
                ]
            && branches
                == [
                    ("function_definition", "ci_install_choice"),
                    ("case_statement", "$1"),
                    ("if_statement", "command -v mise >/dev/null 2>&1"),
                    ("if_statement", hosted_guard),
                    ("if_statement", on_github),
                    ("case_statement", "$choice"),
                    ("case_statement", "$choice"),
                    ("for_statement", "tool"),
                    ("if_statement", on_github),
                    ("case_statement", "$tool"),
                    ("if_statement", fixed_executable),
                    ("case_statement", "$executable"),
                    ("if_statement", path_guard),
                ]
            && e.assignments == expected_assignments
            && e.redirects
                == [
                    ">/dev/null",
                    "2>&1",
                    r#"> "$stage/mise.toml""#,
                    ">&2",
                    ">&2",
                    ">&2",
                    "2>/dev/null",
                    r#">> "$GITHUB_PATH""#,
                ]
            && e.logic
                == [
                    r#"export MISE_TRUSTED_CONFIG_PATHS="$mise_dir""#,
                    checksum,
                    r#"cd "$stage" && echo "$digest  mise" | shasum -a 256 -c -"#,
                    r#"echo "$digest  mise" | shasum -a 256 -c -"#,
                    "elif_clause",
                    r#"! executable=$("$manager" -C "$mise_dir" which "$tool" 2>/dev/null)"#,
                ]
    }

    #[test]
    fn bootstrap_routes_and_arguments_bind_to_the_checked_script() {
        let src = installer();
        assert!(bootstrap_matches(src));
        assert!(bootstrap_matches(&src.replace(
            "mkdir -p .chrono-harness/bin",
            "# prepare local links\nmkdir -p .chrono-harness/bin"
        )));
        for (before, after) in [
            ("which \"$tool\"", "which broken"),
            ("shasum -a 256 -c -", "true"),
            ("&& echo", "|| echo"),
            ("choice=unavailable", "choice=existing"),
            ("exit 1", "exit 0"),
            ("case $1 in", "case $2 in"),
            ("for tool;", "for tool in one;"),
            ("hosted=1; else hosted=0", "hosted=0; else hosted=1"),
            ("manager=$stage/mise", "manager=mise"),
            ("?request=$request", "?request=cached"),
            (
                "chrono-judge-ci) executable=",
                "chrono-host-bootstrap) executable=",
            ),
            (
                "CHRONO_CI_HOST_BOOTSTRAP_EXECUTABLE",
                "CHRONO_CI_EXECUTABLE",
            ),
            (r#""$RUNNER_TEMP"/chrono-component.*/"$tool""#, "*"),
            (r#"test -x "$executable""#, "true"),
            (r#">> "$GITHUB_PATH""#, r#"> "$GITHUB_PATH""#),
        ] {
            assert!(src.contains(before));
            assert!(!bootstrap_matches(&src.replace(before, after)));
        }
    }

    fn needs(job: &Value, predecessor: &str) -> bool {
        job.get("needs").and_then(Value::as_str).is_some_and(|id| {
            requires_success(
                &id.to_owned(),
                &predecessor.to_owned(),
                job.get("if").is_some(),
                job.get("continue-on-error").is_some(),
            )
        })
    }

    fn tag_gate(doc: &Value) -> bool {
        // These are the effective provider inputs. A job-level override, a
        // different trigger, or a second publish job changes the graph.
        let Some(top) = doc.as_mapping() else {
            return false;
        };
        if top.len() != 4
            || doc["name"].as_str().is_none()
            || doc["permissions"].as_mapping().map(|v| v.len()) != Some(1)
            || doc["permissions"]["contents"].as_str() != Some("read")
            || doc["on"].as_mapping().map(|v| v.len()) != Some(2)
            || doc["on"]["push"].as_mapping().map(|v| v.len()) != Some(1)
            || doc["on"]["push"]["tags"].as_sequence().map(|v| v.len()) != Some(1)
            || doc["on"]["push"]["tags"][0].as_str() != Some("v*")
            || doc["on"]["workflow_dispatch"].as_mapping().map(|v| v.len()) != Some(1)
            || !install_action_gate(doc)
        {
            return false;
        }
        let jobs = &doc["jobs"];
        if jobs.as_mapping().map(|v| v.len()) != Some(4) {
            return false;
        }
        let source = &jobs["source"];
        let build = &jobs["build"];
        let publish = &jobs["publish"];
        let Some(source_map) = source.as_mapping() else {
            return false;
        };
        if source_map.len() != 4
            || source["if"].as_str() != Some("github.event_name != 'workflow_dispatch'")
            || source["runs-on"].as_str() != Some("ubuntu-24.04")
            || source["outputs"]["prerelease"].as_str()
                != Some("${{ steps.tag.outputs.prerelease }}")
        {
            return false;
        }
        let Some(steps) = source["steps"].as_sequence() else {
            return false;
        };
        if steps.len() != 3 {
            return false;
        }
        let checkout = &steps[0];
        let installer = &steps[1];
        let decision = &steps[2];
        if checkout.as_mapping().map(|x| x.len()) != Some(2)
            || checkout["uses"].as_str()
                != Some("actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1")
            || checkout["with"].as_mapping().map(|x| x.len()) != Some(2)
            || checkout["with"]["fetch-depth"].as_i64() != Some(0)
            || checkout["with"]["persist-credentials"].as_bool() != Some(false)
            || installer.as_mapping().map(|x| x.len()) != Some(3)
            || installer["name"].as_str().is_none()
            || installer["id"].as_str() != Some("host-release")
            || !installer["uses"].as_str().is_some_and(|reference| {
                reference
                    .strip_prefix("chrono-harness/chrono-harness-host-release@")
                    .is_some_and(commit_oid)
            })
            || decision.as_mapping().map(|x| x.len()) != Some(5)
            || decision["env"].as_mapping().map(|x| x.len()) != Some(1)
            || decision["env"]["HOST_RELEASE"].as_str()
                != Some("${{ steps.host-release.outputs.executable }}")
            || decision["id"].as_str() != Some("tag")
            || decision["name"].as_str().is_none()
            || decision["shell"].as_str() != Some("bash")
        {
            return false;
        }
        let Some(shell) = decision["run"].as_str() else {
            return false;
        };
        let Some(requirements) = publish["needs"].as_sequence() else {
            return false;
        };
        let Some(publisher) = publish["steps"]
            .as_sequence()
            .and_then(|steps| steps.last())
        else {
            return false;
        };
        source_command_plan(shell)
            && needs(build, "source")
            && requirements.len() == 2
            && ["source", "build"].iter().all(|expected| {
                requirements.iter().any(|id| {
                    id.as_str().is_some_and(|id| {
                        requires_success(
                            &id.to_owned(),
                            &expected.to_string(),
                            publish.get("if").is_some(),
                            publish.get("continue-on-error").is_some(),
                        )
                    })
                })
            })
            && publisher["env"]["PRERELEASE"].as_str()
                == Some("${{ needs.source.outputs.prerelease }}")
            && publisher["run"].as_str().is_some_and(|shell| {
                shell
                    .split_ascii_whitespace()
                    .filter(|arg| arg.starts_with("--prerelease"))
                    .eq([r#"--prerelease="$PRERELEASE""#])
            })
    }

    const INSTALL_PUBLISHER: &str = concat!(
        "chrono-harness/chrono-harness-copier/.github/workflows/",
        "publish-component-action.yml@6c734af929a8a272294110e4d040e0eea9ad5470",
    );

    fn install_action_gate(doc: &Value) -> bool {
        let inputs = &doc["on"]["workflow_dispatch"]["inputs"];
        let tag = &inputs["tag"];
        let job = &doc["jobs"]["publish-install-action"];
        let expected_condition = concat!(
            "always() && ((github.event_name == 'push' && needs.publish.result == 'success' ",
            "&& needs.source.outputs.prerelease == 'false') || ",
            "(github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/dev'))",
        );
        inputs.as_mapping().map(|v| v.len()) == Some(1)
            && tag.as_mapping().map(|v| v.len()) == Some(3)
            && tag["type"].as_str() == Some("string")
            && tag["description"].as_str().is_some()
            && tag["required"].as_bool() == Some(true)
            && job.as_mapping().map(|v| v.len()) == Some(5)
            && job["needs"].as_sequence().is_some_and(|jobs| {
                jobs.iter()
                    .map(Value::as_str)
                    .eq([Some("source"), Some("publish")])
            })
            && job["permissions"].as_mapping().map(|v| v.len()) == Some(1)
            && job["permissions"]["contents"].as_str() == Some("write")
            && job["uses"].as_str() == Some(INSTALL_PUBLISHER)
            && job["with"].as_mapping().map(|v| v.len()) == Some(2)
            && job["with"]["binary"].as_str() == Some("chrono-diagnostics")
            && job["with"]["tag"].as_str()
                == Some(
                    "${{ github.event_name == 'workflow_dispatch' && inputs.tag || github.ref_name }}",
                )
            && job["if"].as_str().is_some_and(|condition| {
                condition
                    .split_ascii_whitespace()
                    .eq(expected_condition.split_ascii_whitespace())
            })
    }

    // Read each top-level command from the real source step. Formatting and
    // comments between statements do not affect which dependent job can run.
    fn source_command_plan(shell: &str) -> bool {
        let Some(tree) = shell_tree(shell) else {
            return false;
        };
        let root = tree.root_node();
        let mut cursor = root.walk();
        let mut statements = root
            .named_children(&mut cursor)
            .filter(|node| node.kind() != "comment");
        let mut take = |kind: &str, args: &[&str]| {
            let Some(node) = statements.next() else {
                return false;
            };
            if node.kind() != kind {
                return false;
            }
            let mut cursor = node.walk();
            let actual: Vec<_> = node
                .named_children(&mut cursor)
                .map(|child| text(child, shell))
                .collect();
            actual == args
        };
        for stage in source_steps() {
            let valid = match stage {
                Stage::Prepare => take("command", &["set", "-euo", "pipefail"]),
                Stage::CheckTag => {
                    take(
                        "variable_assignment",
                        &[
                            "prerelease",
                            r#"$("$HOST_RELEASE" check-pushed-tag "$GITHUB_REF_NAME" --prerelease)"#,
                        ],
                    ) && take(
                        "redirected_statement",
                        &[
                            r#"printf 'prerelease=%s\n' "$prerelease""#,
                            r#">> "$GITHUB_OUTPUT""#,
                        ],
                    )
                }
            };
            if !valid {
                return false;
            }
        }
        !root.children(&mut root.walk()).any(|n| n.kind() == "&") && statements.next().is_none()
    }

    #[test]
    fn release_gate_binds_artifact_identity_tag_forwarding_and_dependencies() {
        let source = workflow();
        let doc: Value = serde_yaml::from_str(source).unwrap();
        assert!(tag_gate(&doc));
        for (original, replacement) in [
            (
                "chrono-harness/chrono-harness-host-release@",
                "another-owner/chrono-harness-host-release@",
            ),
            (
                "steps.host-release.outputs.executable",
                "steps.tag.outputs.executable",
            ),
            (
                "check-pushed-tag \"$GITHUB_REF_NAME\"",
                "check-pushed-tag main",
            ),
            ("needs: source", "needs: source\n    if: always()"),
            ("needs: [source, build]", "needs: [source]"),
            ("needs: [source, build]", "needs: [build]"),
            (
                "steps.tag.outputs.prerelease",
                "steps.other.outputs.prerelease",
            ),
            (
                "needs.source.outputs.prerelease",
                "needs.build.outputs.prerelease",
            ),
            (r#"--prerelease="$PRERELEASE""#, "--prerelease=false"),
            ("  source:\n", "  source:\n    continue-on-error: true\n"),
            ("tags: ['v*']", "tags: ['*']"),
            (
                INSTALL_PUBLISHER,
                "chrono-harness/chrono-harness-copier/.github/workflows/publish-component-action.yml@stable",
            ),
            ("needs: [source, publish]", "needs: [source]"),
            (
                "needs.publish.result == 'success'",
                "needs.publish.result != 'success'",
            ),
            (
                "needs.source.outputs.prerelease == 'false'",
                "needs.source.outputs.prerelease == 'true'",
            ),
            (
                "github.ref == 'refs/heads/dev'",
                "github.ref != 'refs/heads/dev'",
            ),
            (
                "github.event_name != 'workflow_dispatch'",
                "github.event_name == 'workflow_dispatch'",
            ),
            (
                "inputs.tag || github.ref_name",
                "github.ref_name || inputs.tag",
            ),
        ] {
            assert!(source.contains(original));
            let drift: Value =
                serde_yaml::from_str(&source.replace(original, replacement)).unwrap();
            assert!(!tag_gate(&drift));
        }
    }
}
