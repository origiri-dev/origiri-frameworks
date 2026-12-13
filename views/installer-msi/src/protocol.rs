//! Named-Pipe event framing and command-line protocol for the elevated `--msi-worker`.

use std::path::PathBuf;

use origiri_installer::Stage;

use crate::plan::MsiOperation;

pub fn stage_to_key(stage: Stage) -> &'static str {
    match stage {
        Stage::Prepare => "prepare",
        Stage::Stop => "stop",
        Stage::Remove => "remove",
        Stage::Copy => "copy",
        Stage::Configure => "configure",
        Stage::Register => "register",
        Stage::Verify => "verify",
    }
}

pub fn stage_from_key(key: &str) -> Option<Stage> {
    match key {
        "prepare" => Some(Stage::Prepare),
        "stop" => Some(Stage::Stop),
        "remove" => Some(Stage::Remove),
        "copy" => Some(Stage::Copy),
        "configure" => Some(Stage::Configure),
        "register" => Some(Stage::Register),
        "verify" => Some(Stage::Verify),
        _ => None,
    }
}

/// Line-oriented IPC events streamed from the elevated MSI worker over the Named Pipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerEvent {
    Stage(Stage),
    /// Normalized progress in `0..=1000` (permille).
    Progress(u16),
    Error(String),
    Done(u32),
}

impl WorkerEvent {
    pub fn encode(&self) -> String {
        match self {
            Self::Stage(stage) => format!("STAGE {}\n", stage_to_key(*stage)),
            Self::Progress(milli) => format!("PROGRESS {}\n", (*milli).min(1000)),
            Self::Error(msg) => {
                let clean = msg.split_whitespace().collect::<Vec<_>>().join(" ");
                format!("ERROR {clean}\n")
            }
            Self::Done(code) => format!("DONE {code}\n"),
        }
    }

    pub fn decode(line: &str) -> Option<Self> {
        let trimmed = line.trim();
        let (tag, rest) = trimmed.split_once(' ')?;
        match tag {
            "STAGE" => stage_from_key(rest.trim()).map(Self::Stage),
            "PROGRESS" => rest
                .trim()
                .parse::<u16>()
                .ok()
                .map(|v| Self::Progress(v.min(1000))),
            "ERROR" => {
                let msg = rest.trim();
                (!msg.is_empty()).then(|| Self::Error(msg.to_string()))
            }
            "DONE" => rest.trim().parse::<u32>().ok().map(Self::Done),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerAction {
    Install,
    Modify,
    Repair,
    Uninstall,
}

impl WorkerAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Modify => "modify",
            Self::Repair => "repair",
            Self::Uninstall => "uninstall",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "install" => Some(Self::Install),
            "modify" => Some(Self::Modify),
            "repair" => Some(Self::Repair),
            "uninstall" => Some(Self::Uninstall),
            _ => None,
        }
    }
}

/// CLI arguments passed to the elevated `--msi-worker` self-process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerArgs {
    pub pipe_name: String,
    pub action: WorkerAction,
    pub msi_path: PathBuf,
    pub product_code: Option<String>,
    pub addlocal: Option<String>,
    pub remove: Option<String>,
    pub extra_properties: Vec<(String, String)>,
    pub custom_actions: Vec<(String, Stage)>,
}

impl WorkerArgs {
    pub fn from_operation(
        pipe_name: String,
        msi_path: PathBuf,
        operation: &MsiOperation,
        extra_properties: Vec<(String, String)>,
        custom_actions: Vec<(String, Stage)>,
    ) -> Self {
        match operation {
            MsiOperation::Install { addlocal } => Self {
                pipe_name,
                action: WorkerAction::Install,
                msi_path,
                product_code: None,
                addlocal: (!addlocal.is_empty()).then(|| addlocal.clone()),
                remove: None,
                extra_properties,
                custom_actions,
            },
            MsiOperation::Modify { addlocal, remove } => Self {
                pipe_name,
                action: WorkerAction::Modify,
                msi_path,
                product_code: None,
                addlocal: (!addlocal.is_empty()).then(|| addlocal.clone()),
                remove: remove.clone(),
                extra_properties,
                custom_actions,
            },
            MsiOperation::Repair => Self {
                pipe_name,
                action: WorkerAction::Repair,
                msi_path,
                product_code: None,
                addlocal: None,
                remove: None,
                extra_properties,
                custom_actions,
            },
            MsiOperation::Uninstall { product_code } => Self {
                pipe_name,
                action: WorkerAction::Uninstall,
                msi_path,
                product_code: product_code.clone(),
                addlocal: None,
                remove: None,
                extra_properties: Vec::new(),
                custom_actions,
            },
        }
    }

