//! Keeps the CI workflow's last job, CI passed, the one check the default
//! branch requires, waiting on every other job (B3), so a job added to CI is
//! required as soon as it is added.

/// The jobs of a workflow: each key two spaces in under `jobs:`.
fn jobs(workflow: &str) -> Vec<&str> {
    workflow
        .lines()
        .skip_while(|line| *line != "jobs:")
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with(' ') || line.starts_with('#'))
        .filter_map(|line| {
            let key = line.strip_prefix("  ")?.strip_suffix(':')?;
            let valid = !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            valid.then_some(key)
        })
        .collect()
}

/// The jobs `job` needs, listed one to a line under its `needs:`.
fn needs<'a>(workflow: &'a str, job: &str) -> Vec<&'a str> {
    let header = format!("  {job}:");
    workflow
        .lines()
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| line.starts_with("    ") || line.is_empty())
        .skip_while(|line| line.trim() != "needs:")
        .skip(1)
        .map_while(|line| line.trim().strip_prefix("- "))
        .collect()
}

/// The jobs of `workflow` that its job `gate` does not need.
fn missing<'a>(workflow: &'a str, gate: &str) -> Vec<&'a str> {
    let needed = needs(workflow, gate);
    jobs(workflow)
        .into_iter()
        .filter(|job| *job != gate && !needed.contains(job))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ci_passed_needs_every_other_job() {
        let path = crate::edsdk::workspace_root().join(".github/workflows/ci.yml");
        let workflow = std::fs::read_to_string(&path).expect("the CI workflow can be read");
        assert!(
            jobs(&workflow).contains(&"passed"),
            "the CI workflow has no `passed` job"
        );
        assert_eq!(
            missing(&workflow, "passed"),
            Vec::<&str>::new(),
            "add these jobs to the `needs` of CI passed (B3)"
        );
    }

    /// The capture timing tests (R15) take turns only while nextest's group
    /// for them names the package they are in (B29).
    #[test]
    fn the_capture_timing_tests_are_in_their_group() {
        let root = crate::edsdk::workspace_root();
        let config = std::fs::read_to_string(root.join(".config/nextest.toml"))
            .expect("nextest's configuration can be read");
        let package = config
            .lines()
            .find_map(|line| line.strip_prefix("filter = \"package("))
            .and_then(|rest| rest.split_once(')'))
            .map(|(package, _)| package)
            .expect("the group names a package");
        let mut holding = std::collections::BTreeSet::new();
        for path in crate::spelling::git(&root, &["ls-files", "-z", "crates/*.rs"])
            .expect("git lists the sources")
            .split(|byte| *byte == 0)
        {
            let path = String::from_utf8_lossy(path);
            let Ok(text) = std::fs::read_to_string(root.join(&*path)) else {
                continue;
            };
            if text.contains("_are_ready_in_time()") {
                holding.extend(path.split('/').nth(1).map(str::to_owned));
            }
        }
        assert_eq!(
            holding.into_iter().collect::<Vec<_>>(),
            [package],
            "the capture timing tests are not where .config/nextest.toml looks"
        );
    }

    #[test]
    fn a_job_left_out_of_the_gate_is_found() {
        let workflow = "\
on: push
jobs:
  fmt:
    runs-on: ubuntu-latest
  # A comment.
  test:
    runs-on: ubuntu-latest
  passed:
    needs:
      - fmt
    runs-on: ubuntu-latest
";
        assert_eq!(jobs(workflow), ["fmt", "test", "passed"]);
        assert_eq!(needs(workflow, "passed"), ["fmt"]);
        assert_eq!(missing(workflow, "passed"), ["test"]);
    }
}
