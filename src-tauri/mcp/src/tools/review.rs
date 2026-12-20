//! Hands work that needs the person's own decision to the ReVault app.

use crate::server::ReVault;
use revault_core::open;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_router, Json};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio_util::sync::CancellationToken;

/// The ReVault screen to open.
#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Screen {
    /// Duplicates: review groups and move copies to the Trash. Takes folders.
    Dedupe,
    /// Privacy: review and remove metadata. Takes files and folders.
    Privacy,
    /// Optimize: compress or convert. Takes files.
    Optimize,
    /// PDF Password: add or remove a password. Takes one PDF; the person types the password
    /// in the app, so it never passes through the assistant.
    PdfPassword,
}

#[derive(Deserialize, JsonSchema)]
struct ReviewParams {
    /// The ReVault screen to open.
    screen: Screen,
    /// Absolute paths to load into that screen (folders for "dedupe", files for "optimize").
    paths: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
struct ReviewOutput {
    files: Vec<String>,
    folders: Vec<String>,
    /// Whether ReVault was opened on that screen.
    launched: bool,
    /// The command that opens ReVault on that screen.
    command: Vec<String>,
    next_step: String,
}

#[tool_router(router = review_router, vis = "pub(crate)")]
impl ReVault {
    /// Open the ReVault app on a screen with these files loaded, for anything that needs the
    /// person's own decision or a secret: moving duplicates to the Trash, or adding or
    /// removing a PDF password. Starts nothing and deletes nothing: the person reviews,
    /// types any password and presses the button in the app.
    #[tool(annotations(
        title = "Review in ReVault",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = true,
        open_world_hint = false
    ))]
    async fn review_in_revault(
        &self,
        Parameters(p): Parameters<ReviewParams>,
        ct: CancellationToken,
    ) -> Result<Json<ReviewOutput>, String> {
        let jail = self.jail.clone();
        let app = self.app.clone();
        self.job(ct, move |_| {
            let paths = jail.paths(&p.paths)?;
            let action = match p.screen {
                Screen::Dedupe => open::OpenAction::Dedupe,
                Screen::Privacy => open::OpenAction::Privacy,
                Screen::Optimize => open::OpenAction::Optimize,
                Screen::PdfPassword => open::OpenAction::Password,
            };
            let request = open::from_paths(action, paths.into_iter().map(PathBuf::from)).ok_or(
                "none of these paths fit that screen (dedupe takes folders, optimize takes files, \
                 pdf_password takes a PDF)",
            )?;
            let name = serde_json::to_value(request.action)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            let args: Vec<String> = ["--action".to_owned(), name]
                .into_iter()
                .chain(request.files.iter().cloned())
                .chain(request.folders.iter().cloned())
                .collect();
            let launched = match &app {
                Some(exe) => {
                    launch(exe, &args).map_err(|e| format!("could not open ReVault: {e}"))?
                }
                None => false,
            };
            let command = app
                .map(|exe| exe.to_string_lossy().into_owned())
                .into_iter()
                .chain(args)
                .collect();
            Ok(Json(ReviewOutput {
                files: request.files,
                folders: request.folders,
                launched,
                command,
                next_step: "Tell the person ReVault is open on that screen; they decide there."
                    .into(),
            }))
        })
        .await
    }
}

/// Starts ReVault detached; a running ReVault takes the request and the new process exits.
fn launch(exe: &Path, args: &[String]) -> std::io::Result<bool> {
    let mut command = std::process::Command::new(exe);
    // Null stdio: the app must never write into this server's protocol stream.
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Own process group, so the app outlives this server when the host stops it.
    // shortcut: on Windows a host that runs servers in a kill-on-close job object also
    // closes a ReVault started here; fine when ReVault is already open. Breakaway flags if reported.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::testing::{fixture, s};

    #[tokio::test]
    async fn review_builds_the_action_command_without_launching_in_tests() {
        let f = fixture();
        let params = ReviewParams {
            screen: Screen::Dedupe,
            paths: vec![s(&f.root.join("photos"))],
        };
        let Json(out) = f
            .server
            .review_in_revault(Parameters(params), CancellationToken::new())
            .await
            .unwrap();
        assert!(!out.launched);
        assert_eq!(
            out.command[..2],
            ["--action".to_owned(), "dedupe".to_owned()]
        );
        assert_eq!(out.folders.len(), 1);
        let files_only = ReviewParams {
            screen: Screen::Dedupe,
            paths: vec![s(&f.root.join("photos/a.png"))],
        };
        assert!(f
            .server
            .review_in_revault(Parameters(files_only), CancellationToken::new())
            .await
            .is_err());
    }
}
