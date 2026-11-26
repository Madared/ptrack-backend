//! CLI arguments for one check run: scope (`--legislatura`/`--all`),
//! `--force` past the NFR-9 window. Parsing is loud — a bare invocation
//! cannot quietly dial a third party.

use super::CheckError;

/// What the CLI was asked to check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Which legislatures are in scope.
    pub target: Target,
    /// Ignore the reuse window and ask the source again.
    pub force: bool,
}

/// Scope of one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Every legislature the API serves (AC3: one verdict per legislature).
    All,
    /// One legislature, by number (`17`) or roman label (`XVII`).
    One(String),
}

impl Options {
    /// Parse `quality_check` arguments: `--legislatura <n|label>`, `--all`,
    /// `--json`, `--force`, `--help`. Exactly one scope flag is required, so a
    /// bare invocation cannot quietly dial a third party.
    pub fn from_args(args: &[String]) -> Result<Options, CheckError> {
        let wanted = flag(args, "--legislatura");
        let target = match (wanted, args.iter().any(|arg| arg == "--all")) {
            (Some(value), false) => Target::One(value),
            (None, true) => Target::All,
            (None, false) => {
                return Err(CheckError::Config("pass --legislatura <n|label> or --all".into()));
            }
            (Some(_), true) => {
                return Err(CheckError::Config("--legislatura and --all are mutually exclusive".into()));
            }
        };
        Ok(Options { target, force: args.iter().any(|arg| arg == "--force") })
    }
}

/// One CLI flag value, when present and non-blank.
fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|i| args.get(i + 1))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn a_bare_invocation_is_a_loud_usage_error_not_a_default_run() {
        assert!(matches!(Options::from_args(&args(&[])), Err(CheckError::Config(_))));
    }

    #[test]
    fn both_scope_flags_together_are_refused() {
        let error = Options::from_args(&args(&["--all", "--legislatura", "17"])).unwrap_err();
        assert!(matches!(error, CheckError::Config(_)));
    }

    #[test]
    fn a_blank_legislatura_value_is_refused_like_a_missing_one() {
        assert!(Options::from_args(&args(&["--legislatura", "  "])).is_err());
    }

    #[test]
    fn number_and_label_targets_and_force_parse_to_one_shape() {
        let one = Options::from_args(&args(&["--legislatura", "XVII", "--force"])).unwrap();
        assert_eq!(one.target, Target::One("XVII".into()));
        assert!(one.force);
        assert_eq!(Options::from_args(&args(&["--all"])).unwrap().target, Target::All);
    }
}

