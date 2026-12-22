use rmcp::{ServiceExt, transport::stdio};
use oss_agent_toolkit::ToolkitServer;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Err(error) = oss_agent_toolkit::Ontology::from_env().and_then(|source| source.overview().map(|_| ())) {
        eprintln!("oss-agent-toolkit-mcp: {error}");
        std::process::exit(2);
    }

    let service = ToolkitServer::new().serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
