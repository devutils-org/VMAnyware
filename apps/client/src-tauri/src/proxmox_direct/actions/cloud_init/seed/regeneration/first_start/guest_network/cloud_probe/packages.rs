//! Reviewed Debian installation and a separate read-only installed-state process.
use super::*;

const INSTALL_SCRIPT:&str="exec >/dev/null 2>&1; /usr/bin/apt-get -o DPkg::Lock::Timeout=60 update && exec /usr/bin/apt-get -o DPkg::Lock::Timeout=60 -o Dpkg::Options::=--force-confold --assume-yes --no-remove --no-install-recommends install -- \"$@\"";
const VERIFY_SCRIPT:&str="exec 3>&1; exec >/dev/null 2>&1; for declaration do name=${declaration%%=*}; status=$(/usr/bin/dpkg-query --show --showformat='${db:Status-Status}' -- \"$name\") || exit 1; [ \"$status\" = installed ] || exit 1; case $declaration in *=*) version=$(/usr/bin/dpkg-query --show --showformat='${Version}' -- \"$name\") || exit 1; [ \"$version\" = \"${declaration#*=}\" ] || exit 1;; esac; done; printf 'VMANYWARE_PACKAGES_VERIFIED\\n' >&3";
const VERIFIED_OUTPUT: &str = "VMANYWARE_PACKAGES_VERIFIED\n";
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PackagePhase {
    Review,
    SubmittingInstall,
    Installing,
    AwaitingVerification,
    SubmittingVerify,
    Verifying,
    Verified,
    NoPackages,
    UncertainInstall,
    UncertainVerify,
    Failed,
    TimedOut,
    Cancelled,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Packages {
    pub(in crate::proxmox_direct::actions) id: String,
    pub(in crate::proxmox_direct::actions) phase: PackagePhase,
    declarations: Vec<String>,
    expires_at: u64,
    launch: String,
    connection: u64,
    confirmed: bool,
    deadline: Option<u64>,
    install_pid: Option<u32>,
    verify_pid: Option<u32>,
    observed_at: Option<u64>,
}
pub(in crate::proxmox_direct::actions) fn valid_package(value: &str) -> bool {
    let (name, version) = value
        .split_once('=')
        .map_or((value, None), |(n, v)| (n, Some(v)));
    let (name, architecture) = name
        .split_once(':')
        .map_or((name, None), |(n, a)| (n, Some(a)));
    !name.is_empty()
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+.-".contains(&b))
        && architecture.is_none_or(|a| {
            !a.is_empty()
                && a.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        && version.is_none_or(|v| {
            !v.is_empty()
                && v.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".+:~-".contains(&b))
        })
}
fn declarations(op: &Operation) -> Result<Vec<String>, String> {
    let definition = vmanyware_definition::Definition::parse(
        &op.creation.as_ref().ok_or(INVALID)?.canonical_yaml,
    )
    .map_err(|_| INVALID)?;
    let result = definition.spec.provisioning.packages;
    if result.len() > 128
        || result
            .iter()
            .any(|value| value.len() > 128 || !valid_package(value))
    {
        return Err("Package execution requires literal Debian names with optional architecture/version and no removal syntax.".into());
    }
    Ok(result)
}
impl Packages {
    pub(in crate::proxmox_direct::actions) fn completed(&self) -> bool {
        matches!(
            self.phase,
            PackagePhase::Verified | PackagePhase::NoPackages
        )
    }
    pub(in crate::proxmox_direct::actions) fn valid(
        &self,
        creation: &crate::proxmox_direct::provisioning::plan::CreationReview,
    ) -> bool {
        let expected = vmanyware_definition::Definition::parse(&creation.canonical_yaml)
            .map(|d| d.spec.provisioning.packages);
        uuid::Uuid::parse_str(&self.id).is_ok()
            && expected.is_ok_and(|values| values == self.declarations)
            && self
                .declarations
                .iter()
                .all(|p| p.len() <= 128 && valid_package(p))
            && (matches!(self.phase, PackagePhase::Review | PackagePhase::Cancelled)
                || self.confirmed)
            && self
                .install_pid
                .is_none_or(|p| p > 0 && p <= i32::MAX as u32)
            && self
                .verify_pid
                .is_none_or(|p| p > 0 && p <= i32::MAX as u32)
            && (matches!(
                self.phase,
                PackagePhase::Verified | PackagePhase::NoPackages
            ) == self.observed_at.is_some())
            && self.observed_at.is_none_or(|value| value > 0)
            && (!matches!(self.phase, PackagePhase::Review | PackagePhase::Cancelled)
                || (self.deadline.is_none()
                    && self.install_pid.is_none()
                    && self.verify_pid.is_none()))
            && (matches!(
                self.phase,
                PackagePhase::Review | PackagePhase::Cancelled | PackagePhase::NoPackages
            ) || self.deadline.is_some())
            && (!matches!(
                self.phase,
                PackagePhase::Installing
                    | PackagePhase::AwaitingVerification
                    | PackagePhase::SubmittingVerify
                    | PackagePhase::Verifying
                    | PackagePhase::Verified
                    | PackagePhase::UncertainVerify
            ) || self.install_pid.is_some())
            && (!matches!(self.phase, PackagePhase::Verifying | PackagePhase::Verified)
                || self.verify_pid.is_some())
            && (self.phase != PackagePhase::NoPackages
                || (self.declarations.is_empty()
                    && self.install_pid.is_none()
                    && self.verify_pid.is_none()))
            && (!self.declarations.is_empty()
                || matches!(
                    self.phase,
                    PackagePhase::Review | PackagePhase::Cancelled | PackagePhase::NoPackages
                ))
    }
    pub(in crate::proxmox_direct::actions) fn recover(
        &mut self,
        launch: &str,
    ) -> Option<&'static str> {
        if self.phase == PackagePhase::Review && (self.launch != launch || self.expires_at < now())
        {
            self.phase = PackagePhase::Cancelled;
            return Some("Package review expired without dispatch.");
        }
        if !matches!(
            self.phase,
            PackagePhase::Review
                | PackagePhase::Cancelled
                | PackagePhase::Verified
                | PackagePhase::NoPackages
                | PackagePhase::Failed
                | PackagePhase::TimedOut
        ) && self.deadline.is_some_and(|d| d < now())
        {
            self.phase = PackagePhase::TimedOut;
            return Some(
                "Package workflow deadline expired. Inspect the guest; no command is resent.",
            );
        }
        if self.launch != launch {
            match self.phase {
                PackagePhase::SubmittingInstall => {
                    self.phase = PackagePhase::UncertainInstall;
                    return Some("Package installation outcome is unknown. Do not send it again.");
                }
                PackagePhase::SubmittingVerify => {
                    self.phase = PackagePhase::UncertainVerify;
                    return Some("Package verification outcome is unknown. Do not send it again.");
                }
                _ => {}
            }
        }
        None
    }
}
fn command(packages: &[String], verify: bool) -> Vec<String> {
    let mut result: Vec<String> = if verify {
        vec![
            "/usr/bin/timeout",
            "--kill-after=5",
            "60",
            "/bin/sh",
            "-c",
            VERIFY_SCRIPT,
            "vmanyware-package-verification",
        ]
    } else {
        vec![
            "/usr/bin/timeout",
            "--kill-after=30",
            "900",
            "/usr/bin/env",
            "DEBIAN_FRONTEND=noninteractive",
            "APT_LISTCHANGES_FRONTEND=none",
            "/bin/sh",
            "-c",
            INSTALL_SCRIPT,
            "vmanyware-packages",
        ]
    }
    .into_iter()
    .map(str::to_string)
    .collect();
    result.extend(packages.iter().cloned());
    result
}
enum Progress {
    Pending,
    Completed,
    Failed,
}
fn progress(status: ProcessStatus, verify: bool) -> Progress {
    let output = status.out_data.as_deref().unwrap_or("");
    if status.out_truncated
        || status.err_truncated
        || status.err_data.as_ref().is_some_and(|s| !s.is_empty())
    {
        return Progress::Failed;
    }
    if !status.exited {
        return if status.exitcode.is_none() && status.signal.is_none() && output.is_empty() {
            Progress::Pending
        } else {
            Progress::Failed
        };
    }
    if status.exitcode != Some(0)
        || status.signal.is_some()
        || if verify {
            output != VERIFIED_OUTPUT
        } else {
            !output.is_empty()
        }
    {
        return Progress::Failed;
    }
    Progress::Completed
}
impl Provider {
    pub(in crate::proxmox_direct::actions) async fn package_guard(
        &self,
        op: &Operation,
    ) -> Result<(), String> {
        let start = op.first_start.as_ref().ok_or(INVALID)?;
        if !start.cloud_probe.as_ref().is_some_and(|p| p.is_clean()) {
            return Err("A clean retained Cloud-Init check is required before packages.".into());
        }
        self.network_guard(op, start).await
    }
    async fn dispatch_package_process(
        &self,
        op: &Operation,
        stage: &Packages,
        verify: bool,
    ) -> Result<u32, String> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut().map_err(|_| INVALID)?.extend([
            "api2",
            "json",
            "nodes",
            &op.target.node,
            "qemu",
            &op.target.vmid.to_string(),
            "agent",
            "exec",
        ]);
        let response = self
            .client
            .post(url)
            .header(header::AUTHORIZATION, self.authorization.clone())
            .json(&serde_json::json!({"command":command(&stage.declarations,verify)}))
            .send()
            .await
            .map_err(|_| "Package process outcome is unknown; do not resend.")?;
        let process: Process = Self::decode(response).await?;
        if process.pid == 0 || process.pid > i32::MAX as u32 {
            return Err(INVALID.into());
        }
        Ok(process.pid)
    }
    async fn observe_package_process(
        &self,
        op: &Operation,
        pid: u32,
        verify: bool,
    ) -> Result<Progress, String> {
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            self.package_guard(op).await?;
            let status: ProcessStatus = self
                .get(
                    &[
                        "nodes",
                        &op.target.node,
                        "qemu",
                        &op.target.vmid.to_string(),
                        "agent",
                        "exec-status",
                    ],
                    &[("pid", &pid.to_string())],
                )
                .await?;
            let result = progress(status, verify);
            self.package_guard(op).await?;
            Ok(result)
        })
        .await
        .map_err(|_| "Package status read timed out; do not resend the process.")?
    }
}
impl DirectProxmox {
    pub(in crate::proxmox_direct::actions) async fn prepare_packages(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        if op
            .packages
            .as_ref()
            .is_some_and(|p| p.phase != PackagePhase::Cancelled)
        {
            return Err("Read the retained package workflow before preparing another one.".into());
        }
        let values = declarations(&op)?;
        provider.package_guard(&op).await?;
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;
            if saved.packages.as_ref().is_some_and(|p|p.phase!=PackagePhase::Cancelled){return Err(INVALID.into());}
            saved.packages=Some(Packages{id:uuid::Uuid::new_v4().to_string(),phase:PackagePhase::Review,declarations:values,expires_at:now()+crate::proxmox_direct::actions::PROVISIONING_REVIEW_SECONDS,launch:self.journal.launch.clone(),connection,confirmed:false,deadline:None,install_pid:None,verify_pid:None,observed_at:None});
            saved.note="Review the exact saved Debian package declarations and the separate installed-state verification.".into();Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn confirm_packages(
        &self,
        connection: u64,
        id: &str,
        stage_id: &str,
        confirmed: bool,
        verify: bool,
    ) -> Result<Operation, String> {
        if !confirmed {
            return Err("Explicitly approve this package process for the retained target.".into());
        }
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.packages.as_ref().ok_or(INVALID)?;
        if stage.id != stage_id {
            return Err(INVALID.into());
        }
        let expected = if verify {
            PackagePhase::AwaitingVerification
        } else {
            PackagePhase::Review
        };
        if stage.phase != expected {
            return Ok(op);
        }
        if !verify
            && (stage.launch != self.journal.launch
                || stage.connection != connection
                || stage.expires_at < now())
        {
            return Err(INVALID.into());
        }
        provider.package_guard(&op).await?;
        self.provider(connection)?;
        let(op,claimed)=self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;let current=saved.packages.as_mut().ok_or(INVALID)?;
            if current.id!=stage_id{return Err(INVALID.into());}
            if current.phase!=expected{return Ok((saved.clone(),false));}
            if !verify&&(current.launch!=self.journal.launch||current.connection!=connection||current.expires_at<now()){return Err(INVALID.into());}
            current.confirmed=true;
            if current.declarations.is_empty(){current.phase=PackagePhase::NoPackages;current.observed_at=Some(now());saved.note="No packages were requested. Confirmed no-op; no guest package process was executed.".into();return Ok((saved.clone(),false));}
            if verify {current.phase=PackagePhase::SubmittingVerify;}else{current.phase=PackagePhase::SubmittingInstall;current.deadline=Some(now()+1200);}
            saved.note="Package process dispatch recorded. Do not resend.".into();Ok((saved.clone(),true))
        })?;
        if !claimed {
            return Ok(op);
        }
        let result = provider
            .dispatch_package_process(&op, op.packages.as_ref().ok_or(INVALID)?, verify)
            .await;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;let current=saved.packages.as_mut().ok_or(INVALID)?;
            if current.id!=stage_id{return Err(INVALID.into());}
            let(submitting,uncertain,running)=if verify{(PackagePhase::SubmittingVerify,PackagePhase::UncertainVerify,PackagePhase::Verifying)}else{(PackagePhase::SubmittingInstall,PackagePhase::UncertainInstall,PackagePhase::Installing)};
            let pid=if verify{&mut current.verify_pid}else{&mut current.install_pid};
            if (matches!(current.phase,PackagePhase::TimedOut) || current.phase==submitting || current.phase==uncertain) && pid.is_none() {
                match result {
                    Ok(value) => {
                        *pid=Some(value);
                        if current.phase!=PackagePhase::TimedOut {current.phase=running;}
                        saved.note="Package process PID retained. Only status reads may follow; no automatic process replay.".into();
                    }
                    Err(_) => {
                        if current.phase!=PackagePhase::TimedOut {current.phase=uncertain;}
                        saved.note="Package process outcome is unknown. Do not resend; inspect the retained PID or the guest.".into();
                    }
                }
            }
            Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) async fn read_packages(
        &self,
        connection: u64,
        id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        let op = self.journal.read(&endpoint, id)?;
        let stage = op.packages.as_ref().ok_or(INVALID)?;
        let verify = match stage.phase {
            PackagePhase::Installing | PackagePhase::UncertainInstall => false,
            PackagePhase::Verifying | PackagePhase::UncertainVerify => true,
            _ => return Ok(op),
        };
        let Some(pid) = (if verify {
            stage.verify_pid
        } else {
            stage.install_pid
        }) else {
            return Ok(op);
        };
        let result = provider.observe_package_process(&op, pid, verify).await;
        self.provider(connection)?;
        self.journal.edit(|ops| {
            let saved=ops.iter_mut().find(|saved|saved.id==id&&saved.endpoint==endpoint).ok_or(INVALID)?;let current=saved.packages.as_mut().ok_or(INVALID)?;
            if current.id!=stage.id{return Err(INVALID.into());}
            let allowed=if verify{matches!(current.phase,PackagePhase::Verifying|PackagePhase::UncertainVerify)}else{matches!(current.phase,PackagePhase::Installing|PackagePhase::UncertainInstall)};
            if allowed {match result {
                Ok(Progress::Pending)=>{current.phase=if verify{PackagePhase::Verifying}else{PackagePhase::Installing};saved.note="Package process is still running; read its retained PID.".into();}
                Ok(Progress::Completed)=>{if verify{current.phase=PackagePhase::Verified;current.observed_at=Some(now());saved.note="Separate dpkg-query verification confirmed every literal package and requested exact version. SSH and full environment readiness remain unverified.".into();}else{current.phase=PackagePhase::AwaitingVerification;saved.note="Installation process exited successfully. Installed packages are not yet independently verified; explicitly run verification.".into();}}
                Ok(Progress::Failed)=>{current.phase=PackagePhase::Failed;saved.note="Package process failed strict exit/output verification. Inspect the guest; no automatic retry or cleanup.".into();}
                Err(_)=>{current.phase=if verify{PackagePhase::UncertainVerify}else{PackagePhase::UncertainInstall};saved.note="Package status could not be verified. Read the retained PID; do not resend the process.".into();}
            }}Ok(saved.clone())
        })
    }
    pub(in crate::proxmox_direct::actions) fn cancel_packages(
        &self,
        connection: u64,
        id: &str,
        stage_id: &str,
    ) -> Result<Operation, String> {
        let provider = self.provider(connection)?;
        let endpoint = provider.endpoint.to_string();
        self.journal.edit(|ops| {
            let saved = ops
                .iter_mut()
                .find(|saved| saved.id == id && saved.endpoint == endpoint)
                .ok_or(INVALID)?;
            let stage = saved.packages.as_mut().ok_or(INVALID)?;
            if stage.id != stage_id
                || !matches!(stage.phase, PackagePhase::Review | PackagePhase::Cancelled)
            {
                return Err(INVALID.into());
            }
            stage.phase = PackagePhase::Cancelled;
            saved.note = "Package review cancelled without executing a package process.".into();
            Ok(saved.clone())
        })
    }
}
#[tauri::command]
pub async fn prepare_proxmox_packages(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
) -> Result<Operation, String> {
    state.prepare_packages(connection_id, &operation_id).await
}
#[tauri::command]
pub async fn confirm_proxmox_packages(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_packages(connection_id, &operation_id, &stage_id, confirmed, false)
        .await
}
#[tauri::command]
pub async fn verify_proxmox_packages(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
    confirmed: bool,
) -> Result<Operation, String> {
    state
        .confirm_packages(connection_id, &operation_id, &stage_id, confirmed, true)
        .await
}
#[tauri::command]
pub async fn cancel_proxmox_packages(
    state: tauri::State<'_, DirectProxmox>,
    connection_id: u64,
    operation_id: String,
    stage_id: String,
) -> Result<Operation, String> {
    state.cancel_packages(connection_id, &operation_id, &stage_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packages_commands_keep_declarations_positional_and_refuse_removal_or_shell_syntax() {
        let values = vec!["g++".to_string(), "git:amd64=1:2.3-1".to_string()];
        for value in &values {
            assert!(valid_package(value));
        }
        for value in [
            "git-",
            "--help",
            "git;id",
            "$(id)",
            "git=",
            "git==1",
            "git:amd64:arm",
            "git=1=2",
            "/tmp/git",
            "git\n",
        ] {
            assert!(!valid_package(value), "{value}");
        }
        let install = command(&values, false);
        assert_eq!(&install[install.len() - 2..], values.as_slice());
        assert_eq!(install[8], INSTALL_SCRIPT);
        assert!(!install[8].contains("git:amd64"));
        let verify = command(&values, true);
        assert_eq!(&verify[verify.len() - 2..], values.as_slice());
        assert_eq!(verify[5], VERIFY_SCRIPT);
    }
    #[cfg(unix)]
    #[test]
    fn packages_fixed_shell_scripts_parse_and_verification_emits_exact_sentinel_without_packages() {
        for script in [INSTALL_SCRIPT, VERIFY_SCRIPT] {
            let output = std::process::Command::new("/bin/sh")
                .env_clear()
                .args(["-n", "-c", script])
                .output()
                .unwrap();
            assert!(output.status.success());
        }
        // Zero arguments means zero dpkg-query invocations; no apt command runs.
        let output = std::process::Command::new("/bin/sh")
            .env_clear()
            .args(["-c", VERIFY_SCRIPT, "vmanyware-test"])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, VERIFIED_OUTPUT.as_bytes());
        assert!(output.stderr.is_empty());
    }
    #[test]
    fn packages_progress_needs_separate_exact_verification_and_rejects_output_or_truncation() {
        let status = |value| serde_json::from_value::<ProcessStatus>(value).unwrap();
        assert!(matches!(
            progress(
                status(serde_json::json!({"exited":true,"exitcode":0})),
                false
            ),
            Progress::Completed
        ));
        assert!(matches!(
            progress(
                status(serde_json::json!({"exited":true,"exitcode":0})),
                true
            ),
            Progress::Failed
        ));
        assert!(matches!(
            progress(
                status(serde_json::json!({"exited":1,"exitcode":0,"out-data":VERIFIED_OUTPUT})),
                true
            ),
            Progress::Completed
        ));
        for value in [
            serde_json::json!({"exited":true,"exitcode":0,"out-data":"private fixture-secret"}),
            serde_json::json!({"exited":true,"exitcode":0,"out-data":VERIFIED_OUTPUT,"out-truncated":1}),
            serde_json::json!({"exited":true,"exitcode":0,"err-data":"private"}),
            serde_json::json!({"exited":true,"signal":9}),
            serde_json::json!({"exited":true,"exitcode":1}),
        ] {
            assert!(matches!(progress(status(value), true), Progress::Failed));
        }
        assert!(matches!(
            progress(status(serde_json::json!({"exited":false})), false),
            Progress::Pending
        ));
        assert!(matches!(
            progress(
                status(serde_json::json!({"exited":false,"exitcode":0})),
                false
            ),
            Progress::Failed
        ));
    }
}
