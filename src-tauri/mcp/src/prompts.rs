//! Prompt recipes: the model runs the steps with the tools.

use crate::server::ReVault;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{PromptMessage, Role};
use rmcp::{prompt, prompt_router};
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Deserialize, JsonSchema)]
struct FolderArg {
    /// Absolute path of the folder.
    folder: String,
}

#[prompt_router(vis = "pub(crate)")]
impl ReVault {
    /// Strip location data, then compress and resize the photos in a folder for sharing on the web.
    #[prompt(name = "prepare_photos_for_web")]
    async fn prepare_photos_for_web(
        &self,
        Parameters(a): Parameters<FolderArg>,
    ) -> Vec<PromptMessage> {
        vec![PromptMessage::new_text(
            Role::User,
            format!(
                "Prepare the photos in {} for the web with the ReVault tools. First call scan_folder \
                 and tell me what is there. Then call resize_images (fit inside 2048x2048) and \
                 optimize_images on the resized files with format \"webp\" and strip_gps true. \
                 Keep the originals. Finish with the new file locations and the space saved.",
                a.folder
            ),
        )]
    }

    /// Find duplicate photos in a folder and open them in ReVault to review; nothing is deleted by the assistant.
    #[prompt(name = "clean_duplicates")]
    async fn clean_duplicates(&self, Parameters(a): Parameters<FolderArg>) -> Vec<PromptMessage> {
        vec![PromptMessage::new_text(
            Role::User,
            format!(
                "Find duplicate images in {} with the ReVault find_duplicates tool (mode \"exact\"; \
                 offer \"similar\" afterwards). Summarize the groups and the space I could free. \
                 Do not delete anything yourself: call review_in_revault with screen \"dedupe\" so \
                 I can review and move copies to the Trash in ReVault.",
                a.folder
            ),
        )]
    }

    /// Check which photos in a folder reveal location or device, and offer cleaned copies.
    #[prompt(name = "privacy_check")]
    async fn privacy_check(&self, Parameters(a): Parameters<FolderArg>) -> Vec<PromptMessage> {
        vec![PromptMessage::new_text(
            Role::User,
            format!(
                "Check the photos in {} for private metadata with the ReVault read_metadata tool \
                 (categories only, no values). Tell me how many reveal a location, device, date or \
                 author. If I agree, call strip_metadata to write cleaned copies; keep the originals.",
                a.folder
            ),
        )]
    }
}
