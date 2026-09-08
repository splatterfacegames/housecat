use clap::Args;
use housecat_core::services::qa::{run_project_qa, run_segment_qa};
use uuid::Uuid;

use super::Runtime;

#[derive(Args)]
pub struct QaArgs {
    #[arg(long)]
    segment_id: Option<String>,

    #[arg(long)]
    project_id: Option<String>,
}

impl QaArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        if let Some(ref sid) = self.segment_id {
            let uuid = Uuid::parse_str(sid)?;
            let result = run_segment_qa(&rt.db, &uuid, None)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        } else if let Some(ref pid) = self.project_id {
            let uuid = Uuid::parse_str(pid)?;
            let result = run_project_qa(&rt.db, &uuid, None)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        } else {
            return Err(anyhow::anyhow!(
                "Either --segment-id or --project-id is required"
            ));
        }

        Ok(())
    }
}
