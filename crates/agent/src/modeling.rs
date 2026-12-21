//! Studio's private CLI and matching Agent Skill. Never install into a profile.
use crate::{AgentError, Gateway};
use serde_json::json;
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

const REPAIR: &str =
    "The modeling toolkit is missing or incompatible. Repair the Studio installation.";
pub const RUST: &str = "Install Rust 1.95 or newer with Cargo, then restart Studio.";

pub struct Toolkit {
    root: PathBuf,
}

fn version(program: &Path) -> Option<String> {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let output = cmd.arg("--version").output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn supported(output: &str, name: &str) -> bool {
    let mut words = output.split_whitespace();
    if words.next() != Some(name) {
        return false;
    }
    let mut parts = words
        .next()
        .unwrap_or_default()
        .split('.')
        .take(2)
        .map(str::parse::<u32>);
    matches!(
        (parts.next(), parts.next()),
        (Some(Ok(major)), Some(Ok(minor))) if (major, minor) >= (1, 95)
    )
}

impl Toolkit {
    pub fn beside(bin: &Path) -> Self {
        Self {
            root: bin.join("modeling"),
        }
    }
    pub fn installed() -> Result<Self, &'static str> {
        let exe = env::current_exe().map_err(|_| REPAIR)?;
        Ok(Self::beside(exe.parent().ok_or(REPAIR)?))
    }
    fn cli(&self) -> PathBuf {
        self.root
            .join(format!("solverforge{}", env::consts::EXE_SUFFIX))
    }
    fn skill(&self) -> PathBuf {
        self.root.join("solverforge-modeling/SKILL.md")
    }
    fn service(&self) -> PathBuf {
        self.root
            .with_file_name(format!("studio-service{}", env::consts::EXE_SUFFIX))
    }
    pub fn check(&self) -> Result<(), &'static str> {
        let info = version(&self.cli()).ok_or(REPAIR)?;
        if !info.lines().any(|l| l == "CLI version: 4.4.0")
            || !info
                .lines()
                .any(|l| l == "Scaffold runtime target: SolverForge crate target 0.32.2")
            || !self.service().is_file()
        {
            return Err(REPAIR);
        }
        let skill = self.skill();
        let dir = skill.parent().ok_or(REPAIR)?;
        for file in [
            "SKILL.md",
            "scripts/solve-smoke-test.sh",
            "references/advanced-resources.md",
            "references/cli-workflow.md",
            "references/constraint-patterns.md",
            "references/existing-model.md",
            "references/gotchas.md",
            "references/output-shells.md",
            "references/problem-modeling.md",
            "references/routing-and-maps.md",
            "references/semantics.md",
            "references/verification.md",
        ] {
            if !std::fs::read(dir.join(file)).is_ok_and(|bytes| !bytes.is_empty()) {
                return Err(REPAIR);
            }
        }
        for name in ["rustc", "cargo"] {
            if !version(Path::new(name)).is_some_and(|s| supported(&s, name)) {
                return Err(RUST);
            }
        }
        Ok(())
    }
    pub(crate) fn configure_pi(&self, cmd: &mut Command) -> Result<(), AgentError> {
        if !self.skill().is_file() || !self.cli().is_file() {
            return Ok(());
        }
        let old = env::var_os("PATH").unwrap_or_default();
        let path =
            env::join_paths(std::iter::once(self.root.clone()).chain(env::split_paths(&old)))
                .map_err(|_| AgentError::Protocol(REPAIR.into()))?;
        cmd.env("PATH", path).arg("--skill").arg(self.skill());
        Ok(())
    }
    pub fn brief(&self, problem: &str, data: &Path) -> String {
        format!(
            "Build a SolverForge model for this project. Read the official solverforge-modeling skill at {skill:?} and its references first. Use the bundled executable {cli:?} for every solverforge command, not a global installation. Use {service:?} --data-dir {data:?} catalog and call for Studio operations. Check host compatibility. Generate a CLI project in a subfolder with solverforge new <name> --shell cli --skip-git and solverforge generate. When records have places or times, declare them with solverforge generate semantics (references/semantics.md) so Studio draws the plan as a route map or a timeline; it draws a board otherwise, and a later request to change the drawing is a semantics change too. Run solverforge check, register it in Studio (again after every change) and solve a small example. Explain the result and assumptions.\n\nPlanning problem:\n{problem}",
            skill = self.skill(),
            cli = self.cli(),
            service = self.service()
        )
    }
    /// A remote chat connection alone does not demonstrate a shared filesystem.
    pub fn check_remote(
        &self,
        gateway: &mut Gateway,
        sid: &str,
        cwd: &Path,
    ) -> Result<(), AgentError> {
        let unavailable = || {
            AgentError::Protocol("Hermes cannot verify access to this project and Studio's toolkit. Use a gateway with shared access or choose Pi for a new model.".into())
        };
        let command =
            probe(cwd, &self.cli(), &self.skill(), &self.service()).ok_or_else(unavailable)?;
        let result = gateway
            .call("shell.exec", json!({"session_id":sid,"command":command}))
            .map_err(|_| unavailable())?;
        if result["code"] != 0 || result["stdout"].as_str().map(str::trim) != Some("studio-ready") {
            return Err(unavailable());
        }
        Ok(())
    }
}

fn probe(cwd: &Path, cli: &Path, skill: &Path, service: &Path) -> Option<String> {
    let quote = |p: &Path| {
        let s = p.to_str()?;
        // The gateway may use a different shell than the desktop.
        if s.chars().any(char::is_control) || s.contains(['"', '%', '!', '^', '&', '|', '<', '>']) {
            return None;
        }
        if cfg!(windows) {
            if s.contains(['$', '`']) {
                return None;
            }
            Some(format!("\"{s}\""))
        } else {
            Some(format!("'{}'", s.replace('\'', "'\\''")))
        }
    };
    let (cwd, cli, skill, service) = (quote(cwd)?, quote(cli)?, quote(skill)?, quote(service)?);
    Some(if cfg!(windows) {
        format!(
            "if exist {cwd} if exist {cli} if exist {skill} if exist {service} echo studio-ready"
        )
    } else {
        format!(
            "test -d {cwd} && test -w {cwd} && test -x {cli} && test -r {skill} && test -x {service} && echo studio-ready"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rust_requirement() {
        assert!(!supported("rustc 1.94.1", "rustc"));
        assert!(supported("cargo 1.95.0-nightly", "cargo"));
        assert!(!supported("cargo 1.95.0", "rustc"));
    }
    #[cfg(unix)]
    #[test]
    fn shared_paths_are_data() {
        let p = Path::new("/a b/it's $(false)");
        let command = probe(p, p, p, p).unwrap();
        assert!(command.contains("'/a b/it'\\''s $(false)'"));
        for path in ["/bad\npath", "/bad&path", "/%TEMP%"] {
            assert!(probe(Path::new(path), p, p, p).is_none());
        }
    }
}
