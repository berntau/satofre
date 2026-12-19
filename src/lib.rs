//! Núcleo do satofre, compartilhado pela TUI (`satofre`) e pela GUI (`satofre-gui`):
//! banco, regras de negócio, relatórios, dados de mercado, backup, import/export e MCP.

pub mod agent;
pub mod backup;
pub mod db;
pub mod import;
pub mod market;
pub mod mcp;
pub mod report;
pub mod service;
