use clap::Args;
use uuid::Uuid;
use housecat_core::db::SegmentRepository;
use housecat_core::core::QaEngine;
use housecat_core::models::QaProfile;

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
        let repo = SegmentRepository::new(&rt.db);
        let profile = QaProfile::default();
        let engine = QaEngine::new(profile);

        if let Some(ref sid) = self.segment_id {
            let uuid = Uuid::parse_str(sid)?;
            let segment = repo.get_segment(&uuid)
                .map_err(|e| anyhow::anyhow!("{}", e))?
                .ok_or_else(|| anyhow::anyhow!("Segment not found"))?;
            let result = engine.check_segment(&segment);
            println!("{}", serde_json::to_string_pretty(&result)?);
        } else if let Some(ref pid) = self.project_id {
            let uuid = Uuid::parse_str(pid)?;
            let segments = repo.list_segments_by_project(&uuid)
                .map_err(|e| anyhow::anyhow!("{}", e))?;
            let result = engine.check_batch(&segments);
            println!("{}", serde_json::to_string_pretty(&result)?);
        } else {
            return Err(anyhow::anyhow!("Either --segment-id or --project-id is required"));
        }

        Ok(())
    }
}
