use std::fs;

use super::*;
use crate::cli::SkillsAction;

fn app_root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("Peninsular.toml"), "[application]\n").unwrap();
    root
}

fn skill_path(root: &Path, skill: &Skill) -> std::path::PathBuf {
    root.join(destination(skill))
}

#[test]
fn list_runs_without_an_app() {
    let root = tempfile::tempdir().unwrap();

    assert_eq!(run(root.path(), &SkillsAction::List).unwrap(), 0);
}

#[test]
fn embedded_skills_carry_names_and_descriptions() {
    assert_eq!(SKILLS.len(), 2);

    for skill in SKILLS {
        assert!(!skill.source.is_empty(), "{} is empty", skill.name);
        let description = description(skill.source).unwrap();
        assert!(
            !description.is_empty(),
            "{} has an empty description",
            skill.name
        );
    }
}

#[test]
fn description_requires_front_matter() {
    assert_eq!(description("no front matter"), None);
    assert_eq!(description("---\nname: x\n---\n"), None);
    assert_eq!(
        description("---\ndescription: \"A skill\"\n---\n"),
        Some("A skill")
    );
    assert_eq!(description("---\ndescription: Plain\n---\n"), Some("Plain"));
}

#[test]
fn install_creates_both_skills_in_an_app() {
    let root = app_root();

    let code = run(root.path(), &SkillsAction::Install { check: false }).unwrap();

    assert_eq!(code, 0);
    for skill in SKILLS {
        let path = skill_path(root.path(), &skill);
        assert_eq!(fs::read_to_string(path).unwrap(), skill.source);
    }
}

#[test]
fn install_is_idempotent() {
    let root = app_root();

    run(root.path(), &SkillsAction::Install { check: false }).unwrap();
    run(root.path(), &SkillsAction::Install { check: false }).unwrap();

    for skill in SKILLS {
        assert_eq!(
            fs::read_to_string(skill_path(root.path(), &skill)).unwrap(),
            skill.source
        );
    }
}

#[test]
fn install_refuses_a_directory_without_peninsular_toml() {
    let root = tempfile::tempdir().unwrap();

    let error = run(root.path(), &SkillsAction::Install { check: false }).unwrap_err();

    assert!(error.to_string().contains("Peninsular.toml"), "{error}");
    assert!(!root.path().join(".agents").exists());
}

#[test]
fn check_passes_after_install() {
    let root = app_root();

    run(root.path(), &SkillsAction::Install { check: false }).unwrap();

    let code = run(root.path(), &SkillsAction::Install { check: true }).unwrap();

    assert_eq!(code, 0);
}

#[test]
fn check_fails_on_drift_without_writing() {
    let root = app_root();
    run(root.path(), &SkillsAction::Install { check: false }).unwrap();

    let skill = SKILLS[0];
    let path = skill_path(root.path(), &skill);
    fs::write(&path, "edited").unwrap();

    let code = run(root.path(), &SkillsAction::Install { check: true }).unwrap();

    assert_eq!(code, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), "edited");
}

#[test]
fn check_fails_on_missing_skill_without_writing() {
    let root = app_root();
    run(root.path(), &SkillsAction::Install { check: false }).unwrap();

    let skill = SKILLS[1];
    let path = skill_path(root.path(), &skill);
    fs::remove_file(&path).unwrap();

    let code = run(root.path(), &SkillsAction::Install { check: true }).unwrap();

    assert_eq!(code, 1);
    assert!(!path.exists());
}

#[test]
fn check_reports_every_problem_in_order() {
    let root = app_root();
    run(root.path(), &SkillsAction::Install { check: false }).unwrap();

    fs::write(skill_path(root.path(), &SKILLS[0]), "edited").unwrap();
    fs::remove_file(skill_path(root.path(), &SKILLS[1])).unwrap();

    let findings = collect_findings(root.path()).unwrap();

    assert_eq!(
        findings,
        vec![Finding::Drifted(SKILLS[0]), Finding::Missing(SKILLS[1])]
    );
    assert_eq!(
        findings[0].to_string(),
        "drifted .agents/skills/peninsular-architecture/SKILL.md"
    );
    assert_eq!(
        findings[1].to_string(),
        "missing .agents/skills/peninsular-rust/SKILL.md"
    );
}

#[test]
fn check_refuses_a_directory_without_peninsular_toml() {
    let root = tempfile::tempdir().unwrap();

    let error = run(root.path(), &SkillsAction::Install { check: true }).unwrap_err();

    assert!(error.to_string().contains("Peninsular.toml"), "{error}");
}
