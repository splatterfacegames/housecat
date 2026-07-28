use clap::Args;

#[derive(Args)]
pub struct McpArgs;

impl McpArgs {
    pub async fn run(&self, rt: &crate::cli::Runtime) -> anyhow::Result<()> {
        #[cfg(feature = "mcp")]
        {
            crate::mcp::serve(rt).await
        }
        #[cfg(not(feature = "mcp"))]
        {
            let _ = rt;
            anyhow::bail!("MCP support not compiled (enable the 'mcp' feature)")
        }
    }
}