    pub fn is_uninstall(&self) -> bool {
        self.action == WorkerAction::Uninstall
    }

    /// Builds the `szCommandLine` properties string passed to `MsiInstallProductW`
    /// or `MsiConfigureProductExW`.
    pub fn msi_properties(&self) -> String {
        let mut parts = vec!["REBOOT=ReallySuppress".to_string()];
        match self.action {
            WorkerAction::Install => {
                if let Some(add) = self.addlocal.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format_msi_property("ADDLOCAL", add));
                }
            }
            WorkerAction::Modify => {
                if let Some(add) = self.addlocal.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format_msi_property("ADDLOCAL", add));
                }
                if let Some(rem) = self.remove.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format_msi_property("REMOVE", rem));
                }
            }
            WorkerAction::Repair => {
                parts.push("REINSTALL=ALL".to_string());
                parts.push("REINSTALLMODE=vomus".to_string());
            }
            WorkerAction::Uninstall => {
                if self
                    .product_code
                    .as_deref()
                    .is_none_or(|s| s.trim().is_empty())
                {
                    parts.push("REMOVE=ALL".to_string());
                }
            }
        }
        if !self.is_uninstall() {
            for (name, value) in &self.extra_properties {
                if !name.trim().is_empty() && !value.trim().is_empty() {
                    parts.push(format_msi_property(name.trim(), value));
                }
            }
        }
        parts.join(" ")
    }

    /// Formats the elevated self-process command line for `ShellExecuteExW`.
    pub fn to_cli_parameters(&self) -> String {
        let mut args = vec![
            "--msi-worker".to_string(),
            "--pipe".to_string(),
            self.pipe_name.clone(),
            "--action".to_string(),
            self.action.as_str().to_string(),
            "--msi".to_string(),
            self.msi_path.to_string_lossy().into_owned(),
        ];
        if let Some(code) = self
            .product_code
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            args.push("--product-code".to_string());
            args.push(code.to_string());
        }
        if let Some(add) = self.addlocal.as_deref().filter(|s| !s.is_empty()) {
            args.push("--addlocal".to_string());
            args.push(add.to_string());
        }
        if let Some(rem) = self.remove.as_deref().filter(|s| !s.is_empty()) {
            args.push("--remove".to_string());
            args.push(rem.to_string());
        }
        for (name, value) in &self.extra_properties {
            if !name.trim().is_empty() && !value.trim().is_empty() {
                args.push("--prop".to_string());
                args.push(format!("{name}={value}"));
            }
        }
        for (action_name, stage) in &self.custom_actions {
            if !action_name.trim().is_empty() {
                args.push("--action-stage".to_string());
                args.push(format!("{}={}", action_name.trim(), stage_to_key(*stage)));
            }
        }
        args.iter()
            .map(|a| quote_windows_arg(a))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Parses `--msi-worker ...` from process arguments. Returns `None` when this
    /// invocation is the interactive UI process.
    pub fn parse_from_args(args: impl IntoIterator<Item = String>) -> Option<Self> {
        let mut iter = args.into_iter().skip(1);
        let mut is_worker = false;
        let mut pipe_name = None;
        let mut action = None;
        let mut msi_path = None;
        let mut product_code = None;
        let mut addlocal = None;
        let mut remove = None;
        let mut extra_properties = Vec::new();
        let mut custom_actions = Vec::new();

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--msi-worker" => is_worker = true,
                "--pipe" => pipe_name = iter.next(),
                "--action" => action = iter.next().and_then(|raw| WorkerAction::parse(&raw)),
                "--msi" => msi_path = iter.next().map(PathBuf::from),
                "--product-code" => product_code = iter.next(),
                "--addlocal" => addlocal = iter.next(),
                "--remove" => remove = iter.next(),
                "--prop" => {
                    if let Some(kv) = iter.next()
                        && let Some((k, v)) = kv.split_once('=')
                    {
                        extra_properties.push((k.to_string(), v.to_string()));
                    }
                }
                "--action-stage" => {
                    if let Some(kv) = iter.next()
                        && let Some((name, key)) = kv.split_once('=')
                        && let Some(stage) = stage_from_key(key)
                    {
                        custom_actions.push((name.to_string(), stage));
                    }
                }
                _ => {}
            }
        }

        if !is_worker {
            return None;
        }
        Some(Self {
            pipe_name: pipe_name?,
            action: action?,
            msi_path: msi_path?,
            product_code,
            addlocal,
            remove,
            extra_properties,
            custom_actions,
        })
    }
}

/// Quotes a Windows command-line argument according to `CommandLineToArgvW`.
pub fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty()
        && !arg
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'))
    {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Formats an MSI `PROPERTY=VALUE` token, quoting the value when needed.
pub fn format_msi_property(name: &str, value: &str) -> String {
    if !value.is_empty() && !value.chars().any(|c| matches!(c, ' ' | '\t' | '"')) {
        format!("{name}={value}")
    } else {
        let escaped = value.replace('"', "\"\"");
        format!("{name}=\"{escaped}\"")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_args_build_properties_and_roundtrip_cli() {
        let args = WorkerArgs::from_operation(
            r"\\.\pipe\nitium-installer-123".into(),
            PathBuf::from(r"C:\Temp Dir\nitium.msi"),
            &MsiOperation::Modify {
                addlocal: "Core,BrowserIntegration".into(),
                remove: Some("DesktopShortcut".into()),
            },
            vec![("INSTALLFOLDER".into(), r"C:\Program Files\Nitium".into())],
            vec![("StopTasks".into(), Stage::Stop)],
        );
        let props = args.msi_properties();
        assert!(props.contains("REBOOT=ReallySuppress"));
        assert!(props.contains("ADDLOCAL=Core,BrowserIntegration"));
        assert!(props.contains("REMOVE=DesktopShortcut"));
        assert!(props.contains(r#"INSTALLFOLDER="C:\Program Files\Nitium""#));

        let cli = args.to_cli_parameters();
        assert!(cli.contains(r#""C:\Temp Dir\nitium.msi""#));

        let argv = vec![
            "nitium-installer.exe".into(),
            "--msi-worker".into(),
            "--pipe".into(),
            args.pipe_name.clone(),
            "--action".into(),
            "modify".into(),
            "--msi".into(),
            r"C:\Temp Dir\nitium.msi".into(),
            "--addlocal".into(),
            "Core,BrowserIntegration".into(),
            "--remove".into(),
            "DesktopShortcut".into(),
            "--prop".into(),
            r"INSTALLFOLDER=C:\Program Files\Nitium".into(),
            "--action-stage".into(),
            "StopTasks=stop".into(),
        ];
        assert_eq!(WorkerArgs::parse_from_args(argv), Some(args));
        assert_eq!(
            WorkerArgs::parse_from_args(["nitium-installer.exe".to_string()]),
            None
        );
    }

    #[test]
    fn worker_events_roundtrip_every_variant() {
        for stage in [
            Stage::Prepare,
            Stage::Stop,
            Stage::Remove,
            Stage::Copy,
            Stage::Configure,
            Stage::Register,
            Stage::Verify,
        ] {
            let ev = WorkerEvent::Stage(stage);
            assert_eq!(WorkerEvent::decode(&ev.encode()), Some(ev));
        }
        assert_eq!(
            WorkerEvent::decode(&WorkerEvent::Progress(725).encode()),
            Some(WorkerEvent::Progress(725))
        );
        assert_eq!(
            WorkerEvent::decode(&WorkerEvent::Error("Error 1722:\r\nfailed".into()).encode()),
            Some(WorkerEvent::Error("Error 1722: failed".into()))
        );
        assert_eq!(
            WorkerEvent::decode(&WorkerEvent::Done(3010).encode()),
            Some(WorkerEvent::Done(3010))
        );
    }

    #[test]
    fn windows_arg_quoting_escapes_trailing_backslashes_and_quotes() {
        assert_eq!(
            quote_windows_arg(r"C:\Program Files\App\"),
            r#""C:\Program Files\App\\""#
        );
        assert_eq!(quote_windows_arg(r#"a"b"#), r#""a\"b""#);
    }
}
